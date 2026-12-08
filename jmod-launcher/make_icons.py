"""Draws the jmod icon options into icon-options/ (no fonts: shapes only)."""
import random
from PIL import Image, ImageDraw, ImageChops, ImageFilter

K = 4
S = 1024 * K
OUT = "icon-options"


def P(*pts):
    return [(x * K, y * K) for x, y in pts]


def tile_mask(shape="rounded"):
    m = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(m)
    if shape == "rounded":
        d.rounded_rectangle((84 * K, 84 * K, 940 * K, 940 * K), radius=180 * K, fill=255)
    return m


def stencil_j(scale=1.0, dx=0, dy=0):
    """Blocky stencil J, as a mask."""
    j = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(j)
    def T(*pts):
        return P(*[(512 + (x - 510) * scale + dx, 530 + (y - 530) * scale + dy) for x, y in pts])
    d.polygon(T((340, 230), (700, 230), (720, 250), (720, 330), (340, 330)), fill=255)
    d.polygon(T((560, 356), (720, 356), (720, 700), (560, 700)), fill=255)
    d.polygon(T((720, 700), (720, 760), (650, 830), (470, 830), (470, 730), (560, 730), (560, 700)), fill=255)
    d.polygon(T((300, 600), (444, 600), (444, 830), (360, 830), (300, 770)), fill=255)
    return j


def solid_j(scale=1.0, dx=0, dy=0):
    """The same J without stencil gaps (for metal and stamped looks)."""
    j = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(j)
    def T(*pts):
        return P(*[(512 + (x - 510) * scale + dx, 530 + (y - 530) * scale + dy) for x, y in pts])
    d.polygon(T((340, 230), (700, 230), (720, 250), (720, 330), (340, 330)), fill=255)
    d.polygon(T((560, 320), (720, 320), (720, 760), (650, 830), (360, 830), (300, 770), (300, 600),
                (444, 600), (444, 730), (560, 730)), fill=255)
    return j


def fill(mask, rgba):
    layer = Image.new("RGBA", (S, S), rgba)
    layer.putalpha(ImageChops.multiply(mask, Image.new("L", (S, S), rgba[3])) if rgba[3] < 255 else mask)
    return layer


def camo(shades, base, seed, cell=64, n=260):
    random.seed(seed)
    c = Image.new("RGB", (cell, cell), base)
    d = ImageDraw.Draw(c)
    for _ in range(n):
        x, y = random.randrange(cell), random.randrange(cell)
        w, h = random.choice([(1, 1), (2, 1), (1, 2), (2, 2), (3, 2), (2, 3)])
        d.rectangle((x, y, x + w - 1, y + h - 1), fill=random.choice(shades))
    return c.resize((S, S), Image.NEAREST)


def brackets(img, col, inset=300, arm=70, w=10):
    d = ImageDraw.Draw(img)
    for sx, sy in [(1, 1), (-1, 1), (1, -1), (-1, -1)]:
        cx, cy = 512 + sx * inset, 512 + sy * inset
        d.line(P((cx, cy), (cx - sx * arm, cy)), fill=col, width=w * K)
        d.line(P((cx, cy), (cx, cy - sy * arm)), fill=col, width=w * K)


def camo_tile(shades, base, seed, border, outline):
    tile = tile_mask()
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    img.paste(camo(shades, base, seed), (0, 0), tile)
    d = ImageDraw.Draw(img)
    d.rounded_rectangle((84 * K, 84 * K, 940 * K, 940 * K), radius=180 * K, outline=outline, width=10 * K)
    d.rounded_rectangle((120 * K, 120 * K, 904 * K, 904 * K), radius=150 * K, outline=border, width=6 * K)
    brackets(img, border)
    return img, tile


def with_shadow(img, glyph, tile, colour, shadow=(12, 14, 10, 230), off=(10, 12)):
    sh = ImageChops.offset(glyph, off[0] * K, off[1] * K)
    s = Image.new("RGBA", (S, S), shadow)
    s.putalpha(ImageChops.multiply(sh, tile))
    img = Image.alpha_composite(img, s)
    return Image.alpha_composite(img, fill(glyph, colour))


def save(img, name):
    img.resize((1024, 1024), Image.LANCZOS).save(f"{OUT}/{name}.png")


# 1. Woodland stencil (the current one)
img, tile = camo_tile([(30, 35, 27), (48, 55, 40), (58, 64, 46), (24, 28, 22)], (38, 44, 34), 2009,
                      (150, 140, 105, 255), (20, 22, 18, 255))
save(with_shadow(img, stencil_j(), tile, (214, 196, 150, 255)), "1-woodland-stencil")

# 2. Desert stencil: tan digital camo, dark brown J
img, tile = camo_tile([(176, 150, 108), (150, 124, 88), (198, 176, 132), (128, 104, 72)], (184, 160, 118), 7,
                      (70, 54, 36, 255), (60, 46, 30, 255))
save(with_shadow(img, stencil_j(), tile, (58, 42, 28, 255), shadow=(255, 240, 210, 120), off=(-6, -6)),
     "2-desert-stencil")

# 3. Arctic / urban: grey digital camo, black J
img, tile = camo_tile([(150, 156, 160), (118, 124, 130), (186, 190, 192), (92, 98, 104)], (140, 146, 150), 41,
                      (30, 32, 34, 255), (30, 32, 34, 255))
save(with_shadow(img, stencil_j(), tile, (22, 24, 26, 255), shadow=(230, 234, 236, 140), off=(-6, -6)),
     "3-urban-stencil")

# 4. MW2 title: brushed silver J on black
tile = tile_mask()
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
img.paste(Image.new("RGB", (S, S), (14, 15, 16)), (0, 0), tile)
ImageDraw.Draw(img).rounded_rectangle((84 * K, 84 * K, 940 * K, 940 * K), radius=180 * K,
                                      outline=(70, 74, 78, 255), width=8 * K)
g = solid_j(1.05)
grad = Image.new("RGB", (1, 256))
for y in range(256):
    t = y / 255
    v = 235 - 120 * t if t < 0.5 else 175 - 60 * (t - 0.5) * 2 + (40 if 0.5 < t < 0.56 else 0)
    grad.putpixel((0, y), (int(v), int(v * 1.01), int(v * 1.04)))
metal = grad.resize((S, S)).convert("RGBA")
random.seed(3)
brush = Image.effect_noise((S // 8, S // 8), 18).resize((S, S)).filter(ImageFilter.BoxBlur(2))
metal = Image.blend(metal, Image.merge("RGBA", (brush, brush, brush, Image.new("L", (S, S), 255))), 0.12)
edge = ImageChops.subtract(g.filter(ImageFilter.MaxFilter(9)), g)
img = Image.alpha_composite(img, fill(ImageChops.offset(g, 0, 14 * K), (0, 0, 0, 255)))
metal.putalpha(g)
img = Image.alpha_composite(img, metal)
img = Image.alpha_composite(img, fill(edge, (40, 42, 46, 255)))
save(img, "4-silver-title")

# 5. Dog tag: stamped steel tag with the J pressed in, chain hole
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
tag = Image.new("L", (S, S), 0)
td = ImageDraw.Draw(tag)
td.rounded_rectangle((210 * K, 130 * K, 814 * K, 900 * K), radius=150 * K, fill=255)
td.ellipse(P((462, 170), (562, 270)), fill=0)
steel = Image.new("RGB", (S, S), (176, 182, 188))
sd = ImageDraw.Draw(steel)
for i in range(0, 256):
    v = int(200 - i * 0.25)
    sd.rectangle((0, i * S // 256, S, (i + 1) * S // 256), fill=(v, v + 4, v + 8))
img.paste(steel, (0, 0), tag)
d = ImageDraw.Draw(img)
d.rounded_rectangle((210 * K, 130 * K, 814 * K, 900 * K), radius=150 * K, outline=(96, 100, 106, 255), width=10 * K)
d.rounded_rectangle((250 * K, 310 * K, 774 * K, 860 * K), radius=110 * K, outline=(140, 146, 152, 255), width=6 * K)
d.ellipse(P((462, 170), (562, 270)), outline=(96, 100, 106, 255), width=8 * K)
for i in range(7):
    a = 380 + i * 0  # bead chain hint
d.arc(P((380, 40), (644, 240)), 200, 340, fill=(120, 124, 130, 255), width=12 * K)
g = solid_j(0.72, 0, 70)
img = Image.alpha_composite(img, fill(ImageChops.offset(g, -5 * K, -5 * K), (235, 238, 242, 255)))
img = Image.alpha_composite(img, fill(ImageChops.offset(g, 5 * K, 5 * K), (70, 74, 80, 255)))
img = Image.alpha_composite(img, fill(g, (130, 136, 142, 255)))
save(img, "5-dog-tag")

# 6. Spec Ops patch: round olive patch, stitched edge, J over chevrons
img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.ellipse(P((80, 80), (944, 944)), fill=(34, 38, 30, 255))
d.ellipse(P((100, 100), (924, 924)), fill=(74, 82, 56, 255))
for a in range(0, 360, 6):
    d.arc(P((122, 122), (902, 902)), a, a + 3, fill=(200, 186, 140, 255), width=6 * K)
g = stencil_j(0.56, 0, -95)
img = Image.alpha_composite(img, fill(ImageChops.offset(g, 7 * K, 8 * K), (24, 26, 20, 220)))
img = Image.alpha_composite(img, fill(g, (222, 206, 160, 255)))
d = ImageDraw.Draw(img)
for i, y in enumerate((720, 790)):
    d.line(P((352, y + 20), (512, y - 50), (672, y + 20)), fill=(24, 26, 20, 220), width=40 * K, joint="curve")
    d.line(P((345, y + 12), (505, y - 58), (665, y + 12)), fill=(222, 206, 160, 255), width=40 * K, joint="curve")
save(img, "6-spec-ops-patch")

# contact sheet: 3 x 2, numbered left to right, top to bottom
names = ["1-woodland-stencil", "2-desert-stencil", "3-urban-stencil", "4-silver-title", "5-dog-tag", "6-spec-ops-patch"]
sheet = Image.new("RGB", (3 * 420 + 40, 2 * 420 + 40), (236, 236, 232))
for i, n in enumerate(names):
    im = Image.open(f"{OUT}/{n}.png").resize((400, 400), Image.LANCZOS)
    x, y = 20 + (i % 3) * 420, 20 + (i // 3) * 420
    sheet.paste(im, (x + 10, y + 10), im)
    # number pips in the corner (no fonts available): i+1 dots
    sd = ImageDraw.Draw(sheet)
    for k in range(i + 1):
        sd.ellipse((x + 8 + k * 16, y + 4, x + 20 + k * 16, y + 16), fill=(40, 40, 40))
sheet.save(f"{OUT}/sheet.png")
