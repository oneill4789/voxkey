"""Generate the app icon (run once; outputs are committed). Tray icons come
from make_tray_icons.py. Then run `npx tauri icon src-tauri/icons/app-icon.png`."""
from PIL import Image, ImageDraw
import os, sys

out = sys.argv[1]
S = 1024
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
grad = Image.new("RGBA", (S, S))
gd = ImageDraw.Draw(grad)
for y in range(S):
    t = y / S
    gd.line([(0, y), (S, y)], fill=(int(99 + (37 - 99) * t), int(102 + (99 - 102) * t), int(241 + (235 - 241) * t), 255))
mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle([64, 64, S - 64, S - 64], radius=200, fill=255)
img.paste(grad, (0, 0), mask)

d = ImageDraw.Draw(img)
bars = [0.28, 0.55, 0.85, 1.0, 0.85, 0.55, 0.28]
bw, gap, max_h = 56, 38, 480
total = len(bars) * bw + (len(bars) - 1) * gap
x = S / 2 - total / 2
for h in bars:
    hh = max_h * h
    d.rounded_rectangle([x, S / 2 - hh / 2, x + bw, S / 2 + hh / 2], radius=bw / 2, fill=(255, 255, 255, 255))
    x += bw + gap
img.save(os.path.join(out, "app-icon.png"))
