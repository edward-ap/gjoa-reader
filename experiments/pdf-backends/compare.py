"""Run isolated release backends serially; save diagnostic images outside source."""
import argparse
import hashlib
import json
import subprocess
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageStat


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--hayro", type=Path, required=True)
    parser.add_argument("--pdfium", type=Path, required=True)
    parser.add_argument("--pdfium-library", type=Path, required=True)
    parser.add_argument("--input", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--widths", nargs="+", type=int, default=[800, 1600])
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    output = args.output.resolve()
    if output == root or root in output.parents:
        parser.error("Evidence must stay outside the checkout")
    output.mkdir(parents=True, exist_ok=True)
    results = {"scope": "Isolated CPU raster test; first eight pages at most; no app/profile or macOS host validation",
               "input_sha256": hashlib.sha256(args.input.read_bytes()).hexdigest(), "runs": []}
    for width in args.widths:
        pair = {}
        for engine, binary in [("hayro", args.hayro), ("pdfium", args.pdfium)]:
            destination = output / f"{engine}-{width}"
            command = [str(binary.resolve()), str(args.input.resolve()), str(destination), str(width), "3"]
            if engine == "pdfium":
                command.append(str(args.pdfium_library.resolve()))
            run = subprocess.run(command, capture_output=True, text=True, timeout=60, check=True)
            pair[engine] = json.loads(run.stdout)
            (output / f"{engine}-{width}.json").write_text(run.stdout, encoding="utf-8")
        assert pair["hayro"]["page_count"] == pair["pdfium"]["page_count"]
        comparison = []
        for left, right in zip(pair["hayro"]["pages"], pair["pdfium"]["pages"], strict=True):
            assert (left["width"], left["height"]) == (right["width"], right["height"])
            assert left["opaque_white_paper"] and right["opaque_white_paper"]
            assert left["ink_pixels"] and right["ink_pixels"]
            hayro = Image.open(left["png"]).convert("RGB")
            pdfium = Image.open(right["png"]).convert("RGB")
            diff = ImageChops.difference(hayro, pdfium)
            comparison.append({"page": left["page"], "rgb_mae": sum(ImageStat.Stat(diff).mean) / 3,
                               "hayro_warm_ms": left["warm_median_ms"], "pdfium_warm_ms": right["warm_median_ms"]})
            if width == args.widths[0]:
                # Labels sit outside both rendered page images.
                hayro.thumbnail((400, 550))
                pdfium.thumbnail((400, 550))
                sheet = Image.new("RGB", (820, max(hayro.height, pdfium.height) + 36), "#dddddd")
                draw = ImageDraw.Draw(sheet)
                draw.text((10, 8), f"Hayro 0.9.0 - page {left['page'] + 1}", fill="black")
                draw.text((420, 8), "Bundled PDFium 8044", fill="black")
                sheet.paste(hayro, (10, 30))
                sheet.paste(pdfium, (420, 30))
                sheet.save(output / f"comparison-{left['page']:03}.png")
        results["runs"].append({"width": width, "backends": pair, "comparison": comparison})
    results["binaries"] = {name: {"bytes": path.stat().st_size,
                                 "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}
                           for name, path in [("hayro", args.hayro), ("pdfium_driver", args.pdfium), ("pdfium_library", args.pdfium_library)]}
    target = output / "results.json"
    target.write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(target)
    for run in results["runs"]:
        print(run["width"], "px:", json.dumps(run["comparison"]))


if __name__ == "__main__":
    main()
