"""Generate the menu bar / tray icons: a key cap with a sound wave inside,
so it can't be confused with macOS's own microphone indicator."""
from PIL import Image, ImageDraw
import os, sys

out = sys.argv[1]
B = 176  # draw at 4x, downscale to 44 px (22 pt @2x)
BARS = [0.30, 0.62, 1.0, 0.62, 0.30]


def draw(path, fg, filled=False):
    img = Image.new("RGBA", (B, B), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    pad, stroke, radius = 14, 13, 34
    box = [pad, pad + 6, B - pad, B - pad - 6]
    if filled:
        d.rounded_rectangle(box, radius=radius, fill=fg)
        bar_color = (255, 255, 255, 255)
    else:
        d.rounded_rectangle(box, radius=radius, outline=fg, width=stroke)
        bar_color = fg
    cx, cy = B / 2, B / 2
    bw, gap = 12, 9
    total = len(BARS) * bw + (len(BARS) - 1) * gap
    x = cx - total / 2
    max_h = (box[3] - box[1]) - 2 * stroke - 26
    for h in BARS:
        hh = max(bw, max_h * h)
        d.rounded_rectangle([x, cy - hh / 2, x + bw, cy + hh / 2], radius=bw / 2, fill=bar_color)
        x += bw + gap
    img.resize((44, 44), Image.LANCZOS).save(path)


draw(os.path.join(out, "tray.png"), (0, 0, 0, 255))
draw(os.path.join(out, "tray-recording.png"), (230, 45, 45, 255), filled=True)
