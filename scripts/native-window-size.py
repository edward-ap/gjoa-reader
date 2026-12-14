"""Resize only the caller's isolated Windows test process; query real HWND limits."""
import argparse
import ctypes
import json
from ctypes import wintypes

parser = argparse.ArgumentParser()
parser.add_argument("--pid", type=int, required=True)
parser.add_argument("--width", type=int, required=True)
parser.add_argument("--height", type=int, required=True)
args = parser.parse_args()
if args.pid <= 0 or args.width < 360 or args.height < 480:
    parser.error("Invalid isolated reader window request")

user32 = ctypes.WinDLL("user32", use_last_error=True)
user32.SetThreadDpiAwarenessContext.argtypes = [wintypes.HANDLE]
user32.SetThreadDpiAwarenessContext.restype = wintypes.HANDLE
user32.SetThreadDpiAwarenessContext(ctypes.c_void_p(-4))
user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
user32.IsWindowVisible.argtypes = [wintypes.HWND]
user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
windows = []
callback_type = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, ctypes.c_ssize_t)

@callback_type
def collect(window, _):
    process = wintypes.DWORD()
    user32.GetWindowThreadProcessId(window, ctypes.byref(process))
    if process.value == args.pid and user32.IsWindowVisible(window):
        title = ctypes.create_unicode_buffer(512)
        user32.GetWindowTextW(window, title, len(title))
        if title.value.endswith("GjøaReader"):
            windows.append(window)
    return True

user32.EnumWindows.argtypes = [callback_type, ctypes.c_ssize_t]
user32.EnumWindows(collect, 0)
if len(windows) != 1:
    raise RuntimeError("Expected one visible window in the isolated test process")
window = windows[0]
user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.GetClientRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
outer, client = wintypes.RECT(), wintypes.RECT()
if not user32.GetWindowRect(window, ctypes.byref(outer)) or not user32.GetClientRect(window, ctypes.byref(client)):
    raise ctypes.WinError(ctypes.get_last_error())
user32.GetDpiForWindow.argtypes = [wintypes.HWND]
user32.GetDpiForWindow.restype = wintypes.UINT
scale = user32.GetDpiForWindow(window) / 96
border_width = outer.right - outer.left - (client.right - client.left)
border_height = outer.bottom - outer.top - (client.bottom - client.top)

class MinMaxInfo(ctypes.Structure):
    _fields_ = [(name, wintypes.POINT) for name in ("reserved", "max_size", "max_position", "min_track", "max_track")]

limits = MinMaxInfo()
user32.SendMessageW.argtypes = [wintypes.HWND, wintypes.UINT, ctypes.c_size_t, ctypes.c_ssize_t]
user32.SendMessageW.restype = ctypes.c_ssize_t
user32.SendMessageW(window, 0x24, 0, ctypes.addressof(limits))
user32.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wintypes.UINT]
if not user32.SetWindowPos(window, None, 0, 0, round(args.width * scale) + border_width,
                          round(args.height * scale) + border_height, 0x16):
    raise ctypes.WinError(ctypes.get_last_error())
print(json.dumps({"minimumClientWidth": (limits.min_track.x - border_width) / scale,
                  "scale": scale, "requestedWidth": args.width, "requestedHeight": args.height}))
