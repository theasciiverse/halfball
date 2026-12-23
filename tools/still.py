#!/usr/bin/env python3
"""still.py IN.ppm OUT.png: puts the words of `halfball --still` on its picture."""
import sys
from PIL import Image, ImageDraw, ImageFont
im = Image.open(sys.argv[1]).convert("RGB")
d = ImageDraw.Draw(im)
f = ImageFont.truetype("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf", 16)
for l in open(sys.argv[1] + ".txt"):
    x, y, ch, r, g, b = l.rstrip("\n").split(" ")
    d.text((int(x) * 10, int(y) * 20), ch, font=f, fill=(int(r), int(g), int(b)))
im.save(sys.argv[2])
