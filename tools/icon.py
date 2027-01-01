"""Draws the app icon (the same nine pads as on Android) and packs it for Windows and Mac. Needs Pillow."""
from pathlib import Path
from PIL import Image, ImageDraw

out = Path(__file__).parent.parent / "assets"
S = 1024
im = Image.new("RGBA", (S, S))
d = ImageDraw.Draw(im)
d.rounded_rectangle((64, 64, S - 64, S - 64), 200, "#232323")
O, B, G, N = "#FFAD56", "#4FC3E0", "#8BD17C", "#4A4A4A"
for i, c in enumerate([O, N, G, N, B, O, B, G, N]):
    x, y = 214 + i % 3 * 210, 214 + i // 3 * 210
    d.rounded_rectangle((x, y, x + 176, y + 176), 20, c)
im.resize((256, 256), Image.LANCZOS).save(out / "icon.png")
im.save(out / "icon.ico", sizes=[(n, n) for n in (16, 24, 32, 48, 64, 128, 256)])
im.save(out / "icon.icns")
