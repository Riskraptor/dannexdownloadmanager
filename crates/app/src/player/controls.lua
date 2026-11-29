-- The Dannex Player's controls (written by Dannex Download Manager into the player's own
-- settings folder; changes are replaced). DDM's own design: one bar at the bottom over a soft
-- shade, a wide seek bar that shows what has come (a torrent's pieces as they arrive) and the
-- chapters, the buttons people look for, each with its name on hover, and the title at the top
-- in full screen. It shows when the pointer moves or the video is paused, and goes when the
-- pointer rests. Its words come from DDM in the interface's language (script-opts `ddm-…`).

local mp = mp
local opts = {
    tip_play = "Play", tip_pause = "Pause", tip_prev = "Previous", tip_next = "Next",
    tip_back = "Back 10 s", tip_forward = "Forward 10 s", tip_mute = "Mute",
    tip_unmute = "Sound on", tip_subs = "Subtitles", tip_audio = "Sound track",
    tip_list = "Playlist", tip_ontop = "On top", tip_full = "Full screen",
    tip_window = "Leave full screen", tip_speed = "Speed", tip_volume = "Volume",
    tip_remaining = "Time left", hide_ms = 1600,
}
require("mp.options").read_options(opts, "ddm")

-- Colours (ASS: blue, green, red) and how see-through (00 solid, FF gone).
local WHITE, INK, ACCENT = "FFFFFF", "1A1410", "FFCD60" -- accent: DDM's #60CDFF
local SHADE = "000000"

local ov = mp.create_osd_overlay("ass-events")
local state = {
    shown = false, until_t = 0, mouse = { x = -1, y = -1, hover = false },
    down = nil, dragging = false, remaining = false, over_bar = false, test = false,
}
local hits = {} -- what can be clicked now: {x1, y1, x2, y2, id, tip, act, kind}

local function now() return mp.get_time() end

local function fmt_time(t)
    if not t or t < 0 then t = 0 end
    t = math.floor(t + 0.5)
    local h, m, s = math.floor(t / 3600), math.floor(t / 60) % 60, t % 60
    if h > 0 then return string.format("%d:%02d:%02d", h, m, s) end
    return string.format("%d:%02d", m, s)
end

local function esc(s)
    return (tostring(s or ""):gsub("\\", "\\\\"):gsub("{", "\\{"):gsub("}", "\\}"):gsub("\n", " "))
end

local function clamp(v, lo, hi) return math.max(lo, math.min(hi, v)) end

-- One filled shape: `path` in ASS drawing commands, at (x, y), colour and alpha.
local function shape(out, x, y, colour, alpha, path)
    out[#out + 1] = string.format("{\\an7\\pos(%.1f,%.1f)\\bord0\\shad0\\1c&H%s&\\1a&H%s&\\p1}%s{\\p0}",
        x, y, colour, alpha, path)
end

local function rect_path(w, h)
    return string.format("m 0 0 l %.1f 0 l %.1f %.1f l 0 %.1f", w, w, h, h)
end

-- A rectangle with round ends (a pill), w wide and h high.
local function pill_path(w, h)
    local r = h / 2
    local k = r * 0.5523
    if w < h then w = h end
    return string.format(
        "m %.1f 0 l %.1f 0 b %.1f 0 %.1f %.1f %.1f %.1f b %.1f %.1f %.1f %.1f %.1f %.1f l %.1f %.1f b %.1f %.1f 0 %.1f 0 %.1f b 0 %.1f %.1f 0 %.1f 0",
        r, w - r, w - r + k, w, r - k, w, r, w, r + k, w - r + k, h, w - r, h, r, h, r - k, h, r + k, r, r - k, r - k, r)
end

local function circle_path(d)
    local r = d / 2
    local k = r * 0.5523
    return string.format(
        "m %.1f 0 b %.1f 0 %.1f %.1f %.1f %.1f b %.1f %.1f %.1f %.1f %.1f %.1f b %.1f %.1f 0 %.1f 0 %.1f b 0 %.1f %.1f 0 %.1f 0",
        r, r + k, d, r - k, d, r, d, r + k, r + k, d, r, d, r - k, d, r + k, r, r - k, r - k, r)
end

local function text(out, x, y, an, size, colour, alpha, s, bold)
    out[#out + 1] = string.format("{\\an%d\\pos(%.1f,%.1f)\\fs%.1f\\bord0\\shad0\\1c&H%s&\\1a&H%s&%s}%s",
        an, x, y, size, colour, alpha, bold and "\\b1" or "", esc(s))
end

-- The icons, each drawn in a square `s` wide at (x, y).
local icons = {}

function icons.play(out, x, y, s, c, a)
    shape(out, x, y, c, a, string.format("m %.1f %.1f l %.1f %.1f l %.1f %.1f",
        s * 0.24, s * 0.12, s * 0.88, s * 0.5, s * 0.24, s * 0.88))
end

function icons.pause(out, x, y, s, c, a)
    shape(out, x + s * 0.2, y + s * 0.14, c, a, rect_path(s * 0.2, s * 0.72))
    shape(out, x + s * 0.6, y + s * 0.14, c, a, rect_path(s * 0.2, s * 0.72))
end

function icons.prev(out, x, y, s, c, a)
    shape(out, x + s * 0.16, y + s * 0.2, c, a, rect_path(s * 0.1, s * 0.6))
    shape(out, x, y, c, a, string.format("m %.1f %.1f l %.1f %.1f l %.1f %.1f",
        s * 0.84, s * 0.2, s * 0.84, s * 0.8, s * 0.3, s * 0.5))
end

function icons.next(out, x, y, s, c, a)
    shape(out, x + s * 0.74, y + s * 0.2, c, a, rect_path(s * 0.1, s * 0.6))
    shape(out, x, y, c, a, string.format("m %.1f %.1f l %.1f %.1f l %.1f %.1f",
        s * 0.16, s * 0.2, s * 0.7, s * 0.5, s * 0.16, s * 0.8))
end

local function double(out, x, y, s, c, a, left)
    for i = 0, 1 do
        local o = s * 0.38 * i
        if left then
            shape(out, x + o, y, c, a, string.format("m %.1f %.1f l %.1f %.1f l %.1f %.1f",
                s * 0.5, s * 0.22, s * 0.5, s * 0.78, s * 0.1, s * 0.5))
        else
            shape(out, x + o, y, c, a, string.format("m %.1f %.1f l %.1f %.1f l %.1f %.1f",
                s * 0.12, s * 0.22, s * 0.52, s * 0.5, s * 0.12, s * 0.78))
        end
    end
end

function icons.back(out, x, y, s, c, a) double(out, x, y, s, c, a, true) end
function icons.forward(out, x, y, s, c, a) double(out, x, y, s, c, a, false) end

function icons.volume(out, x, y, s, c, a, muted, level)
    shape(out, x + s * 0.08, y + s * 0.36, c, a, rect_path(s * 0.18, s * 0.28))
    shape(out, x, y, c, a, string.format("m %.1f %.1f l %.1f %.1f l %.1f %.1f l %.1f %.1f",
        s * 0.24, s * 0.36, s * 0.5, s * 0.14, s * 0.5, s * 0.86, s * 0.24, s * 0.64))
    if muted then
        -- A cross where the waves were.
        shape(out, x, y, c, a, string.format("m %.1f %.1f l %.1f %.1f l %.1f %.1f l %.1f %.1f l %.1f %.1f l %.1f %.1f l %.1f %.1f l %.1f %.1f l %.1f %.1f l %.1f %.1f l %.1f %.1f l %.1f %.1f",
            s * 0.6, s * 0.34, s * 0.66, s * 0.28, s * 0.76, s * 0.38, s * 0.86, s * 0.28, s * 0.92, s * 0.34,
            s * 0.82, s * 0.44, s * 0.92, s * 0.54, s * 0.86, s * 0.6, s * 0.76, s * 0.5, s * 0.66, s * 0.6,
            s * 0.6, s * 0.54, s * 0.7, s * 0.44))
        return
    end
    -- One to three bars for the level.
    local bars = level > 66 and 3 or (level > 25 and 2 or (level > 0 and 1 or 0))
    for i = 1, bars do
        local h = s * (0.16 + 0.18 * i)
        shape(out, x + s * (0.52 + 0.13 * i), y + (s - h) / 2, c, a, rect_path(s * 0.07, h))
    end
end

local function outline(out, x, y, w, h, t, c, a)
    shape(out, x, y, c, a, rect_path(w, t))
    shape(out, x, y + h - t, c, a, rect_path(w, t))
    shape(out, x, y, c, a, rect_path(t, h))
    shape(out, x + w - t, y, c, a, rect_path(t, h))
end

function icons.subs(out, x, y, s, c, a)
    outline(out, x + s * 0.06, y + s * 0.2, s * 0.88, s * 0.6, s * 0.08, c, a)
    shape(out, x + s * 0.22, y + s * 0.42, c, a, rect_path(s * 0.24, s * 0.08))
    shape(out, x + s * 0.52, y + s * 0.42, c, a, rect_path(s * 0.26, s * 0.08))
    shape(out, x + s * 0.22, y + s * 0.56, c, a, rect_path(s * 0.4, s * 0.08))
end

function icons.audio(out, x, y, s, c, a)
    shape(out, x + s * 0.16, y + s * 0.6, c, a, circle_path(s * 0.28))
    shape(out, x + s * 0.56, y + s * 0.52, c, a, circle_path(s * 0.28))
    shape(out, x + s * 0.36, y + s * 0.16, c, a, rect_path(s * 0.08, s * 0.58))
    shape(out, x + s * 0.76, y + s * 0.08, c, a, rect_path(s * 0.08, s * 0.58))
    shape(out, x, y, c, a, string.format("m %.1f %.1f l %.1f %.1f l %.1f %.1f l %.1f %.1f",
        s * 0.36, s * 0.16, s * 0.84, s * 0.08, s * 0.84, s * 0.2, s * 0.36, s * 0.28))
end

function icons.list(out, x, y, s, c, a)
    for i = 0, 2 do
        shape(out, x + s * 0.08, y + s * (0.2 + 0.25 * i), c, a, rect_path(s * 0.56, s * 0.09))
    end
    shape(out, x, y, c, a, string.format("m %.1f %.1f l %.1f %.1f l %.1f %.1f",
        s * 0.72, s * 0.5, s * 0.94, s * 0.65, s * 0.72, s * 0.8))
end

function icons.ontop(out, x, y, s, c, a)
    shape(out, x + s * 0.3, y + s * 0.1, c, a, rect_path(s * 0.4, s * 0.38))
    shape(out, x + s * 0.18, y + s * 0.46, c, a, rect_path(s * 0.64, s * 0.1))
    shape(out, x + s * 0.46, y + s * 0.56, c, a, rect_path(s * 0.08, s * 0.34))
end

local function corners(out, x, y, s, c, a, inward)
    local t, l = s * 0.09, s * 0.3
    local spots = {
        { 0.1, 0.1, 1, 1 }, { 0.9, 0.1, -1, 1 }, { 0.1, 0.9, 1, -1 }, { 0.9, 0.9, -1, -1 },
    }
    for _, p in ipairs(spots) do
        local cx, cy, dx, dy = s * p[1], s * p[2], p[3], p[4]
        if inward then dx, dy = -dx, -dy; cx = cx + p[3] * l; cy = cy + p[4] * l end
        local hx = dx > 0 and cx or cx - l
        local vy = dy > 0 and cy or cy - l
        shape(out, x + hx, y + (dy > 0 and cy or cy - t), c, a, rect_path(l, t))
        shape(out, x + (dx > 0 and cx or cx - t), y + vy, c, a, rect_path(t, l))
    end
end

function icons.full(out, x, y, s, c, a) corners(out, x, y, s, c, a, false) end
function icons.window(out, x, y, s, c, a) corners(out, x, y, s, c, a, true) end

-- What plays now.
local function get(p, def)
    local v = mp.get_property_native(p)
    if v == nil then return def end
    return v
end

local function tracks(kind)
    local n = 0
    for _, t in ipairs(get("track-list", {})) do
        if t.type == kind then n = n + 1 end
    end
    return n
end

local function select_or_cycle(menu, prop)
    -- mpv 0.39 and later: a searchable list; older ones: the next track.
    if not mp.command("script-binding select/" .. menu) then mp.command("cycle " .. prop) end
end

-- Subtitles stay above the controls while they show, and go back where they were after.
local sub_pos_own = get("sub-pos", 100)
local sub_pos_set
local function place_subs(want)
    want = want or sub_pos_own
    if want ~= sub_pos_set then
        sub_pos_set = want
        mp.set_property_number("sub-pos", want)
    end
end

local function render()
    local dims = get("osd-dimensions", {})
    local W, H = dims.w or 0, dims.h or 0
    hits = {}
    if W < 64 or H < 64 or not state.shown then
        ov.data = ""
        ov:update()
        place_subs(nil)
        return
    end
    ov.res_x, ov.res_y = W, H
    local hidpi = math.max(get("display-hidpi-scale", 1) or 1, 1)
    local u = hidpi * clamp((H / hidpi) / 720, 0.85, 1.3)
    local out = {}
    local mx, my = state.mouse.x, state.mouse.y
    local function over(x1, y1, x2, y2) return mx >= x1 and mx <= x2 and my >= y1 and my <= y2 end

    -- The shade the bar sits on: darker towards the bottom.
    local band = 130 * u
    place_subs(math.min(sub_pos_own, math.floor(100 * (H - band * 0.9) / H)))
    local layers = 16
    for i = 0, layers - 1 do
        local h = band * (layers - i) / layers
        shape(out, 0, H - h, SHADE, "F2", rect_path(W, h))
    end
    local fs = get("fullscreen", false)
    if fs then
        local title = get("media-title", "")
        shape(out, 0, 0, SHADE, "B0", rect_path(W, 52 * u))
        text(out, 20 * u, 26 * u, 4, 18 * u, WHITE, "10", title, false)
    end

    -- The seek bar.
    local duration = get("duration", 0) or 0
    local pos = get("time-pos", 0) or 0
    local margin = 18 * u
    local sx, sy, sw = margin, H - 78 * u, W - 2 * margin
    local hovering = over(sx - 4 * u, sy - 12 * u, sx + sw + 4 * u, sy + 14 * u) or state.dragging
    local th = hovering and 7 * u or 4 * u
    local ty = sy - th / 2
    shape(out, sx, ty, WHITE, "C0", pill_path(sw, th))
    if duration > 0 then
        -- What has come: the player's cache (a torrent's pieces, a stream's parts).
        local cache = get("demuxer-cache-state", {})
        for _, r in ipairs(cache["seekable-ranges"] or {}) do
            local a1 = clamp((r.start or 0) / duration, 0, 1)
            local a2 = clamp((r["end"] or 0) / duration, 0, 1)
            if a2 > a1 then shape(out, sx + sw * a1, ty, WHITE, "90", pill_path(sw * (a2 - a1), th)) end
        end
        local f = clamp(pos / duration, 0, 1)
        shape(out, sx, ty, ACCENT, "00", pill_path(math.max(sw * f, th), th))
        for _, ch in ipairs(get("chapter-list", {})) do
            local cf = (ch.time or 0) / duration
            if cf > 0.002 and cf < 0.998 then
                shape(out, sx + sw * cf - u, ty, INK, "40", rect_path(2 * u, th))
            end
        end
        if hovering then
            shape(out, sx + sw * f - 7 * u, sy - 7 * u, WHITE, "00", circle_path(14 * u))
            local hf = clamp((mx - sx) / sw, 0, 1)
            local label = fmt_time(hf * duration)
            for _, ch in ipairs(get("chapter-list", {})) do
                if (ch.time or 0) <= hf * duration and ch.title and ch.title ~= "" then
                    label = fmt_time(hf * duration) .. "  " .. ch.title
                end
            end
            local tw = (#label * 8 + 18) * u
            local tx = clamp(mx - tw / 2, 4 * u, W - tw - 4 * u)
            shape(out, tx, sy - 44 * u, INK, "20", pill_path(tw, 26 * u))
            text(out, tx + tw / 2, sy - 31 * u, 5, 15 * u, WHITE, "00", label, false)
        end
        hits[#hits + 1] = { sx - 4 * u, sy - 12 * u, sx + sw + 4 * u, sy + 14 * u, id = "seek", kind = "seek",
            x = sx, w = sw }
    end

    -- The buttons.
    local s = 26 * u
    local gap = 14 * u
    local cy = H - 34 * u
    local by = cy - s / 2
    local narrow = W < 620 * u
    local tiny = W < 420 * u
    local paused = get("pause", false)
    local count = get("playlist-count", 1) or 1
    local pl = get("playlist-pos", 0) or 0
    local volume = get("volume", 100) or 100
    local muted = get("mute", false)
    local tip_at
    local function button(id, x, icon, tip, act, extra)
        local hot = over(x - gap / 2, by - 8 * u, x + s + gap / 2, by + s + 8 * u)
        if hot then
            shape(out, x - 7 * u, by - 7 * u, WHITE, "D8", circle_path(s + 14 * u))
            tip_at = { x = x + s / 2, tip = tip }
        end
        icons[icon](out, x, by, s, (extra and extra.on) and ACCENT or WHITE, hot and "00" or "18",
            extra and extra.muted, extra and extra.level)
        hits[#hits + 1] = { x - gap / 2, by - 8 * u, x + s + gap / 2, by + s + 8 * u, id = id, act = act }
        return x + s + gap
    end
    local x = margin
    if count > 1 and not tiny then
        x = button("prev", x, "prev", opts.tip_prev, function() mp.command("playlist-prev") end)
    end
    x = button("play", x, paused and "play" or "pause", paused and opts.tip_play or opts.tip_pause,
        function() mp.command("cycle pause") end)
    if count > 1 and not tiny then
        x = button("next", x, "next", opts.tip_next, function() mp.command("playlist-next") end)
    end
    if not narrow then
        x = button("back", x, "back", opts.tip_back, function() mp.command("seek -10") end)
        x = button("forward", x, "forward", opts.tip_forward, function() mp.command("seek 10") end)
    end
    x = button("mute", x, "volume", muted and opts.tip_unmute or opts.tip_mute,
        function() mp.command("cycle mute") end, { muted = muted, level = volume })
    if not tiny then
        -- The volume's slider.
        local vw, vh = 76 * u, 4 * u
        local vx, vy = x - gap / 2, cy - vh / 2
        local vf = clamp(volume / 100, 0, 1)
        local hot = over(vx - 4 * u, cy - 12 * u, vx + vw + 4 * u, cy + 12 * u)
        shape(out, vx, vy, WHITE, "B0", pill_path(vw, vh))
        shape(out, vx, vy, muted and WHITE or ACCENT, muted and "90" or "00", pill_path(math.max(vw * vf, vh), vh))
        if hot then
            shape(out, vx + vw * vf - 6 * u, cy - 6 * u, WHITE, "00", circle_path(12 * u))
            tip_at = { x = vx + vw / 2, tip = string.format("%s %d%%", opts.tip_volume, math.floor(volume + 0.5)) }
        end
        hits[#hits + 1] = { vx - 4 * u, cy - 12 * u, vx + vw + 4 * u, cy + 12 * u, id = "volume", kind = "volume",
            x = vx, w = vw }
        x = vx + vw + gap * 1.5
    end
    -- The time: where it is and how long it lasts (or what is left, when clicked).
    if duration > 0 or pos > 0 then
        local shown = state.remaining and ("-" .. fmt_time(duration - pos)) or fmt_time(pos)
        local label = duration > 0 and (shown .. " / " .. fmt_time(duration)) or shown
        text(out, x, cy, 4, 16 * u, WHITE, "08", label, false)
        local tw = #label * 8.6 * u
        if over(x, cy - 12 * u, x + tw, cy + 12 * u) then tip_at = { x = x + tw / 2, tip = opts.tip_remaining } end
        hits[#hits + 1] = { x, cy - 12 * u, x + tw, cy + 12 * u, id = "time",
            act = function() state.remaining = not state.remaining end }
    end

    -- From the right.
    local rx = W - margin - s
    local function rbutton(id, icon, tip, act, on)
        local nx = rx
        button(id, nx, icon, tip, act, { on = on })
        rx = rx - s - gap
    end
    rbutton("full", fs and "window" or "full", fs and opts.tip_window or opts.tip_full,
        function() mp.command("cycle fullscreen") end)
    if not narrow then
        rbutton("ontop", "ontop", opts.tip_ontop, function() mp.command("cycle ontop") end, get("ontop", false))
    end
    if count > 1 then
        rbutton("list", "list", opts.tip_list, function() select_or_cycle("select-playlist", "playlist-pos") end)
    end
    if tracks("audio") > 1 then
        rbutton("audio", "audio", opts.tip_audio, function() select_or_cycle("select-aid", "aid") end)
    end
    if tracks("sub") > 0 then
        local sid = get("sid", false)
        rbutton("subs", "subs", opts.tip_subs, function() select_or_cycle("select-sid", "sid") end,
            sid ~= false and sid ~= "no")
    end
    if not narrow then
        -- The speed: a word, clicked to the next.
        local speed = get("speed", 1) or 1
        local label = (speed == math.floor(speed)) and string.format("%d×", speed) or string.format("%g×", speed)
        local lw = 40 * u
        local lx = rx + s - lw
        local hot = over(lx, cy - 13 * u, lx + lw, cy + 13 * u)
        if hot then
            shape(out, lx - 4 * u, cy - 15 * u, WHITE, "D8", pill_path(lw + 8 * u, 30 * u))
            tip_at = { x = lx + lw / 2, tip = opts.tip_speed }
        end
        text(out, lx + lw / 2, cy, 5, 16 * u, speed == 1 and WHITE or ACCENT, hot and "00" or "18", label, true)
        hits[#hits + 1] = { lx, cy - 13 * u, lx + lw, cy + 13 * u, id = "speed", act = function()
            local steps = { 1, 1.25, 1.5, 2, 0.5, 0.75 }
            local nxt = 1
            for i, v in ipairs(steps) do
                if math.abs(v - speed) < 0.01 then nxt = steps[i % #steps + 1] end
            end
            mp.set_property_number("speed", nxt)
        end }
    end

    if tip_at and tip_at.tip and tip_at.tip ~= "" and not state.dragging then
        local tw = (#tip_at.tip * 7.4 + 20) * u
        local tx = clamp(tip_at.x - tw / 2, 4 * u, W - tw - 4 * u)
        -- Above the seek bar, where it covers nothing the pointer is on.
        local ty2 = sy - 44 * u
        shape(out, tx, ty2, INK, "20", pill_path(tw, 26 * u))
        text(out, tx + tw / 2, ty2 + 13 * u, 5, 14 * u, WHITE, "00", tip_at.tip, false)
    end

    state.bar_top = H - band
    ov.data = table.concat(out, "\n")
    ov:update()
end

-- Showing and hiding.
local redraw_timer
local function schedule()
    if redraw_timer then return end
    redraw_timer = mp.add_timeout(0.03, function()
        redraw_timer = nil
        render()
    end)
end

local function keep_shown()
    local paused = get("pause", false) or get("idle-active", false)
    return paused or state.over_bar or state.dragging or state.test
end

local hide_timer
local function show_for_a_while()
    state.shown = true
    state.until_t = now() + opts.hide_ms / 1000
    if hide_timer then hide_timer:kill() end
    hide_timer = mp.add_timeout(opts.hide_ms / 1000 + 0.05, function()
        if now() >= state.until_t and not keep_shown() then
            state.shown = false
            render()
        end
    end)
    schedule()
end

local function hit_at(x, y)
    for i = #hits, 1, -1 do
        local h = hits[i]
        if x >= h[1] and x <= h[3] and y >= h[2] and y <= h[4] then return h end
    end
    return nil
end

local function seek_to(h, x, exact)
    local f = clamp((x - h.x) / h.w, 0, 1)
    mp.commandv("seek", tostring(f * 100), "absolute-percent", exact and "exact" or "keyframes")
end

local function volume_to(h, x)
    mp.set_property_number("volume", math.floor(clamp((x - h.x) / h.w, 0, 1) * 100 + 0.5))
end

local function on_down()
    local h = hit_at(state.mouse.x, state.mouse.y)
    state.down = h
    if h and h.kind == "seek" then
        state.dragging = true
        seek_to(h, state.mouse.x, false)
    elseif h and h.kind == "volume" then
        state.dragging = true
        volume_to(h, state.mouse.x)
    end
    schedule()
end

local function on_up()
    local h = state.down
    state.down = nil
    if state.dragging and h then
        if h.kind == "seek" then seek_to(h, state.mouse.x, true) end
        state.dragging = false
    elseif h and h.act and hit_at(state.mouse.x, state.mouse.y) == h then
        h.act()
    end
    show_for_a_while()
end

mp.set_key_bindings({
    { "mbtn_left", on_up, on_down },
    { "mbtn_left_dbl", function() end },
}, "ddm-controls", "force")

local function bar_hover(over)
    if over == state.over_bar then return end
    state.over_bar = over
    if over then
        mp.enable_key_bindings("ddm-controls")
    else
        mp.disable_key_bindings("ddm-controls")
    end
end

local function moved(x, y, inside)
    state.mouse = { x = x, y = y, hover = inside }
    local dims = get("osd-dimensions", {})
    local H = dims.h or 0
    bar_hover(inside and state.bar_top ~= nil and y >= state.bar_top and state.shown)
    if state.dragging and state.down then
        if state.down.kind == "seek" then seek_to(state.down, x, false) end
        if state.down.kind == "volume" then volume_to(state.down, x) end
    end
    if inside then
        show_for_a_while()
        -- Shown now: the bar's own region takes clicks at once.
        if state.bar_top == nil and H > 0 then render() end
        bar_hover(state.bar_top ~= nil and y >= state.bar_top)
    else
        bar_hover(false)
        state.until_t = 0
        if not keep_shown() then state.shown = false end
        schedule()
    end
end

mp.observe_property("mouse-pos", "native", function(_, m)
    if not m or state.test then return end
    moved(m.x or -1, m.y or -1, m.hover ~= false)
end)

for _, p in ipairs({ "pause", "time-pos", "duration", "volume", "mute", "fullscreen", "ontop", "speed",
    "playlist-count", "playlist-pos", "osd-dimensions", "demuxer-cache-state", "track-list", "sid",
    "media-title", "idle-active" }) do
    mp.observe_property(p, "native", function(name)
        if name == "pause" and keep_shown() then state.shown = true end
        if name == "pause" and not keep_shown() then show_for_a_while() end
        if state.shown then schedule() end
    end)
end

-- For DDM's own checks: the controls shown with the pointer at (x, y), pictures taken of them.
mp.register_script_message("ddm-controls-test", function(x, y)
    state.test = true
    state.shown = true
    render()
    moved(tonumber(x) or -1, tonumber(y) or -1, true)
    render()
end)

state.shown = get("pause", false)
schedule()
