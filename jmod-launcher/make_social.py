"""Draws the X/social profile picture and header from the desert-stencil app icon art.

Writes social/pfp.png (400x400, safe for the circle crop) and social/header.png (1500x500).
The camo, stencil J and colours match option 2 in make_icons.py (the shipped icon).
"""
import os
import random
from PIL import Image, ImageDraw, ImageChops, ImageFont

OUT = "social"
SHADES = [(176, 150, 108), (150, 124, 88), (198, 176, 132), (128, 104, 72)]
BASE = (184, 160, 118)
INK = (58, 42, 28, 255)        # the J
HILITE = (255, 240, 210, 120)  # the light edge up-left of the J
LINE = (70, 54, 36, 255)       # brackets and rules
FONT = "/System/Library/Fonts/Supplemental/DIN Condensed Bold.ttf"


def camo(w, h, px, seed):
    """Desert digital camo, px screen pixels per camo cell, same density as the icon."""
    random.seed(seed)
    cw, ch = w // px + 1, h // px + 1
    c = Image.new("RGB", (cw, ch), BASE)
    d = ImageDraw.Draw(c)
    for _ in range(int(260 * cw * ch / 4096)):
        x, y = random.randrange(cw), random.randrange(ch)
        bw, bh = random.choice([(1, 1), (2, 1), (1, 2), (2, 2), (3, 2), (2, 3)])
        d.rectangle((x, y, x + bw - 1, y + bh - 1), fill=random.choice(SHADES))
    return c.resize((cw * px, ch * px), Image.NEAREST).crop((0, 0, w, h)).convert("RGBA")


def stencil_j(size, scale, cx, cy):
    """The icon's stencil J as a mask, centred on (cx, cy); scale 1.0 = icon size on a 1024 canvas."""
    j = Image.new("L", size, 0)
    d = ImageDraw.Draw(j)
    def T(*pts):
        return [(cx + (x - 510) * scale, cy + (y - 530) * scale) for x, y in pts]
    d.polygon(T((340, 230), (700, 230), (720, 250), (720, 330), (340, 330)), fill=255)
    d.polygon(T((560, 356), (720, 356), (720, 700), (560, 700)), fill=255)
    d.polygon(T((720, 700), (720, 760), (650, 830), (470, 830), (470, 730), (560, 730), (560, 700)), fill=255)
    d.polygon(T((300, 600), (444, 600), (444, 830), (360, 830), (300, 770)), fill=255)
    return j


def ink(img, mask, off):
    """Light edge offset up-left, then the dark fill: the icon's stamped look."""
    for colour, (dx, dy) in ((HILITE, off), (INK, (0, 0))):
        layer = Image.new("RGBA", img.size, colour)
        m = ImageChops.offset(mask, dx, dy)
        layer.putalpha(ImageChops.multiply(m, Image.new("L", img.size, colour[3])))
        img = Image.alpha_composite(img, layer)
    return img


def brackets(d, box, arm, w):
    x0, y0, x1, y1 = box
    for cx, cy, sx, sy in ((x0, y0, 1, 1), (x1, y0, -1, 1), (x0, y1, 1, -1), (x1, y1, -1, -1)):
        d.line((cx, cy, cx + sx * arm, cy), fill=LINE, width=w)
        d.line((cx, cy, cx, cy + sy * arm), fill=LINE, width=w)


def pfp():
    # Full-bleed camo so X's circle crop shows camo to the edge; everything sits inside the circle.
    S = 1600
    img = camo(S, S, 25, 7)
    d = ImageDraw.Draw(img)
    d.ellipse((40, 40, S - 40, S - 40), outline=LINE, width=14)
    brackets(d, (330, 330, S - 330, S - 330), 110, 16)
    img = ink(img, stencil_j((S, S), 1.35, S / 2, S / 2), (-10, -10))
    img.convert("RGB").resize((400, 400), Image.LANCZOS).save(f"{OUT}/pfp.png")


def header(text=False):
    # 2x supersampled. Plain camo for now; text=True adds the JMOD wordmark and tagline.
    # X covers the bottom-left with the profile picture and crops top and bottom on phones,
    # so any content stays in the middle band, centred.
    W, H = 3000, 1000
    img = camo(W, H, 25, 41)
    if text:
        d = ImageDraw.Draw(img)
        word = "JMOD"
        font = ImageFont.truetype(FONT, 400)
        tag = "CLASSIC MAPS  //  ONE SANDBOX"
        small = ImageFont.truetype(FONT, 92)
        wb = d.textbbox((0, 0), word, font=font)
        tb = d.textbbox((0, 0), tag, font=small)
        ww, wh = wb[2] - wb[0], wb[3] - wb[1]
        tw, th = tb[2] - tb[0], tb[3] - tb[1]
        gap = 50
        top = (H - (wh + gap + th)) // 2 - 10
        cx = W // 2

        mask = Image.new("L", (W, H), 0)
        md = ImageDraw.Draw(mask)
        md.text((cx - ww // 2 - wb[0], top - wb[1]), word, font=font, fill=255)
        ty = top + wh + gap
        md.text((cx - tw // 2 - tb[0], ty - tb[1]), tag, font=small, fill=255)
        img = ink(img, mask, (-8, -8))

        d = ImageDraw.Draw(img)
        pad_x, pad_y = 150, 70
        brackets(d, (cx - max(ww, tw) // 2 - pad_x, top - pad_y, cx + max(ww, tw) // 2 + pad_x, ty + th + pad_y), 90, 14)
    img.convert("RGB").resize((1500, 500), Image.LANCZOS).save(f"{OUT}/header.png")


if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    pfp()
    header()
