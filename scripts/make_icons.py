"""Generate the app and tray icons (run once; outputs are committed)."""
from PIL import Image, ImageDraw
import os, sys
out = sys.argv[1]

def mic(d, cx, cy, s, color, width):
    # capsule
    w, h = s * 0.36, s * 0.56
    d.rounded_rectangle([cx - w/2, cy - h*0.62, cx + w/2, cy + h*0.38], radius=w/2, fill=color)
    # cradle arc
    r = s * 0.32
    d.arc([cx - r, cy - r*0.95, cx + r, cy + r*1.05], start=10, end=170, fill=color, width=width)
    # stem + base
    d.line([cx, cy + r*1.05, cx, cy + s*0.5], fill=color, width=width)
    d.line([cx - s*0.18, cy + s*0.5, cx + s*0.18, cy + s*0.5], fill=color, width=width)

# App icon 1024
S = 1024
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
grad = Image.new("RGBA", (S, S))
gd = ImageDraw.Draw(grad)
for y in range(S):
    t = y / S
    gd.line([(0, y), (S, y)], fill=(int(99 + (37-99)*t), int(102 + (99-102)*t), int(241 + (235-241)*t), 255))
mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle([64, 64, S-64, S-64], radius=200, fill=255)
img.paste(grad, (0, 0), mask)
mic(ImageDraw.Draw(img), S/2, S/2 - 30, 560, (255, 255, 255, 255), 44)
img.save(os.path.join(out, "app-icon.png"))

# Tray icons, drawn at 4x then downscaled for smooth edges.
def tray(path, color, dot=None):
    B = 176
    t = Image.new("RGBA", (B, B), (0, 0, 0, 0))
    d = ImageDraw.Draw(t)
    mic(d, B/2, B/2 - 6, 150, color, 12)
    if dot:
        d.ellipse([B-62, 4, B-4, 62], fill=dot)
    t.resize((44, 44), Image.LANCZOS).save(path)

tray(os.path.join(out, "tray.png"), (0, 0, 0, 255))
tray(os.path.join(out, "tray-recording.png"), (230, 40, 40, 255), dot=(230, 40, 40, 255))
