-- The Dannex Player's controls: how they are drawn (ASS shapes, text and icons), and text measured
-- for the layout. DDM's own design.

local D = {}

-- Colours (ASS order: blue, green, red) and how see-through (00 solid, FF gone).
D.WHITE = "FFFFFF"
D.INK = "1A1410" -- #10141A
D.PANEL = "221C17" -- #171C22
D.HOVER = "3A322B" -- #2B323A
D.ACCENT = "FFCD60" -- DDM's #60CDFF
D.MUTED = "B8B0A8" -- #A8B0B8
D.SHADE = "000000"

function D.shape(out, x, y, colour, alpha, path)
    out[#out + 1] = string.format("{\\an7\\pos(%.1f,%.1f)\\bord0\\shad0\\1c&H%s&\\1a&H%s&\\p1}%s{\\p0}",
        x, y, colour, alpha, path)
end

-- A ring: `path`'s outline only, `t` thick.
function D.outline(out, x, y, colour, alpha, t, path)
    out[#out + 1] = string.format(
        "{\\an7\\pos(%.1f,%.1f)\\bord%.1f\\shad0\\1a&HFF&\\3c&H%s&\\3a&H%s&\\p1}%s{\\p0}",
        x, y, t, colour, alpha, path)
end

function D.rect(w, h)
    return string.format("m 0 0 l %.1f 0 l %.1f %.1f l 0 %.1f", w, w, h, h)
end

-- A rectangle with round corners of radius r.
function D.round(w, h, r)
    r = math.min(r, w / 2, h / 2)
    local k = r * 0.5523
    return string.format(
        "m %.1f 0 l %.1f 0 b %.1f 0 %.1f %.1f %.1f %.1f l %.1f %.1f b %.1f %.1f %.1f %.1f %.1f %.1f "
        .. "l %.1f %.1f b %.1f %.1f 0 %.1f 0 %.1f l 0 %.1f b 0 %.1f %.1f 0 %.1f 0",
        r, w - r, w - r + k, w, r - k, w, r, w, h - r, w, h - r + k, w - r + k, h, w - r, h,
        r, h, r - k, h, h - r + k, h - r, r, r - k, r - k, r)
end

function D.pill(w, h)
    if w < h then w = h end
    return D.round(w, h, h / 2)
end

function D.circle(d)
    local r = d / 2
    local k = r * 0.5523
    return string.format(
        "m %.1f 0 b %.1f 0 %.1f %.1f %.1f %.1f b %.1f %.1f %.1f %.1f %.1f %.1f b %.1f %.1f 0 %.1f 0 %.1f b 0 %.1f %.1f 0 %.1f 0",
        r, r + k, d, r - k, d, r, d, r + k, r + k, d, r, d, r - k, d, r + k, r, r - k, r - k, r)
end

-- A part of a ring `d` wide and `t` thick around (cx, cy), from and to 0..1 of the way round,
-- clockwise from its top.
function D.arc(out, cx, cy, d, t, from, to, colour, alpha)
    local r1, r2 = d / 2, d / 2 - t
    local steps = math.max(3, math.ceil((to - from) * 72))
    local pts = {}
    local function point(r, f)
        local a = (f - 0.25) * 2 * math.pi
        pts[#pts + 1] = string.format("%s %.2f %.2f", #pts == 0 and "m" or "l",
            r1 + math.cos(a) * r, r1 + math.sin(a) * r)
    end
    for i = 0, steps do point(r1, from + (to - from) * i / steps) end
    for i = steps, 0, -1 do point(r2, from + (to - from) * i / steps) end
    -- Its place is the ring's, whichever part of it is drawn (the path starts at the square's
    -- corner).
    D.shape(out, cx - r1, cy - r1, colour, alpha, "m 0 0 " .. table.concat(pts, " "))
end

local function poly(out, x, y, c, a, pts)
    local p = { string.format("m %.1f %.1f", pts[1], pts[2]) }
    for i = 3, #pts, 2 do p[#p + 1] = string.format("l %.1f %.1f", pts[i], pts[i + 1]) end
    D.shape(out, x, y, c, a, table.concat(p, " "))
end
D.poly = poly

local function esc(s)
    return (tostring(s or ""):gsub("\\", "\\\\"):gsub("{", "\\{"):gsub("}", "\\}"):gsub("\n", " "))
end

-- Text at (x, y), `an` its alignment (numpad: 4 left, 5 centre, 6 right).
function D.text(out, x, y, an, size, colour, alpha, s, bold)
    out[#out + 1] = string.format("{\\an%d\\pos(%.1f,%.1f)\\fs%.1f\\bord0\\shad0\\1c&H%s&\\1a&H%s&%s\\q2}%s",
        an, x, y, size, colour, alpha, bold and "\\b1" or "", esc(s))
end

-- Characters, not bytes (a German or Arabic word measured right).
function D.chars(s)
    local n = 0
    for _ in tostring(s or ""):gmatch("[^\128-\191]") do n = n + 1 end
    return n
end

-- About how wide `s` is at `size` (the interface's font).
function D.width(s, size)
    return D.chars(s) * size * 0.52
end

-- `s` cut to fit `w` at `size`, with "…" when cut.
function D.fit(s, size, w)
    s = tostring(s or "")
    local most = math.floor(w / (size * 0.52))
    if D.chars(s) <= most then return s end
    local out, n = {}, 0
    for ch in s:gmatch("[%z\1-\127\194-\244][\128-\191]*") do
        if n >= most - 1 then break end
        out[#out + 1] = ch
        n = n + 1
    end
    return table.concat(out) .. "…"
end

-- The icons, each in a square `s` wide at (x, y), colour c, alpha a.
local I = {}
D.icons = I

function I.play(out, x, y, s, c, a)
    poly(out, x, y, c, a, { s * 0.3, s * 0.16, s * 0.84, s * 0.5, s * 0.3, s * 0.84 })
end

function I.pause(out, x, y, s, c, a)
    D.shape(out, x + s * 0.24, y + s * 0.18, c, a, D.round(s * 0.18, s * 0.64, s * 0.05))
    D.shape(out, x + s * 0.58, y + s * 0.18, c, a, D.round(s * 0.18, s * 0.64, s * 0.05))
end

function I.prev(out, x, y, s, c, a)
    D.shape(out, x + s * 0.2, y + s * 0.22, c, a, D.round(s * 0.1, s * 0.56, s * 0.03))
    poly(out, x, y, c, a, { s * 0.82, s * 0.22, s * 0.82, s * 0.78, s * 0.34, s * 0.5 })
end

function I.next(out, x, y, s, c, a)
    D.shape(out, x + s * 0.7, y + s * 0.22, c, a, D.round(s * 0.1, s * 0.56, s * 0.03))
    poly(out, x, y, c, a, { s * 0.18, s * 0.22, s * 0.66, s * 0.5, s * 0.18, s * 0.78 })
end

-- A circle going round, its arrow's head at the top, "10" inside: back (left) or forward.
local function skip(out, x, y, s, c, a, back)
    local d = s * 0.76
    D.outline(out, x + (s - d) / 2, y + (s - d) / 2 + s * 0.04, c, a, s * 0.06, D.circle(d))
    local hx = back and s * 0.34 or s * 0.66
    local dir = back and -1 or 1
    poly(out, x, y, c, a, { hx - dir * s * 0.02, s * 0.0, hx + dir * s * 0.2, s * 0.13, hx - dir * s * 0.02, s * 0.26 })
    D.text(out, x + s / 2, y + s * 0.56, 5, s * 0.36, c, a, "10", true)
end
function I.back(out, x, y, s, c, a) skip(out, x, y, s, c, a, true) end
function I.forward(out, x, y, s, c, a) skip(out, x, y, s, c, a, false) end

function I.volume(out, x, y, s, c, a, muted, level)
    D.shape(out, x + s * 0.1, y + s * 0.37, c, a, D.round(s * 0.16, s * 0.26, s * 0.03))
    poly(out, x, y, c, a, { s * 0.24, s * 0.37, s * 0.5, s * 0.15, s * 0.5, s * 0.85, s * 0.24, s * 0.63 })
    if muted then
        local t = s * 0.07
        poly(out, x, y, c, a, { s * 0.6, s * 0.36, s * 0.6 + t, s * 0.36 - t, s * 0.92, s * 0.64 - t,
            s * 0.92 - t, s * 0.64 })
        poly(out, x, y, c, a, { s * 0.6, s * 0.64 - t, s * 0.6 + t, s * 0.64, s * 0.92, s * 0.36,
            s * 0.92 - t, s * 0.36 - t })
        return
    end
    local bars = level > 66 and 3 or (level > 25 and 2 or (level > 0 and 1 or 0))
    for i = 1, bars do
        local h = s * (0.14 + 0.17 * i)
        D.shape(out, x + s * (0.52 + 0.13 * i), y + (s - h) / 2, c, a, D.round(s * 0.07, h, s * 0.03))
    end
end

function I.subs(out, x, y, s, c, a)
    D.outline(out, x + s * 0.1, y + s * 0.22, c, a, s * 0.06, D.round(s * 0.8, s * 0.56, s * 0.1))
    D.shape(out, x + s * 0.24, y + s * 0.42, c, a, D.round(s * 0.2, s * 0.08, s * 0.03))
    D.shape(out, x + s * 0.5, y + s * 0.42, c, a, D.round(s * 0.26, s * 0.08, s * 0.03))
    D.shape(out, x + s * 0.24, y + s * 0.56, c, a, D.round(s * 0.36, s * 0.08, s * 0.03))
end

function I.audio(out, x, y, s, c, a)
    D.shape(out, x + s * 0.14, y + s * 0.6, c, a, D.circle(s * 0.26))
    D.shape(out, x + s * 0.56, y + s * 0.52, c, a, D.circle(s * 0.26))
    D.shape(out, x + s * 0.33, y + s * 0.18, c, a, D.rect(s * 0.07, s * 0.55))
    D.shape(out, x + s * 0.75, y + s * 0.1, c, a, D.rect(s * 0.07, s * 0.55))
    poly(out, x, y, c, a, { s * 0.33, s * 0.18, s * 0.82, s * 0.1, s * 0.82, s * 0.22, s * 0.33, s * 0.3 })
end

function I.list(out, x, y, s, c, a)
    for i = 0, 2 do
        D.shape(out, x + s * 0.1, y + s * (0.22 + 0.24 * i), c, a, D.round(s * 0.5, s * 0.08, s * 0.03))
    end
    poly(out, x, y, c, a, { s * 0.7, s * 0.5, s * 0.92, s * 0.64, s * 0.7, s * 0.78 })
end

function I.ontop(out, x, y, s, c, a)
    D.outline(out, x + s * 0.12, y + s * 0.3, c, a, s * 0.06, D.round(s * 0.5, s * 0.5, s * 0.06))
    D.shape(out, x + s * 0.38, y + s * 0.12, c, a, D.round(s * 0.5, s * 0.46, s * 0.06))
end

local function corners(out, x, y, s, c, a, inward)
    local t, l = s * 0.09, s * 0.28
    local spots = { { 0.14, 0.14, 1, 1 }, { 0.86, 0.14, -1, 1 }, { 0.14, 0.86, 1, -1 }, { 0.86, 0.86, -1, -1 } }
    for _, p in ipairs(spots) do
        local cx, cy, dx, dy = s * p[1], s * p[2], p[3], p[4]
        if inward then dx, dy = -dx, -dy; cx = cx + p[3] * l; cy = cy + p[4] * l end
        local hx = dx > 0 and cx or cx - l
        local vy = dy > 0 and cy or cy - l
        D.shape(out, x + hx, y + (dy > 0 and cy or cy - t), c, a, D.round(l, t, t / 2))
        D.shape(out, x + (dx > 0 and cx or cx - t), y + vy, c, a, D.round(t, l, t / 2))
    end
end
function I.full(out, x, y, s, c, a) corners(out, x, y, s, c, a, false) end
function I.window(out, x, y, s, c, a) corners(out, x, y, s, c, a, true) end

local function cross(out, x, y, s, c, a, k)
    local t = s * 0.08
    local lo, hi = s * (0.5 - k), s * (0.5 + k)
    poly(out, x, y, c, a, { lo, lo + t, lo + t, lo, hi, hi - t, hi - t, hi })
    poly(out, x, y, c, a, { lo, hi - t, lo + t, hi, hi, lo + t, hi - t, lo })
end
function I.close(out, x, y, s, c, a) cross(out, x, y, s, c, a, 0.28) end
function I.remove(out, x, y, s, c, a) cross(out, x, y, s, c, a, 0.22) end

function I.up(out, x, y, s, c, a)
    poly(out, x, y, c, a, { s * 0.2, s * 0.62, s * 0.5, s * 0.3, s * 0.8, s * 0.62, s * 0.7, s * 0.7,
        s * 0.5, s * 0.48, s * 0.3, s * 0.7 })
end

function I.down(out, x, y, s, c, a)
    poly(out, x, y, c, a, { s * 0.2, s * 0.38, s * 0.5, s * 0.7, s * 0.8, s * 0.38, s * 0.7, s * 0.3,
        s * 0.5, s * 0.52, s * 0.3, s * 0.3 })
end

function I.add(out, x, y, s, c, a)
    local t = s * 0.1
    D.shape(out, x + s * 0.5 - t / 2, y + s * 0.2, c, a, D.round(t, s * 0.6, t / 2))
    D.shape(out, x + s * 0.2, y + s * 0.5 - t / 2, c, a, D.round(s * 0.6, t, t / 2))
end

function I.check(out, x, y, s, c, a)
    poly(out, x, y, c, a, { s * 0.16, s * 0.52, s * 0.26, s * 0.42, s * 0.42, s * 0.58, s * 0.76, s * 0.24,
        s * 0.86, s * 0.34, s * 0.42, s * 0.78 })
end

-- An arrow into a tray: Save.
function I.save(out, x, y, s, c, a)
    D.shape(out, x + s * 0.455, y + s * 0.12, c, a, D.rect(s * 0.09, s * 0.36))
    poly(out, x, y, c, a, { s * 0.27, s * 0.4, s * 0.73, s * 0.4, s * 0.5, s * 0.66 })
    poly(out, x, y, c, a, { s * 0.12, s * 0.58, s * 0.21, s * 0.58, s * 0.21, s * 0.79, s * 0.79, s * 0.79,
        s * 0.79, s * 0.58, s * 0.88, s * 0.58, s * 0.88, s * 0.88, s * 0.12, s * 0.88 })
end

-- A gear: Settings.
function I.gear(out, x, y, s, c, a)
    -- One shape: the teeth and the ring between them, all inside the icon's square.
    local h = s / 2
    local teeth, r1, r2, w = 8, s * 0.30, s * 0.44, s * 0.12
    local pts = {}
    for i = 0, teeth - 1 do
        local t = i * 2 * math.pi / teeth
        local ca, sa = math.cos(t), math.sin(t)
        local px, py = -sa, ca
        for _, p in ipairs({ { r1, 1 }, { r2, 1 }, { r2, -1 }, { r1, -1 } }) do
            pts[#pts + 1] = h + ca * p[1] + px * p[2] * w / 2
            pts[#pts + 1] = h + sa * p[1] + py * p[2] * w / 2
        end
    end
    local p = { string.format("m %.1f %.1f", pts[1], pts[2]) }
    for i = 3, #pts, 2 do p[#p + 1] = string.format("l %.1f %.1f", pts[i], pts[i + 1]) end
    D.shape(out, x, y, c, a, table.concat(p, " "))
    -- The hole in its middle: the picture behind it shows through.
    D.shape(out, x + s * 0.36, y + s * 0.36, D.SHADE, "60", D.circle(s * 0.28))
end

-- A music note (two notes joined): a song's own picture when it has none.
function I.note(out, x, y, s, c, a)
    D.shape(out, x + s * 0.12, y + s * 0.62, c, a, D.circle(s * 0.28))
    D.shape(out, x + s * 0.58, y + s * 0.52, c, a, D.circle(s * 0.28))
    D.shape(out, x + s * 0.34, y + s * 0.16, c, a, D.rect(s * 0.07, s * 0.6))
    D.shape(out, x + s * 0.80, y + s * 0.06, c, a, D.rect(s * 0.07, s * 0.6))
    poly(out, x, y, c, a, { s * 0.34, s * 0.16, s * 0.87, s * 0.06, s * 0.87, s * 0.2, s * 0.34, s * 0.3 })
end

-- Little bars rising: what plays now (the playlist).
function I.playing(out, x, y, s, c, a)
    for i, h in ipairs({ 0.4, 0.7, 0.5 }) do
        D.shape(out, x + s * (0.12 + 0.26 * (i - 1)), y + s * (0.85 - h), c, a, D.round(s * 0.18, s * h, s * 0.04))
    end
end

return D
