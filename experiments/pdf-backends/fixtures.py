"""Generate synthetic PDF evidence outside the checkout (reportlab + pypdf + Pillow)."""
import argparse
import io
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont
from pypdf import PdfReader, PdfWriter
from reportlab.lib import colors
from reportlab.lib.utils import ImageReader
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen.canvas import Canvas


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    output = args.output.resolve()
    if output == root or root in output.parents:
        parser.error("Evidence must be outside the checkout")
    output.mkdir(parents=True, exist_ok=True)
    font = root / "src-tauri/assets/fonts/PT_Serif-Web-Regular.ttf"
    pdfmetrics.registerFont(TTFont("ProofSerif", str(font)))
    raw = io.BytesIO()
    canvas = Canvas(raw, pagesize=(600, 800), invariant=1, pageCompression=1)

    def title(text):
        canvas.setFillColor(colors.HexColor("#143c5c"))
        canvas.setFont("ProofSerif", 22)
        canvas.drawString(36, 753, text)
        canvas.setFillColor(colors.black)

    title("Embedded font / Unicode")
    canvas.setFont("ProofSerif", 15)
    canvas.drawString(36, 715, "Кириллица: чтение, шрифты, координаты. Ёжик.")
    canvas.setFont("ProofSerif", 12)
    for index in range(30):
        canvas.drawString(36, 680 - index * 19,
                          f"{index + 1:02}. Synthetic PDF text: AVATAR, office, 0123456789.")
    canvas.showPage()

    title("Paths / clipping / shading / blend")
    canvas.saveState()
    clip = canvas.beginPath()
    clip.circle(300, 470, 170)
    canvas.clipPath(clip, stroke=0, fill=0)
    canvas.linearGradient(90, 470, 510, 470, [colors.red, colors.yellow, colors.blue])
    canvas.restoreState()
    canvas.setFillColor(colors.HexColor("#ff4040"))
    canvas.circle(230, 230, 90, stroke=0, fill=1)
    canvas.saveState()
    canvas.setFillAlpha(0.55)
    canvas.setBlendMode("Multiply")
    canvas.setFillColor(colors.HexColor("#3070ff"))
    canvas.circle(335, 230, 90, stroke=0, fill=1)
    canvas.restoreState()
    canvas.setStrokeColor(colors.black)
    canvas.setDash(6, 3)
    canvas.setLineWidth(2)
    path = canvas.beginPath()
    path.moveTo(50, 80)
    path.curveTo(180, 300, 420, -100, 550, 90)
    canvas.drawPath(path)
    canvas.showPage()

    title("JPEG scan / image alpha mask")
    scan = Image.new("RGB", (1000, 1300), "#f7f3e9")
    draw = ImageDraw.Draw(scan)
    face = ImageFont.truetype(str(font), 28)
    for index in range(35):
        draw.text((35, 35 + index * 34), f"Строка {index + 1}: скан книги, PDF, 123456789.",
                  font=face, fill="#242424")
    jpeg = io.BytesIO()
    scan.save(jpeg, format="JPEG", quality=85)
    jpeg.seek(0)
    canvas.drawImage(ImageReader(jpeg), 50, 55, 500, 650)
    overlay = Image.new("RGBA", (240, 160))
    d = ImageDraw.Draw(overlay)
    d.ellipse((5, 5, 235, 155), fill=(0, 140, 190, 110))
    canvas.drawImage(ImageReader(overlay), 175, 300, 240, 160, mask="auto")
    canvas.showPage()

    title("Unembedded standard fonts")
    for index, family in enumerate(["Helvetica", "Times-Roman", "Courier"]):
        canvas.setFont(family, 18)
        canvas.drawString(36, 680 - index * 100, family + ": AVATAR office 0123456789")
    canvas.showPage()

    title("Read-only form appearances")
    canvas.setFont("ProofSerif", 14)
    canvas.drawString(36, 675, "A reader should display the saved field appearances.")
    canvas.acroForm.textfield(name="proof", value="Saved form value", x=40, y=570,
                             width=400, height=32, fontSize=16, forceBorder=True)
    canvas.acroForm.checkbox(name="checked", x=40, y=505, size=24, checked=True)
    canvas.showPage()

    title("Rotate / crop / borders")
    canvas.setStrokeColor(colors.red)
    canvas.rect(30, 50, 540, 700, stroke=1, fill=0)
    canvas.setFont("ProofSerif", 17)
    for index in range(12):
        canvas.drawString(50, 650 - index * 42, f"Rotated text row {index + 1}")
    canvas.showPage()
    canvas.save()

    reader = PdfReader(raw)
    writer = PdfWriter()
    writer.clone_document_from_reader(reader)
    # Edit the writer's pages: flattened reader PageObjects need not be the
    # objects subsequently cloned from the reader's root page tree.
    writer.pages[-1].cropbox.lower_left = (20, 40)
    writer.pages[-1].cropbox.upper_right = (580, 790)
    writer.pages[-1].rotate(90)
    target = output / "synthetic-rendering.pdf"
    with target.open("wb") as stream:
        writer.write(stream)
    proof = PdfReader(target)
    assert len(proof.pages) == 6
    assert proof.pages[-1].get("/Rotate") == 90
    assert list(proof.pages[-1].cropbox) == [20, 40, 580, 790]
    print(target)


if __name__ == "__main__":
    main()
