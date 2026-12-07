"""Draws the UFO Deck mascot: UFOverlay's saucer alien beaming down onto a
little bento deck of tiles. Writes assets/ufodeck.png (256 px) and
assets/ufodeck.ico (16-256 px, embedded in the exe by build.rs).

    python tools/make_icon.py

Shapes and colours follow UFOverlay's `mascot()` (src/ui.rs there).
"""
import os
from PIL import Image, ImageDraw

SS = 8  # supersampling
NIGHT = (27, 30, 52, 255)
MINT = (124, 242, 201)
LAVENDER = (185, 167, 255, 255)
BULB = (255, 214, 107, 255)
INK = (30, 28, 52, 255)
BLUSH = (255, 140, 170, 150)
TEXT = (240, 242, 250, 255)
TILE = (44, 48, 78, 255)
TILE_EDGE = (66, 72, 110, 255)


class Canvas:
    def __init__(self, n):
        self.n = n
        self.k = SS
        self.im = Image.new("RGBA", (n * SS, n * SS), (0, 0, 0, 0))

    def layer(self, fn, color):
        lay = Image.new("RGBA", self.im.size, (0, 0, 0, 0))
        fn(ImageDraw.Draw(lay), tuple(color))
        self.im = Image.alpha_composite(self.im, lay)

    def ellipse(self, cx, cy, rx, ry, c):
        k = self.k
        self.layer(lambda d, c: d.ellipse([(cx - rx) * k, (cy - ry) * k, (cx + rx) * k, (cy + ry) * k], fill=c), c)

    def circle(self, cx, cy, r, c):
        self.ellipse(cx, cy, r, r, c)

    def rrect(self, x, y, w, h, r, c, outline=None, width=0):
        k = self.k
        self.layer(lambda d, c: d.rounded_rectangle([x * k, y * k, (x + w) * k, (y + h) * k], r * k, fill=c,
                                                    outline=outline, width=int(width * k)), c)

    def poly(self, pts, c):
        k = self.k
        self.layer(lambda d, c: d.polygon([(x * k, y * k) for x, y in pts], fill=c), c)

    def line(self, ax, ay, bx, by, t, c):
        k = self.k
        def f(d, c):
            d.line([ax * k, ay * k, bx * k, by * k], fill=c, width=max(1, int(t * k)))
            r = t / 2
            for x, y in ((ax, ay), (bx, by)):
                d.ellipse([(x - r) * k, (y - r) * k, (x + r) * k, (y + r) * k], fill=c)
        self.layer(f, c)

    def done(self):
        im = self.im.resize((self.n, self.n), Image.LANCZOS)
        # Fewer distinct colours compress much better (the icon sits in the exe);
        # stays RGBA, which every icon reader takes.
        return im.quantize(128, method=Image.Quantize.FASTOCTREE).convert("RGBA")


def mascot(c, cx, cy, s):
    """UFOverlay's saucer, frozen at a nice moment (eyes open, one rim light lit)."""
    c.circle(cx, cy - s * 0.1, s * 0.25, (150, 240, 220, 235))  # dome
    c.ellipse(cx, cy - s * 0.07, s * 0.19, s * 0.16, (110, 220, 150, 255))  # head
    for dx in (-1, 1):
        ex, ey = cx + dx * s * 0.075, cy - s * 0.1
        c.ellipse(ex, ey, s * 0.036, s * 0.046, INK)
        c.circle(ex + s * 0.012, ey - s * 0.016, s * 0.013, (255, 255, 255, 255))
        c.ellipse(ex + dx * s * 0.03, ey + s * 0.055, s * 0.026, s * 0.014, BLUSH)
    c.line(cx - s * 0.025, cy - s * 0.035, cx + s * 0.025, cy - s * 0.035, s * 0.012, (40, 90, 60, 255))
    c.ellipse(cx - s * 0.1, cy - s * 0.24, s * 0.055, s * 0.025, (255, 255, 255, 120))  # glass shine
    c.ellipse(cx, cy + s * 0.1, s * 0.44, s * 0.1, (120, 104, 200, 255))
    c.ellipse(cx, cy + s * 0.07, s * 0.46, s * 0.11, LAVENDER)
    c.ellipse(cx, cy + s * 0.045, s * 0.28, s * 0.04, (215, 205, 255, 255))
    for i in range(5):
        col = BULB if i == 1 else (255, 214, 107, 120)
        c.circle(cx + (-0.32 + 0.16 * i) * s, cy + s * 0.1, s * 0.027, col)


def deck_icon(n):
    c = Canvas(n)
    f = float(n)
    inset = max(f * 0.03, 0.5)
    c.rrect(inset, inset, f - 2 * inset, f - 2 * inset, f * 0.24, NIGHT)
    small = n <= 32
    if not small:
        for x, y, r, col in ((0.16, 0.18, 0.012, TEXT), (0.84, 0.14, 0.016, MINT + (255,)),
                             (0.86, 0.42, 0.01, LAVENDER), (0.12, 0.46, 0.01, MINT + (255,))):
            c.circle(f * x, f * y, max(f * r, 0.8), col)

    # The deck: a wide lit tile over two small ones (bento).
    gx, gw = f * 0.22, f * 0.56
    gap = f * (0.05 if small else 0.035)
    th = f * (0.17 if small else 0.13)
    top = f * (0.6 if small else 0.62)
    rad = f * 0.04
    c.rrect(gx, top, gw, th, rad, TEXT)  # lit (like an accent tile)
    half = (gw - gap) / 2
    for i in range(2):
        c.rrect(gx + i * (half + gap), top + th + gap, half, th, rad, TILE,
                outline=None if small else TILE_EDGE, width=f * 0.006)
    if not small:
        # a mic on the lit tile
        mx, my = gx + f * 0.06, top + th / 2
        c.rrect(mx - f * 0.012, my - f * 0.035, f * 0.024, f * 0.045, f * 0.012, INK)
        c.line(mx, my + f * 0.022, mx, my + f * 0.036, f * 0.008, INK)
        c.line(mx - f * 0.012, my + f * 0.036, mx + f * 0.012, my + f * 0.036, f * 0.008, INK)
        c.rrect(gx + f * 0.11, my - f * 0.008, f * 0.2, f * 0.016, f * 0.008, (30, 28, 52, 110))

    # Saucer and its beam onto the deck.
    s = f * (0.86 if small else 0.62)
    cx, cy = f / 2, f * (0.3 if small else 0.31)
    if not small:
        b0, b1 = cy + s * 0.11, top + th * 0.4
        c.poly([(cx - s * 0.12, b0), (cx + s * 0.12, b0), (cx + gw * 0.42, b1), (cx - gw * 0.42, b1)], MINT + (52,))
        c.poly([(cx - s * 0.06, b0), (cx + s * 0.06, b0), (cx + gw * 0.22, b1), (cx - gw * 0.22, b1)], MINT + (40,))
    mascot(c, cx, cy, s)
    return c.done()


def ico(images):
    """PNG-compressed .ico."""
    import io, struct
    blobs = []
    for im in images:
        b = io.BytesIO()
        im.save(b, "PNG", optimize=True)
        blobs.append((im.size[0], b.getvalue()))
    out = struct.pack("<HHH", 0, 1, len(blobs))
    off = 6 + 16 * len(blobs)
    for n, data in blobs:
        out += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(data), off)
        off += len(data)
    return out + b"".join(d for _, d in blobs)


if __name__ == "__main__":
    root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets")
    os.makedirs(root, exist_ok=True)
    sizes = [16, 24, 32, 48, 64, 128, 256]
    imgs = [deck_icon(n) for n in sizes]
    imgs[-1].save(os.path.join(root, "ufodeck.png"), optimize=True)
    with open(os.path.join(root, "ufodeck.ico"), "wb") as fh:
        fh.write(ico(imgs))
    print("wrote assets/ufodeck.png and assets/ufodeck.ico")
