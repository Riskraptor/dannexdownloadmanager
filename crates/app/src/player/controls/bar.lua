-- The Dannex Player's control bar: the seek bar (what has come, the chapters, the time where the
-- pointer is), the buttons people look for, the volume, the time, Settings, and a video's title
-- at the top (a song says its own in its view).

local D = require "draw"
local Z = require "save"
local T = require "tune"
local Peek = require "peek"
local B = {}

-- How high the bar's region is (its clicks), in units of the controls' size.
B.HEIGHT = 120

local function clamp(v, lo, hi) return math.max(lo, math.min(hi, v)) end

function B.time(t)
    if not t or t < 0 then t = 0 end
    t = math.floor(t + 0.5)
    local h, m, s = math.floor(t / 3600), math.floor(t / 60) % 60, t % 60
    if h > 0 then return string.format("%d:%02d:%02d", h, m, s) end
    return string.format("%d:%02d", m, s)
end

function B.speed_label(v)
    if math.abs(v - math.floor(v + 0.5)) < 0.001 then return string.format("%d×", math.floor(v + 0.5)) end
    return string.format("%g×", math.floor(v * 100 + 0.5) / 100)
end

-- The bar over the picture's bottom, in `c` (the frame being drawn); S: the controls' state.
-- Returns where the bar's region starts (its top).
function B.render(c, S)
    local out, W, H, u, get, opts = c.out, c.W, c.H, c.u, S.get, S.opts
    local band = 150 * u

    -- The shade the bar sits on: darker towards the bottom.
    local layers = 18
    for i = 0, layers - 1 do
        local h = band * (layers - i) / layers
        D.shape(out, 0, H - h, D.SHADE, "F0", D.rect(W, h))
    end
    local fs = get("fullscreen", false)
    if S.mode == "video" then
        -- The title over a shade at the top: larger in full screen, where no window says it.
        local size, band = fs and 19 * u or 16 * u, fs and 70 * u or 56 * u
        for i = 0, 7 do
            D.shape(out, 0, 0, D.SHADE, "E8", D.rect(W, band * (8 - i) / 8))
        end
        D.text(out, 24 * u, band * 0.43, 4, size, D.WHITE, "00",
            D.fit(get("media-title", ""), size, W - 48 * u - Z.mark(c, S, band)), true)
    end

    -- The seek bar.
    local duration = get("duration", 0) or 0
    local pos = get("time-pos", 0) or 0
    local margin = 20 * u
    local sx, sy, sw = margin, H - 86 * u, W - 2 * margin
    local hot_seek = c.over(sx - 6 * u, sy - 14 * u, sx + sw + 6 * u, sy + 14 * u) or S.dragging == "seek"
    local th = hot_seek and 6 * u or 4 * u
    local ty = sy - th / 2
    D.shape(out, sx, ty, D.WHITE, "C8", D.pill(sw, th))
    if duration > 0 then
        -- What is on the disk (a torrent's pieces as they come): it plays soon after a click there.
        for _, r in ipairs(S.there or {}) do
            D.shape(out, sx + sw * r[1], ty, D.WHITE, "A8", D.pill(math.max(sw * (r[2] - r[1]), u), th))
        end
        -- What the player has read: at once.
        local cache = get("demuxer-cache-state", {})
        for _, r in ipairs(cache["seekable-ranges"] or {}) do
            local a1 = clamp((r.start or 0) / duration, 0, 1)
            local a2 = clamp((r["end"] or 0) / duration, 0, 1)
            if a2 > a1 then D.shape(out, sx + sw * a1, ty, D.WHITE, "78", D.pill(sw * (a2 - a1), th)) end
        end
        local f = clamp(pos / duration, 0, 1)
        D.shape(out, sx, ty, D.ACCENT, "00", D.pill(math.max(sw * f, th), th))
        -- The part played again and again: its two ends (one, while only its start is chosen).
        local from, to = T.part()
        if from then
            local a1 = clamp(from / duration, 0, 1)
            local a2 = clamp((to or pos) / duration, a1, 1)
            D.shape(out, sx + sw * a1, ty - 3 * u, D.WHITE, "40", D.rect(math.max(sw * (a2 - a1), 2 * u), th + 6 * u))
            for _, e in ipairs({ a1, to and a2 or a1 }) do
                D.shape(out, sx + sw * e - 1.5 * u, ty - 6 * u, D.WHITE, "00", D.rect(3 * u, th + 12 * u))
            end
        end
        local chapters = get("chapter-list", {})
        for _, ch in ipairs(chapters) do
            local cf = (ch.time or 0) / duration
            if cf > 0.002 and cf < 0.998 then
                D.shape(out, sx + sw * cf - u, ty, D.INK, "30", D.rect(2 * u, th))
            end
        end
        if hot_seek then
            D.shape(out, sx + sw * f - 8 * u, sy - 8 * u, D.WHITE, "00", D.circle(16 * u))
            local hf = clamp((c.mx - sx) / sw, 0, 1)
            if S.dragging == "seek" then hf = f end
            local label = B.time(hf * duration)
            for _, ch in ipairs(chapters) do
                if (ch.time or 0) <= hf * duration and ch.title and ch.title ~= "" then
                    label = B.time(hf * duration) .. "  ·  " .. ch.title
                end
            end
            local tw = D.width(label, 15 * u) + 24 * u
            local tx = clamp(sx + sw * hf - tw / 2, 6 * u, W - tw - 6 * u)
            Peek.render(c, S, hf * duration, duration, sx + sw * hf, sy - 54 * u)
            D.shape(out, tx, sy - 46 * u, D.INK, "18", D.round(tw, 28 * u, 8 * u))
            D.text(out, tx + tw / 2, sy - 32 * u, 5, 15 * u, D.WHITE, "00", label, true)
            c.no_tip = true
        end
        c.hit("seek", sx - 6 * u, sy - 14 * u, sx + sw + 6 * u, sy + 14 * u, { kind = "seek", x = sx, w = sw })
    end

    -- The buttons.
    local s = 24 * u
    local slot = 44 * u
    local cy = H - 38 * u
    local narrow = W < 640 * u
    local tiny = W < 440 * u
    local paused = get("pause", false) or get("idle-active", false)
    local count = get("playlist-count", 1) or 1
    local pl = get("playlist-pos", 0) or 0
    local volume = get("volume", 100) or 100
    local muted = get("mute", false)
    local menu = S.menu and S.menu.kind

    -- A round button at slot x (its left edge): icon, tip, act; `on` lit; `off` dimmed (nothing to do).
    local function button(id, x, icon, tip, act, extra)
        extra = extra or {}
        local hx, hy = x + slot / 2, cy
        local hot = c.over(x, cy - slot / 2, x + slot, cy + slot / 2)
        if hot and not extra.off then
            D.shape(out, hx - 19 * u, hy - 19 * u, D.WHITE, "D8", D.circle(38 * u))
            c.tip_at(hx, tip)
        end
        local colour = (extra.on or menu == id) and D.ACCENT or D.WHITE
        local alpha = extra.off and "A0" or (hot and "00" or "20")
        D.icons[icon](out, hx - s / 2, hy - s / 2, s, colour, alpha, extra.muted, extra.level)
        c.hit(id, x, cy - slot / 2, x + slot, cy + slot / 2, { act = (not extra.off) and act or nil })
        return x + slot
    end

    local x = margin - 6 * u
    if count > 1 and not tiny then
        x = button("prev", x, "prev", opts.tip_prev, function() mp.command("playlist-prev") end, { off = pl <= 0 })
    end
    -- Play and pause: the big one, filled with the accent.
    do
        local d = 42 * u
        local hx = x + slot / 2 + 2 * u
        local hot = c.over(hx - d / 2 - 2 * u, cy - slot / 2, hx + d / 2 + 2 * u, cy + slot / 2)
        D.shape(out, hx - d / 2, cy - d / 2, D.ACCENT, hot and "00" or "10", D.circle(d))
        if hot then
            D.outline(out, hx - d / 2, cy - d / 2, D.WHITE, "60", 2 * u, D.circle(d))
            c.tip_at(hx, paused and opts.tip_play or opts.tip_pause)
        end
        D.icons[paused and "play" or "pause"](out, hx - s / 2, cy - s / 2, s, D.INK, "00")
        c.hit("play", hx - d / 2 - 2 * u, cy - slot / 2, hx + d / 2 + 2 * u, cy + slot / 2,
            { act = function() mp.command("cycle pause") end })
        x = hx + d / 2 + 4 * u
    end
    if count > 1 and not tiny then
        x = button("next", x, "next", opts.tip_next, function() mp.command("playlist-next") end,
            { off = pl >= count - 1 })
    end
    if not narrow then
        x = button("back", x, "back", opts.tip_back, function() mp.commandv("seek", "-10") end)
        x = button("forward", x, "forward", opts.tip_forward, function() mp.commandv("seek", "10") end)
    end
    x = button("mute", x, "volume", muted and opts.tip_unmute or opts.tip_mute,
        function() mp.command("cycle mute") end, { muted = muted, level = volume })
    -- (A small window has the wheel and the arrows for it, and the room for the other buttons.)
    if not narrow then
        local vw, vh = 88 * u, 4 * u
        local vx, vy = x, cy - vh / 2
        local vf = clamp(volume / 100, 0, 1)
        local hot = c.over(vx - 4 * u, cy - 14 * u, vx + vw + 6 * u, cy + 14 * u) or S.dragging == "volume"
        local hh = hot and 6 * u or vh
        D.shape(out, vx, cy - hh / 2, D.WHITE, "B8", D.pill(vw, hh))
        D.shape(out, vx, cy - hh / 2, muted and D.MUTED or D.WHITE, "00", D.pill(math.max(vw * vf, hh), hh))
        if hot then
            D.shape(out, vx + vw * vf - 7 * u, cy - 7 * u, D.WHITE, "00", D.circle(14 * u))
            c.tip_at(vx + vw / 2, string.format("%s %d%%", opts.tip_volume, math.floor(volume + 0.5)))
        end
        c.hit("volume", vx - 4 * u, cy - 14 * u, vx + vw + 6 * u, cy + 14 * u, { kind = "volume", x = vx, w = vw })
        x = vx + vw + 18 * u
    end
    -- The time: where it is and how long it lasts (or what is left, when clicked).
    if duration > 0 or pos > 0 then
        local shown = S.remaining and ("-" .. B.time(duration - pos)) or B.time(pos)
        local label = duration > 0 and (shown .. "  /  " .. B.time(duration)) or shown
        local tw = D.width(label, 15 * u) + 8 * u
        local hot = c.over(x - 4 * u, cy - 14 * u, x + tw, cy + 14 * u)
        D.text(out, x, cy, 4, 15 * u, D.WHITE, hot and "00" or "10", label, false)
        if hot then c.tip_at(x + tw / 2, opts.tip_remaining) end
        c.hit("time", x - 4 * u, cy - 14 * u, x + tw, cy + 14 * u,
            { act = function() S.remaining = not S.remaining end })
        x = x + tw
    end

    -- From the right, in this order; in a small window the ones that matter least leave the bar
    -- first (`rank`), and Settings has them instead (S.left_out).
    local rx = W - margin + 6 * u - slot
    local sid = get("sid", false)
    -- Lit while something repeats.
    local looping = (get("loop-file", "no") ~= "no" and get("loop-file", false) ~= false)
        or (get("loop-playlist", "no") ~= "no" and get("loop-playlist", false) ~= false)
        or T.part() ~= nil
    local function opens(kind)
        return function(at) S.open_menu(kind, at) end
    end
    local right = {
        { "full", fs and "window" or "full", fs and opts.tip_window or opts.tip_full,
            function() mp.command("cycle fullscreen") end, rank = 1 },
        { "more", "gear", opts.tip_settings, opens("more"), { on = looping }, rank = 2 },
        { "ontop", "ontop", opts.tip_ontop, function() mp.command("cycle ontop") end,
            { on = get("ontop", false) }, rank = 8 },
        { "list", "list", opts.tip_list, function() S.toggle_panel() end, { on = S.panel_open }, rank = 6 },
        S.tracks("audio") > 0 and { "audio", "audio", opts.tip_audio, opens("audio"), rank = 5 } or false,
        { "subs", "subs", opts.tip_subs, opens("subs"), { on = sid ~= false and sid ~= "no" }, rank = 3 },
        S.unsaved and { "save", "save", opts.tip_save, opens("save"), { on = true }, rank = 4 } or false,
    }
    local there = {}
    for _, b in ipairs(right) do
        if b then there[#there + 1] = b end
    end
    S.left_out = {}
    local room = math.max(1, math.floor((rx + slot - x - 4 * u) / slot))
    while #there > room do
        local worst = 1
        for i, b in ipairs(there) do
            if b.rank > there[worst].rank then worst = i end
        end
        S.left_out[there[worst][1]] = true
        table.remove(there, worst)
    end
    for _, b in ipairs(there) do
        local at = rx + slot / 2
        button(b[1], rx, b[2], b[3], function() b[4](at) end, b[5])
        rx = rx - slot
    end
    if not tiny and rx > x then
        local speed = get("speed", 1) or 1
        local label = B.speed_label(speed)
        local lw = math.max(D.width(label, 15 * u) + 22 * u, 46 * u)
        local lx = rx + slot - lw - 4 * u
        local hot = c.over(lx, cy - 15 * u, lx + lw, cy + 15 * u)
        local lit = menu == "speed" or math.abs(speed - 1) > 0.001
        D.shape(out, lx, cy - 14 * u, D.WHITE, hot and "C8" or "E4", D.pill(lw, 28 * u))
        D.text(out, lx + lw / 2, cy, 5, 15 * u, lit and D.ACCENT or D.WHITE, "00", label, true)
        if hot then c.tip_at(lx + lw / 2, opts.tip_speed) end
        c.hit("speed", lx, cy - 15 * u, lx + lw, cy + 15 * u,
            { act = function() S.open_menu("speed", lx + lw / 2) end })
    end

    return H - B.HEIGHT * u, sy - 14 * u
end

-- While paused: a large Play in the picture's middle (clicked, it plays). Returns its rectangle.
function B.center(c, S)
    local d = 88 * c.u
    local x, y = c.W / 2 - d / 2, c.H / 2 - d / 2
    local hot = c.over(x, y, x + d, y + d)
    D.shape(c.out, x, y, D.INK, hot and "30" or "60", D.circle(d))
    D.outline(c.out, x, y, D.WHITE, hot and "40" or "90", 2 * c.u, D.circle(d))
    D.icons.play(c.out, x + d * 0.26, y + d * 0.25, d * 0.5, D.WHITE, hot and "00" or "18")
    c.hit("center", x, y, x + d, y + d, { act = function() mp.set_property_bool("pause", false) end })
    return { x, y, x + d, y + d }
end

return B
