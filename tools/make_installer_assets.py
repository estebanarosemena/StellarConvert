"""Draws what the Windows installer needs, into build/installer-assets/ (git-ignored):

    python tools/make_installer_assets.py        (from the repository root; packaging/build-installer.ps1 runs it)

  StellarConvert.ico        the app icon: 16 to 40 px drawn by hand (pixel-aligned, as StellarHub draws its small
                            sizes), 48 px and up from src-tauri/icons/icon.png
  wizard-*.png              the installer artwork, at every size Inno Setup asks for (100 to 250 % scaling), drawn
                            the same way as StellarHub's (packaging/make_assets.py there) and StellarVisor's
  icon-preview.png          the app icon at each size (the 16 px one again 4x, to judge its pixels), on a light and a
                            dark background, for review

StellarConvert opens no file by default and registers no file type (packaging/StellarConvert.iss adds a right-click
entry instead), so unlike StellarVisor it needs no per-kind file icons: the entry shows the program's own icon.

Needs Python 3 and Pillow. Nothing here is a binary to keep in sync: change a drawing and run it again."""
import math
import os
import random

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "build", "installer-assets")
FONTS = os.path.join(ROOT, "src", "fonts")
LOGO_PNG = os.path.join(ROOT, "src-tauri", "icons", "icon.png")

CORAL, ICE = (255, 122, 102), (158, 214, 255)
NAVY = (10, 17, 34)


# ---------------------------------------------------------------- helpers (as in StellarHub's stellarhub/tray.py)

def _field(w, h, fn, res=96):
    """a smooth RGBA field: fn(u, v) -> (r, g, b, a) evaluated on a small grid, then scaled up"""
    gw, gh = res, max(2, round(res * h / w))
    small = Image.new("RGBA", (gw, gh))
    small.putdata([fn((x + .5) / gw, (y + .5) / gh) for y in range(gh) for x in range(gw)])
    return small.resize((w, h), Image.BICUBIC)


def _mix(a, b, t):
    t = 0.0 if t < 0 else 1.0 if t > 1 else t
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def _layer(s, color, mask):
    im = Image.new("RGBA", (s, s) if isinstance(s, int) else s, color + (0,))
    im.putalpha(mask)
    return im


def _font(name, size, weight):
    f = ImageFont.truetype(os.path.join(FONTS, name), size)
    try:
        f.set_variation_by_axes([weight])
    except (OSError, AttributeError):
        pass
    return f


def _stroke(draw, pts, width):
    """a polyline with round ends and joins (SVG's stroke-linecap and stroke-linejoin round)"""
    draw.line(pts, fill=255, width=max(1, round(width)))
    r = width / 2
    for x, y in pts:
        draw.ellipse((x - r, y - r, x + r, y + r), fill=255)


# ---------------------------------------------------------------- the logo

# the two arrows on the planet (src/img/logo.svg, its units): one thing goes in (left to right, above), another comes
# out (right to left, below); each a shaft and a chevron
ARROWS = (((101, 104), (151, 104)), ((140, 93), (151, 104), (140, 115)),
          ((155, 130), (105, 130)), ((116, 119), (105, 130), (116, 141)))


def logo(size=64, tile=True):
    """The StellarConvert icon, drawn as src/img/logo.svg: StellarHub's tile and ice ring (stellarhub/tray.py there)
    around a coral planet with two arrows on it, where StellarHub has its plain planet and StellarVisor its sheet of
    paper. Small sizes use a simplified, pixel-aligned drawing (the planet a little larger, from 32 px its two arrows,
    bolder); from 48 px up it gets the shading, the ring's shadow on the planet, the glow and a few stars.
    tile=False draws only the planet and its ring (the installer artwork puts them on its own sky)."""
    tier = 0 if size <= 20 else 1 if size <= 40 else 2
    k = 16 if size <= 40 else 8 if size <= 128 else max(2, min(4, 2400 // size))  # drawn large, then scaled down
    s = size * k
    u = s / 256                                       # one unit of src/img/logo.svg on the canvas
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))

    # --- the tile
    inset = (0, .03, .04)[tier] * s
    radius = (.22, .22, .225)[tier] * s
    box = (inset, inset, s - inset - 1, s - inset - 1)
    clip = Image.new("L", (s, s), 0)
    ImageDraw.Draw(clip).rounded_rectangle(box, radius=radius, fill=255)
    if tile:
        top, bottom = (27, 42, 78), (7, 11, 22)
        warm = (58, 30, 44)

        def bg(u_, v):
            c = _mix(top, bottom, v ** .85)
            d = math.hypot(u_ - .48, v - .6) / .5
            c = _mix(c, warm, (1 - d) * .55 if d < 1 else 0)
            d2 = math.hypot(u_ - .82, v - .12) / .45
            c = _mix(c, (30, 52, 84), (1 - d2) * .5 if d2 < 1 else 0)
            return c + (255,)
        space = _field(s, s, bg, res=48)
        if tier == 2:  # a few faint stars, away from the planet and its ring
            rnd = random.Random(11)
            sd = ImageDraw.Draw(space)
            for _ in range(18):
                x, y = rnd.uniform(.1, .9) * s, rnd.uniform(.08, .92) * s
                if math.hypot(x / s - .5, y / s - .53) < .3:
                    continue
                r = s * rnd.choice((.0045, .0045, .006, .008))
                sd.ellipse((x - r, y - r, x + r, y + r),
                           fill=_mix((40, 60, 100), (230, 242, 255), rnd.uniform(.4, 1)) + (255,))
            # the faint coral glow behind the planet (logo.svg: r 70 at 128, 136, 14 %, blurred)
            glow = Image.new("L", (s, s), 0)
            ImageDraw.Draw(glow).ellipse((58 * u, 66 * u, 198 * u, 206 * u), fill=36)
            space.alpha_composite(_layer(s, CORAL, glow.filter(ImageFilter.GaussianBlur(13 * u))))
        img.paste(space, (0, 0), clip)
        rim = Image.new("L", (s, s), 0)
        ImageDraw.Draw(rim).rounded_rectangle(box, radius=radius, outline=255,
                                              width=max(1, round(s * (.012, .01, .007)[tier])))
        fade = Image.linear_gradient("L").resize((s, s)).point(
            lambda v: int((70, 90, 120)[tier] * max(0, 1 - v / 160) ** 1.5))
        img.alpha_composite(_layer(s, (200, 228, 255), ImageChops.multiply(rim, fade)))

    # --- geometry (fractions of the canvas; tier 2 is logo.svg's, the small tiers a little bolder)
    cx, cy = .5 * s, .53 * s
    rx, ry = (.42, .41, .385)[tier] * s, (.15, .145, .135)[tier] * s
    rw = (.1, .08, .064)[tier] * s
    tilt = 16 if tier == 0 else 20
    px = s / size                                     # one icon pixel on the canvas
    snap = (lambda v: round(v / px) * px) if tier < 2 else (lambda v: v)
    g = 1.0                                           # the planet's scale around its centre (128, 132)
    if tier == 0:  # pixel-align the planet: a whole, even number of pixels across, centred on the grid
        d = 2 * round(size * .25)
        pcx, pcy, pr = size / 2 * px, size / 2 * px, d / 2 * px
        cx, cy = pcx, pcy
    else:
        g = 1.0 if tier == 2 else 1.12
        pcx, pcy, pr = 128 * u, snap(132 * u), snap(54 * g * u)
        if tier == 1:
            cy = pcy

    ring = Image.new("L", (s, s), 0)
    ImageDraw.Draw(ring).ellipse((cx - rx, cy - ry, cx + rx, cy + ry), outline=255, width=round(rw))
    upper = Image.new("L", (s, s), 0)
    ImageDraw.Draw(upper).rectangle((0, 0, s, cy), fill=255)
    ring = ring.rotate(tilt, resample=Image.BICUBIC, center=(cx, cy))
    upper = upper.rotate(tilt, resample=Image.NEAREST, center=(cx, cy))
    big = size >= 200
    if big:
        upper = upper.filter(ImageFilter.GaussianBlur(s * .035))

    def hint(m):
        """small sizes: snap each shape's edge pixels toward fully on or off, so lines stay crisp"""
        if tier == 2:
            return m
        lo, hi = (45, 175) if tier == 0 else (35, 220)
        return m.resize((size, size), Image.BOX).point(
            lambda v: 0 if v < lo else 255 if v > hi else int((v - lo) * 255 / (hi - lo))).resize((s, s), Image.NEAREST)
    ring = hint(ring)
    back = ImageChops.multiply(ring, upper)
    front = ImageChops.subtract(ring, back)
    if tier:
        gp = s * .011
        wide = Image.new("L", (s, s), 0)
        ImageDraw.Draw(wide).ellipse((cx - rx - gp, cy - ry - gp, cx + rx + gp, cy + ry + gp), outline=255,
                                     width=round(rw + 2 * gp))
        wide = wide.rotate(tilt, resample=Image.BICUBIC, center=(cx, cy))
        wide = ImageChops.subtract(hint(wide), upper)

    def ring_color(dim):
        def f(u_, v):
            c = _mix((226, 244, 255), ICE, u_ * 1.3) if not dim else _mix((150, 200, 240), (104, 158, 214), u_)
            return c + (255,)
        return _field(s, s, f, res=24)
    b = ring_color(True) if tier else _layer(s, (120, 176, 230), back)
    b.putalpha(back)
    img.alpha_composite(b)

    # --- the planet: coral, lit from the top left (logo.svg: #FFB29E, #FF7F6B at 55 %, #C94450, from (90, 80) to
    # (166, 186), scaled with the planet)
    planet = Image.new("L", (s, s), 0)
    ImageDraw.Draw(planet).ellipse((pcx - pr, pcy - pr, pcx + pr, pcy + pr), fill=255)
    planet = hint(planet)
    sc = pr / (54 * u)                                # the drawn planet against logo.svg's

    def at(x, y):
        """a point of logo.svg (its units), moved and scaled with the planet, on the canvas"""
        return pcx + (x - 128) * u * sc, pcy + (y - 132) * u * sc
    gx0, gy0 = at(90, 80)
    gx1, gy1 = at(166, 186)
    gdx, gdy = (gx1 - gx0) / s, (gy1 - gy0) / s

    def coral(u_, v):
        t = ((u_ - gx0 / s) * gdx + (v - gy0 / s) * gdy) / (gdx * gdx + gdy * gdy)  # along the gradient
        if tier == 0:
            return _mix((255, 162, 140), (234, 100, 86), t) + (255,)
        c = _mix((255, 178, 158), (255, 127, 107), t / .55) if t < .55 else _mix((255, 127, 107), (201, 68, 80),
                                                                                (t - .55) / .45)
        return c + (255,)
    paint = _field(s, s, coral, res=64)
    paint.putalpha(planet)
    img.alpha_composite(paint)

    if size >= 32:  # the two arrows (logo.svg: #FFE1D6, 8.5 wide, round ends); bolder at small sizes
        arrows = Image.new("L", (s, s), 0)
        ad = ImageDraw.Draw(arrows)
        lw = 8.5 * u * sc if tier == 2 else max(8.5 * u * sc * 1.25, 1.15 * px)
        for path in ARROWS:
            _stroke(ad, [at(x, y) for x, y in path], lw)
        arrows = hint(arrows)
        img.alpha_composite(_layer(s, (255, 225, 214), ImageChops.multiply(arrows, planet)))

    if tier == 2:  # the ring's shadow on the planet
        sh = front.transform((s, s), Image.AFFINE, (1, 0, 0, 0, 1, s * .028)).filter(
            ImageFilter.GaussianBlur(s * (.022 if big else .008)))
        sh = ImageChops.multiply(sh, planet).point(lambda v: int(v * (.36 if big else .5)))
        img.alpha_composite(_layer(s, (90, 16, 34), sh))
    if tier:  # a sliver of space between the ring and the planet
        gap = ImageChops.multiply(ImageChops.subtract(wide, front), planet).point(
            lambda v: int(v * (.45 if big else .85 if tier == 2 else .6)))
        if big:
            gap = gap.filter(ImageFilter.GaussianBlur(s * .004))
        img.alpha_composite(_layer(s, (24, 20, 40), gap))
    f = ring_color(False) if tier else _layer(s, (196, 234, 255), front)
    f.putalpha(front)
    img.alpha_composite(f)

    if tile:
        img.putalpha(ImageChops.multiply(img.getchannel("A"), clip))
    return img.resize((size, size), Image.LANCZOS if k <= 8 else Image.BOX)


_PNG = None


def app_icon(size):
    """16 to 40 px drawn for their size; 48 px and up are the app's own icon (src-tauri/icons/icon.png) scaled down"""
    global _PNG
    if size <= 40:
        return logo(size)
    if _PNG is None:
        _PNG = Image.open(LOGO_PNG).convert("RGBA")
    return _PNG.resize((size, size), Image.LANCZOS)


def save_ico(path, frames):
    sizes = sorted(frames)
    imgs = [frames[s] for s in sizes]
    imgs[-1].save(path, format="ICO", sizes=[(s, s) for s in sizes], append_images=imgs[:-1], bitmap_format="png")


# ---------------------------------------------------------------- the installer artwork (as StellarHub's)

SPACE_TOP, SPACE_BOTTOM = (6, 10, 20), (14, 22, 42)


def _space(w, h, seed):
    m = Image.linear_gradient("L").resize((w, h), Image.BICUBIC)
    img = Image.composite(Image.new("RGBA", (w, h), SPACE_BOTTOM + (255,)),
                          Image.new("RGBA", (w, h), SPACE_TOP + (255,)), m)
    for col, alpha, (gx, gy), gr in ((CORAL, 30, (.1, .95), .7), (ICE, 18, (.95, .05), .6), (CORAL, 22, (.5, .4), .45)):
        glow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        r = w * gr
        ImageDraw.Draw(glow).ellipse((w * gx - r, h * gy - r, w * gx + r, h * gy + r), fill=col + (alpha,))
        img = Image.alpha_composite(img, glow.filter(ImageFilter.GaussianBlur(r * .5)))
    rnd = random.Random(seed)
    stars = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    sd = ImageDraw.Draw(stars)
    for _ in range(int(w * h / 1500)):
        x, y = rnd.random() * w, rnd.random() * h
        s = rnd.choice((.6, .6, .8, 1, 1.3)) * w / 202
        a = rnd.randint(50, 210)
        col = ICE if rnd.random() < .25 else (255, 255, 255)
        sd.ellipse((x - s / 2, y - s / 2, x + s / 2, y + s / 2), fill=col + (a,))
    return Image.alpha_composite(img, stars)


def wizard_large(w, h):
    """Welcome and finish pages: the logo large, faint orbits around it, the name below."""
    k = 2
    W, H = w * k, h * k
    img = _space(W, H, seed=7)
    cx, cy = W * .5, H * .38
    orbits = Image.new("L", (W, H), 0)
    od = ImageDraw.Draw(orbits)
    lw = max(1, round(W / 202 * 1.1))
    for rx, ry, a in ((.62, .19, 60), (.86, .27, 40), (1.18, .37, 26)):
        od.ellipse((cx - W * rx, cy - W * ry, cx + W * rx, cy + W * ry), outline=a, width=lw)
    orbits = orbits.rotate(20, resample=Image.BICUBIC, center=(cx, cy))
    layer = Image.new("RGBA", (W, H), ICE + (0,))
    layer.putalpha(orbits)
    img = Image.alpha_composite(img, layer)
    md = ImageDraw.Draw(img)
    t, a = math.radians(130), math.radians(20)
    ox, oy = W * (.62 - .0055) * math.cos(t), W * (.19 - .0055) * math.sin(t)
    mx, my, mr = cx + ox * math.cos(a) + oy * math.sin(a), cy - ox * math.sin(a) + oy * math.cos(a), W * .018
    md.ellipse((mx - mr, my - mr, mx + mr, my + mr), fill=(255, 196, 182, 230))
    halo = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    r = W * .3
    ImageDraw.Draw(halo).ellipse((cx - r, cy - r, cx + r, cy + r), fill=CORAL + (50,))
    img = Image.alpha_composite(img, halo.filter(ImageFilter.GaussianBlur(W * .12)))
    g = logo(int(W * 1.1), tile=False)
    img.alpha_composite(g, (int(cx - g.width * .5), int(cy - g.height * .53)))
    f = _font("unbounded-latin.woff2", int(W * .1), 560)
    text = "StellarConvert"
    tw = f.getlength(text)
    if tw > W * .9:  # a longer name than StellarHub's: keep a margin on both sides
        f = _font("unbounded-latin.woff2", int(W * .1 * W * .9 / tw), 560)
        tw = f.getlength(text)
    ty = H * .79
    ImageDraw.Draw(img).text((cx - tw / 2, ty), text, font=f, fill=(238, 242, 249, 255))
    lw2, lh = W * .16, max(2, round(W * .011))
    bar = Image.linear_gradient("L").rotate(90).resize((int(lw2), lh))
    line = Image.composite(Image.new("RGBA", bar.size, ICE + (255,)), Image.new("RGBA", bar.size, CORAL + (255,)), bar)
    img.alpha_composite(line, (int(cx - lw2 / 2), int(ty + W * .175)))
    return img.resize((w, h), Image.LANCZOS).convert("RGB")


def wizard_small(size):
    return app_icon(size)


def wizard_back(w, h):
    """Background of every wizard page: the app's navy, barely-there stars and glows, one faint orbit."""
    m = Image.linear_gradient("L").resize((w, h), Image.BICUBIC)
    img = Image.composite(Image.new("RGBA", (w, h), (6, 10, 20, 255)), Image.new("RGBA", (w, h), (11, 18, 36, 255)), m)
    for col, alpha, (gx, gy), gr in ((CORAL, 16, (.02, 1.0), .42), (ICE, 10, (1.0, .0), .4)):
        glow = Image.new("RGBA", (w, h), (0, 0, 0, 0))
        r = w * gr
        ImageDraw.Draw(glow).ellipse((w * gx - r, h * gy - r, w * gx + r, h * gy + r), fill=col + (alpha,))
        img = Image.alpha_composite(img, glow.filter(ImageFilter.GaussianBlur(r * .5)))
    k = 2
    orbit = Image.new("L", (w * k, h * k), 0)
    ox, oy, rx, ry, a = w * k * .98, h * k * 1.02, w * k * .62, h * k * .3, math.radians(14)
    pts = [(ox + rx * math.cos(t) * math.cos(a) + ry * math.sin(t) * math.sin(a),
            oy - rx * math.cos(t) * math.sin(a) + ry * math.sin(t) * math.cos(a))
           for t in (i * math.pi / 180 for i in range(361))]
    ImageDraw.Draw(orbit).line(pts, fill=24, width=max(1, round(k * w / 596)))
    orbit = orbit.resize((w, h), Image.LANCZOS)
    layer = Image.new("RGBA", (w, h), ICE + (0,))
    layer.putalpha(orbit)
    img = Image.alpha_composite(img, layer)
    rnd = random.Random(5)
    stars = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    sd = ImageDraw.Draw(stars)
    for _ in range(int(w * h / 5200)):
        x, y = rnd.random() * w, rnd.random() * h
        r = rnd.choice((.5, .5, .7, .9)) * w / 596
        col = ICE if rnd.random() < .3 else (255, 255, 255)
        sd.ellipse((x - r, y - r, x + r, y + r), fill=col + (rnd.randint(30, 110),))
    return Image.alpha_composite(img, stars).convert("RGB")


# ---------------------------------------------------------------- review

def preview(app, path):
    """The app icon at each size (the 16 px one again 4x, to judge its pixels), on a light and on a dark background."""
    cols = [256, 128, 64, 48, 40, 32, 24, 20, 16]
    zoom = 4
    half = sum(cols) + 16 * zoom + 20 * len(cols) + 40
    W, H = half * 2, 276
    img = Image.new("RGB", (W, H))
    d = ImageDraw.Draw(img)
    for side, bg in enumerate(((243, 244, 247), (30, 32, 38))):
        d.rectangle((side * half, 0, (side + 1) * half, H), fill=bg)
        x = side * half + 16
        for c in cols:
            im = app[c]
            img.paste(im, (x, 10 + (256 - c) // 2), im)
            x += c + 20
        z = app[16].resize((16 * zoom, 16 * zoom), Image.NEAREST)
        img.paste(z, (x, 10 + (256 - 16 * zoom) // 2), z)
    img.save(path, optimize=True)


def main():
    os.makedirs(OUT, exist_ok=True)
    app = {s: app_icon(s) for s in (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)}
    save_ico(os.path.join(OUT, "StellarConvert.ico"), app)
    # sizes from the Inno Setup help: the image area at 100, 125, 150, 175 and 250 % scaling
    for w, h in ((202, 386), (269, 515), (336, 643), (403, 772), (534, 1022)):
        wizard_large(w, h).save(os.path.join(OUT, f"wizard-{w}.png"), optimize=True)
    for s in (58, 77, 97, 116, 159):
        wizard_small(s).save(os.path.join(OUT, f"wizard-small-{s}.png"), optimize=True)
    # the page background, at the sizes the Inno Setup help lists for 100, 125, 150, 200 and 250 % scaling
    for w, h in ((596, 432), (796, 576), (994, 720), (1272, 922), (1630, 1148)):
        wizard_back(w, h).save(os.path.join(OUT, f"wizard-back-{w}.png"), optimize=True)
    preview(app, os.path.join(OUT, "icon-preview.png"))
    print("installer assets ->", OUT)


if __name__ == "__main__":
    main()
