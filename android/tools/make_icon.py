"""DDM's Comet for Android, from the desktop's own geometry (tools/icon/comet_logo.py), as vector
drawables, so it is sharp at every density without a picture per size:

- ic_launcher_background: the night sky filling the adaptive icon's square, its stars and gloss;
- ic_launcher_foreground: the comet (halo, side streaks, tail, head) placed as on the desktop's
  tile, the tile being the part of the square a launcher shows (72 of 108 dp);
- ic_launcher_monochrome: the mark alone (head and tail held apart by a ring of nothing), for
  Android 13's themed icons;
- ic_stat_ddm: the mark for the status bar (white, 24 dp);
- ddm_comet_tile: the whole tile as the desktop draws it (squircle, stars, comet, rim), for the
  app's own screens (About, the empty lists, the pairing screen).

    python android/tools/make_icon.py

Writes into android/app/src/main/res/drawable. Pure Python: no renderer needed.
"""

import math
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "tools" / "icon"))
import comet_logo as cl  # noqa: E402  (the desktop's geometry and palette)

RES = ROOT / "android" / "app" / "src" / "main" / "res"
OUT = RES / "drawable"
# The adaptive icon's layers exist from Android 8 (gradients in vectors from 7): only there.
OUT26 = RES / "drawable-v26"
MASTER = ROOT / "art" / "Dannex Download Manager.png"
DENSITIES = {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}


def hexa(color: str, alpha: float = 1.0) -> str:
    """#RRGGBB with an opacity as Android's #AARRGGBB."""
    a = max(0, min(255, round(alpha * 255)))
    return f"#{a:02X}{color.lstrip('#').upper()}"


def n(v: float) -> str:
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


class Map:
    """Drawing units (the desktop's 1000-unit square) to the drawable's viewport."""

    def __init__(self, scale: float, dx: float, dy: float):
        self.s, self.dx, self.dy = scale, dx, dy

    def p(self, x, y):
        return x * self.s + self.dx, y * self.s + self.dy

    def r(self, v):
        return v * self.s


def poly_d(m: Map, pts) -> str:
    out = []
    for i, (x, y) in enumerate(pts):
        X, Y = m.p(x, y)
        out.append(("M" if i == 0 else "L") + f"{n(X)},{n(Y)}")
    return " ".join(out) + " Z"


def circle_d(m: Map, cx, cy, r) -> str:
    X, Y = m.p(cx, cy)
    R = m.r(r)
    return f"M{n(X - R)},{n(Y)} A{n(R)},{n(R)} 0 1 1 {n(X + R)},{n(Y)} A{n(R)},{n(R)} 0 1 1 {n(X - R)},{n(Y)} Z"


def ellipse_d(m: Map, cx, cy, rx, ry) -> str:
    X, Y = m.p(cx, cy)
    RX, RY = m.r(rx), m.r(ry)
    return f"M{n(X - RX)},{n(Y)} A{n(RX)},{n(RY)} 0 1 1 {n(X + RX)},{n(Y)} A{n(RX)},{n(RY)} 0 1 1 {n(X - RX)},{n(Y)} Z"


def items(stops) -> str:
    out = []
    for st in stops:
        o, c, a = (tuple(st) + (1,))[:3]
        out.append(f'                <item android:offset="{o}" android:color="{hexa(c, a)}" />')
    return "\n".join(out)


def lin_fill(m: Map, x1, y1, x2, y2, stops) -> str:
    X1, Y1 = m.p(x1, y1)
    X2, Y2 = m.p(x2, y2)
    return (f'        <aapt:attr name="android:fillColor">\n'
            f'            <gradient android:type="linear" android:startX="{n(X1)}" android:startY="{n(Y1)}"'
            f' android:endX="{n(X2)}" android:endY="{n(Y2)}">\n{items(stops)}\n'
            f'            </gradient>\n        </aapt:attr>\n')


def rad_fill(m: Map, cx, cy, r, stops) -> str:
    X, Y = m.p(cx, cy)
    return (f'        <aapt:attr name="android:fillColor">\n'
            f'            <gradient android:type="radial" android:centerX="{n(X)}" android:centerY="{n(Y)}"'
            f' android:gradientRadius="{n(m.r(r))}">\n{items(stops)}\n'
            f'            </gradient>\n        </aapt:attr>\n')


def path(d: str, fill: str | None = None, gradient: str | None = None, alpha: float | None = None,
         stroke: tuple | None = None) -> str:
    attrs = [f'android:pathData="{d}"']
    if fill:
        attrs.append(f'android:fillColor="{fill}"')
    if alpha is not None:
        attrs.append(f'android:fillAlpha="{n(alpha)}"')
    if stroke:
        color, width = stroke
        attrs.append(f'android:strokeColor="{color}"')
        attrs.append(f'android:strokeWidth="{n(width)}"')
    head = "    <path\n        " + "\n        ".join(attrs)
    if gradient:
        return head + ">\n" + gradient + "    </path>\n"
    return head + " />\n"


def vector(size_dp: float, viewport: float, body: str, comment: str) -> str:
    return ('<?xml version="1.0" encoding="utf-8"?>\n'
            f"<!-- {comment} Written by android/tools/make_icon.py from the desktop's Comet "
            "(tools/icon/comet_logo.py): change the script, not this file. -->\n"
            '<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
            '    xmlns:aapt="http://schemas.android.com/aapt"\n'
            f'    android:width="{n(size_dp)}dp"\n    android:height="{n(size_dp)}dp"\n'
            f'    android:viewportWidth="{n(viewport)}"\n    android:viewportHeight="{n(viewport)}">\n'
            + body + "</vector>\n")


def comet_paths(m: Map) -> str:
    """The comet as the full drawing has it (comet_logo.comet_group)."""
    g = cl.FULL
    c, r, tip = g["c"], g["r"], g["tip"]
    tail, sides = cl.shapes(g)
    out = path(circle_d(m, c[0], c[1], r * 2.6),
               gradient=rad_fill(m, c[0], c[1], r * 2.6,
                                 [(0, cl.AMBER, 0.45), (0.4, "#FF7A45", 0.18), (1, cl.EMBER, 0)]))
    for s in sides:
        out += path(poly_d(m, s), gradient=lin_fill(m, tip[0], tip[1], c[0], c[1],
                                                    [(0, cl.PLUM, 0.0), (0.5, cl.EMBER, 0.55), (1, cl.AMBER, 0.95)]))
    out += path(poly_d(m, tail), gradient=lin_fill(m, tip[0], tip[1], c[0], c[1],
                                                   [(0, cl.PLUM, 0.0), (0.35, "#E2466E", 0.55), (0.7, cl.EMBER, 0.92),
                                                    (1, cl.AMBER)]))
    out += path(circle_d(m, c[0], c[1], r),
                gradient=rad_fill(m, c[0] - r * 0.3, c[1] - r * 0.3, r * 1.2,
                                  [(0, "#FFFFFF"), (0.5, "#FFF3D6"), (0.85, "#FFCD6E"), (1, cl.AMBER)]))
    return out


def sky_paths(m: Map, area: str, star_scale: float = 1.0) -> str:
    """The night tile's fill (over `area`, a path in viewport units), stars and gloss."""
    out = path(area, gradient=lin_fill(m, 80, 40, 920, 960, [(0, cl.NIGHT), (0.55, cl.NIGHT_MID), (1, cl.NIGHT_DEEP)]))
    for x, y, rr, o in cl.STARS:
        out += path(circle_d(m, x, y, rr * star_scale), fill="#FFFFFF", alpha=o)
    out += path(ellipse_d(m, 500, 60, 760, 440),
                gradient=lin_fill(m, 0, 40, 0, 560, [(0, "#FFFFFF", 0.12), (1, "#FFFFFF", 0)]))
    return out


def mark_shape(m: Map) -> str:
    """The mark in one ink: the head, and the tail cut where the ring of nothing round the head
    starts (comet_logo.mono_body's mask, worked out here since a vector drawable has no masks)."""
    g = cl.FULL
    (cx, cy), r, (tx, ty), gap = g["c"], g["r"], g["tip"], g["gap"]
    R = r + gap
    d = math.hypot(cx - tx, cy - ty)
    base = math.atan2(cy - ty, cx - tx)  # from the tip towards the centre
    half = math.asin(r / d)  # the tangent lines' angle either side of that

    def cut(sign):
        # Where the tangent line from the tip meets the ring of radius R (the nearer point).
        ang = base + sign * half
        ux, uy = math.cos(ang), math.sin(ang)
        # |tip + t u - c| = R  ->  t^2 + 2 t (u.(tip-c)) + |tip-c|^2 - R^2 = 0
        bx, by = tx - cx, ty - cy
        b = ux * bx + uy * by
        t = -b - math.sqrt(max(0.0, b * b - (bx * bx + by * by - R * R)))
        return tx + ux * t, ty + uy * t

    p1, p2 = cut(+1), cut(-1)
    a1 = math.atan2(p1[1] - cy, p1[0] - cx)
    a2 = math.atan2(p2[1] - cy, p2[0] - cx)
    # The short arc of the ring between the two cuts, on the tip's side.
    pts = [(tx, ty), p1]
    span = (a2 - a1 + math.pi) % (2 * math.pi) - math.pi
    for i in range(1, 24):
        a = a1 + span * i / 24
        pts.append((cx + R * math.cos(a), cy + R * math.sin(a)))
    pts.append(p2)
    tail = poly_d(m, pts)
    _, sides = cl.shapes(g)
    side = " ".join(poly_d(m, s) for s in sides)
    return f"{tail} {side} {circle_d(m, cx, cy, r)}"


def mark_bounds():
    g = cl.FULL
    (cx, cy), r, tip = g["c"], g["r"], g["tip"]
    _, sides = cl.shapes(g)
    xs = [tip[0], cx + r] + [p[0] for s in sides for p in s]
    ys = [tip[1], cy + r] + [p[1] for s in sides for p in s]
    return min(xs), min(ys), max(xs), max(ys)


def fit(box, viewport: float, side: float) -> Map:
    """A map putting `box` (drawing units) centred in a `side`-wide square of `viewport`."""
    x0, y0, x1, y1 = box
    s = side / max(x1 - x0, y1 - y0)
    return Map(s, (viewport - (x1 - x0) * s) / 2 - x0 * s, (viewport - (y1 - y0) * s) / 2 - y0 * s)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    OUT26.mkdir(parents=True, exist_ok=True)
    # The tile (40..960 of the drawing) is what a launcher shows: 18..90 of the 108 dp square.
    tile = Map(72 / 920, 18 - 40 * 72 / 920, 18 - 40 * 72 / 920)
    full_square = "M0,0 H108 V108 H0 Z"
    (OUT26 / "ic_launcher_background.xml").write_text(
        vector(108, 108, sky_paths(tile, full_square), "The launcher icon's night sky."), "utf-8", newline="\n")
    (OUT26 / "ic_launcher_foreground.xml").write_text(
        vector(108, 108, comet_paths(tile), "The launcher icon's comet."), "utf-8", newline="\n")
    # Themed icons: the mark within the 48 dp of the 108 that every mask shows whole.
    mono = fit(mark_bounds(), 108, 46)
    (OUT26 / "ic_launcher_monochrome.xml").write_text(
        vector(108, 108, path(mark_shape(mono), fill="#FFFFFFFF"), "The themed icon's mark."), "utf-8", newline="\n")
    # The status bar: the mark in 20 of 24 dp, white (the system inks it).
    stat = fit(mark_bounds(), 24, 20)
    (OUT / "ic_stat_ddm.xml").write_text(
        vector(24, 24, path(mark_shape(stat), fill="#FFFFFFFF"), "The status bar's icon."), "utf-8", newline="\n")
    # The whole tile for the app's screens, in the drawing's own units.
    one = Map(1, 0, 0)
    tile_d = cl.squircle(500, 500, 460)
    # Everything but the rim is cut to the tile's shape, as the desktop's clip-path does.
    body = (f'    <group>\n    <clip-path android:pathData="{tile_d}" />\n'
            + sky_paths(one, tile_d) + comet_paths(one) + "    </group>\n")
    body += path(tile_d, stroke=("#478FA2FF", 6))
    (OUT / "ddm_comet_tile.xml").write_text(
        vector(96, 1000, body, "The Comet tile, as the desktop draws it."), "utf-8", newline="\n")
    # Android 6 and 7 show a picture, not layers: the desktop's own icon at each density.
    from PIL import Image
    master = Image.open(MASTER).convert("RGBA")
    for d, px in DENSITIES.items():
        folder = RES / f"mipmap-{d}"
        folder.mkdir(parents=True, exist_ok=True)
        icon = master.resize((px, px), Image.LANCZOS)
        icon.save(folder / "ic_launcher.png", optimize=True)
        # Launchers that ask for a round icon (Android 7.1) get the tile cut to a circle.
        from PIL import ImageDraw
        big = px * 4
        mask = Image.new("L", (big, big), 0)
        ImageDraw.Draw(mask).ellipse((0, 0, big - 1, big - 1), fill=255)
        round_icon = Image.new("RGBA", (px, px), (0, 0, 0, 0))
        round_icon.paste(icon, (0, 0), mask.resize((px, px), Image.LANCZOS))
        round_icon.save(folder / "ic_launcher_round.png", optimize=True)
    print("wrote", ", ".join(p.name for p in sorted(OUT.glob("*.xml")) if "launcher" in p.name or "ddm" in p.name))


if __name__ == "__main__":
    main()
