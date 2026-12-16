-- The Dannex Player's controls (written by Dannex Download Manager into the player's own settings
-- folder; changes are replaced). DDM's own design: a bar at the bottom (bar.lua), its menus
-- (menu.lua), the playlist at the right (panel.lua), a song's own view (now.lua: never a black
-- window), what a key or a button did said in the picture for a moment, and a large Play while
-- paused. The bar shows when the pointer moves, the
-- video is paused or it seeks, and goes when the pointer rests. Its words come from DDM in the
-- interface's language (script-opts `ddm-…`).
--
-- Clicks: mpv itself gives this script the clicks inside the controls (each part a section of
-- its own with its rectangle as its mouse area, set as it is drawn), where the pointer is at the
-- click; a press and its release on the same control (by its name: the bar is drawn again and
-- again while a video plays) is a click. Outside them the window is the player's (double click:
-- full screen), and never dragged from the controls.

local mp = mp
local opts = {
    tip_play = "Play", tip_pause = "Pause", tip_prev = "Previous", tip_next = "Next",
    tip_back = "Back 10 s", tip_forward = "Forward 10 s", tip_mute = "Mute",
    tip_unmute = "Sound on", tip_subs = "Subtitles", tip_audio = "Sound track",
    tip_list = "Playlist", tip_ontop = "On top", tip_full = "Full screen",
    tip_window = "Leave full screen", tip_speed = "Speed", tip_volume = "Volume",
    tip_remaining = "Time left", word_track = "Track", word_off = "Off", word_normal = "Normal",
    word_find_subs = "Find subtitles...", word_add_files = "Add files...", word_move_up = "Move up",
    word_move_down = "Move down", word_remove = "Remove", tip_settings = "Settings",
    word_loop_file = "Repeat this file", word_loop_list = "Repeat the list",
    word_shuffle = "Shuffle the list", word_aspect = "Picture shape", word_auto = "Auto",
    word_screenshot = "Save a picture", word_saved = "Picture saved in Pictures", word_on = "On",
    word_unknown_artist = "Unknown artist", hide_ms = 1600,
}
require("mp.options").read_options(opts, "ddm")

local here = mp.get_script_directory()
if here then package.path = here .. "/?.lua;" .. package.path end
local D = require "draw"
local B = require "bar"
local M = require "menu"
local P = require "panel"
local N = require "now"

local function now() return mp.get_time() end
local function clamp(v, lo, hi) return math.max(lo, math.min(hi, v)) end

local S = {
    opts = opts, shown = false, until_t = 0, mouse = { x = -1, y = -1, hover = false },
    down = nil, dragging = nil, remaining = false, over = false, test = false, menu = nil,
    panel_open = false, panel_scroll = 0, toast = nil, loaded_at = 0, last_pos = nil,
    mode = "video",
}

function S.get(p, def)
    local v = mp.get_property_native(p)
    if v == nil then return def end
    return v
end

function S.tracks(kind)
    local n = 0
    for _, t in ipairs(S.get("track-list", {})) do
        if t.type == kind then n = n + 1 end
    end
    return n
end

local ov = mp.create_osd_overlay("ass-events")
local hits = {} -- what can be clicked now: {x1, y1, x2, y2, id = …, act = …, kind = …}
local rects = {} -- each part's rectangle now (bar, panel, center, menu)

-- Subtitles stay above the controls while they show, and go back where they were after.
local sub_pos_own = S.get("sub-pos", 100)
local sub_pos_set
local function place_subs(want)
    want = want or sub_pos_own
    if want ~= sub_pos_set then
        sub_pos_set = want
        mp.set_property_number("sub-pos", want)
    end
end

-- The parts' sections: each takes the clicks inside its rectangle (none while it is hidden).
local SECTIONS = { "ddm-bar", "ddm-center", "ddm-panel", "ddm-menu" }
local area_now = {}
local function set_area(name, r)
    local key = r and string.format("%d,%d,%d,%d", math.floor(r[1]), math.floor(r[2]),
        math.ceil(r[3]), math.ceil(r[4])) or "-"
    if area_now[name] == key then return end
    area_now[name] = key
    if r then
        mp.set_mouse_area(math.floor(r[1]), math.floor(r[2]), math.ceil(r[3]), math.ceil(r[4]), name)
    else
        mp.set_mouse_area(0, 0, 0, 0, name)
    end
end

-- Where each control is now, for DDM's own checks (`user-data/ddm/…`), said again only when
-- it changed.
local published = {}
local function say(key, value, sig)
    if published[key] ~= sig then
        published[key] = sig
        mp.set_property_native("user-data/ddm/" .. key, value)
    end
end
local function publish()
    local list, sig = {}, {}
    for _, h in ipairs(hits) do
        local r = { id = h.id, x1 = math.floor(h[1]), y1 = math.floor(h[2]),
            x2 = math.floor(h[3]), y2 = math.floor(h[4]) }
        list[#list + 1] = r
        sig[#sig + 1] = string.format("%s:%d,%d,%d,%d", r.id, r.x1, r.y1, r.x2, r.y2)
    end
    say("controls", list, table.concat(sig, ";"))
    local t = S.toast and S.toast.text or ""
    say("toast", t, t)
    local m = S.menu and S.menu.kind or ""
    say("menu", m, m)
    say("panel", S.panel_open, tostring(S.panel_open))
    say("mode", S.mode, S.mode)
end

local function draw_tip(c, above)
    local t = c.tip
    if not t or c.no_tip or S.dragging then return end
    local u = c.u
    local tw = D.width(t.tip, 14 * u) + 24 * u
    local tx = clamp(t.x - tw / 2, 4 * u, c.W - tw - 4 * u)
    local ty = t.y and (t.y - 28 * u) or (above - 38 * u)
    ty = math.max(4 * u, ty)
    D.shape(c.out, tx, ty, D.INK, "18", D.round(tw, 28 * u, 8 * u))
    D.text(c.out, tx + tw / 2, ty + 14 * u, 5, 14 * u, D.WHITE, "00", t.tip, false)
end

-- What a key or a button did, for a moment at the picture's top: its words, and smaller below.
local function draw_toast(c)
    local t = S.toast
    if not t then return end
    local u = c.u
    local big, small = 22 * u, 14 * u
    local w = math.max(D.width(t.text, big), t.sub and D.width(t.sub, small) or 0) + 48 * u
    local h = t.sub and 70 * u or 50 * u
    local x = (c.W - w) / 2
    local y = (S.get("fullscreen", false) and S.shown) and 84 * u or 36 * u
    D.shape(c.out, x, y, D.INK, "30", D.round(w, h, 14 * u))
    D.text(c.out, c.W / 2, y + (t.sub and 26 * u or h / 2), 5, big, D.WHITE, "00", t.text, true)
    if t.sub then D.text(c.out, c.W / 2, y + 50 * u, 5, small, D.MUTED, "00", t.sub, false) end
    if t.level then
        local lw = w - 40 * u
        D.shape(c.out, x + 20 * u, y + h - 12 * u, D.WHITE, "C0", D.pill(lw, 4 * u))
        D.shape(c.out, x + 20 * u, y + h - 12 * u, D.ACCENT, "00", D.pill(math.max(lw * t.level, 4 * u), 4 * u))
    end
end

local function render()
    local dims = S.get("osd-dimensions", {})
    local W, H = dims.w or 0, dims.h or 0
    hits = {}
    rects = {}
    if W < 64 or H < 64 then
        ov.data = ""
        ov:update()
        place_subs(nil)
    else
        ov.res_x, ov.res_y = W, H
        local hidpi = math.max(S.get("display-hidpi-scale", 1) or 1, 1)
        local u = hidpi * clamp((H / hidpi) / 720, 0.85, 1.3)
        local c = { out = {}, W = W, H = H, u = u, mx = S.mouse.x, my = S.mouse.y }
        function c.over(x1, y1, x2, y2) return c.mx >= x1 and c.mx <= x2 and c.my >= y1 and c.my <= y2 end
        function c.hit(id, x1, y1, x2, y2, f)
            local h = f or {}
            h[1], h[2], h[3], h[4], h.id = x1, y1, x2, y2, id
            hits[#hits + 1] = h
        end
        function c.tip_at(x, tip, y)
            if tip and tip ~= "" then c.tip = { x = x, tip = tip, y = y } end
        end
        local bottom, above = H, H - 100 * u
        local paused = S.get("pause", false) and not S.get("idle-active", false)
        -- A song's own view first, under everything else.
        S.moving = N.render(c, S, S.shown and (H - B.HEIGHT * u) or H, S.mode)
        if S.shown then
            local top
            top, above = B.render(c, S)
            rects.bar = { 0, top, W, H }
            bottom = top
            if paused and not S.menu and not S.panel_open then rects.center = B.center(c, S) end
            place_subs(math.min(sub_pos_own, math.floor(100 * (top - 10 * u) / H)))
        else
            -- Hidden, the bar's place still takes a click (the pointer resting where Pause is,
            -- the bar gone meanwhile): it shows, and the control clicked does what it does.
            rects.bar = { 0, H - B.HEIGHT * u, W, H }
            place_subs(nil)
        end
        if S.panel_open then rects.panel = P.render(c, S, bottom) end
        if S.menu then
            if S.shown then
                M.render(c, S, above)
                rects.menu = { 0, 0, W, H }
            else
                S.menu = nil
            end
        end
        draw_tip(c, above)
        draw_toast(c)
        ov.data = table.concat(c.out, "\n")
        ov:update()
    end
    set_area("ddm-bar", rects.bar)
    set_area("ddm-center", rects.center)
    set_area("ddm-panel", rects.panel)
    set_area("ddm-menu", rects.menu)
    publish()
end

-- Drawn again soon (at most every 30 ms).
local redraw_timer
local schedule
-- While a song plays, its bars move: drawn again 12 times a second, the controls hidden or not.
local moving_timer
local function keep_moving()
    if S.moving and not moving_timer then
        moving_timer = mp.add_periodic_timer(1 / 12, function() schedule() end)
    elseif not S.moving and moving_timer then
        moving_timer:kill()
        moving_timer = nil
    end
end
schedule = function()
    if redraw_timer then return end
    redraw_timer = mp.add_timeout(0.03, function()
        redraw_timer = nil
        render()
        keep_moving()
    end)
end

local function keep_shown()
    local paused = S.get("pause", false) or S.get("idle-active", false)
    return paused or S.over or S.dragging ~= nil or S.menu ~= nil or S.test
end

local hide_timer
local function show_for_a_while()
    S.shown = true
    S.until_t = now() + opts.hide_ms / 1000
    if hide_timer then hide_timer:kill() end
    hide_timer = mp.add_timeout(opts.hide_ms / 1000 + 0.05, function()
        if now() >= S.until_t and not keep_shown() then
            S.shown = false
            render()
        end
    end)
    schedule()
end

local toast_timer
local function toast(t)
    S.toast = t
    if toast_timer then toast_timer:kill() end
    toast_timer = mp.add_timeout(1.3, function()
        S.toast = nil
        render()
    end)
    schedule()
end
-- The menus say what they did the same way.
S.say = toast

-- Esc closes the menu, else the playlist (its own section while either is open).
local function esc_follows()
    if S.menu or S.panel_open then
        mp.enable_key_bindings("ddm-esc")
    else
        mp.disable_key_bindings("ddm-esc")
    end
end

function S.close_menu()
    S.menu = nil
    esc_follows()
    schedule()
end

function S.open_menu(kind, x)
    if S.menu and S.menu.kind == kind then
        S.close_menu()
        return
    end
    S.menu = { kind = kind, x = x }
    mp.enable_key_bindings("ddm-menu")
    esc_follows()
    show_for_a_while()
end

function S.toggle_panel(open)
    if open == nil then open = not S.panel_open end
    S.panel_open = open
    if open then P.reveal(S) end
    esc_follows()
    show_for_a_while()
end

local function hit_at(x, y)
    for i = #hits, 1, -1 do
        local h = hits[i]
        if x >= h[1] and x <= h[3] and y >= h[2] and y <= h[4] then return h end
    end
    return nil
end

local bar_seek = 0
local function seek_to(h, x, exact)
    bar_seek = now()
    local f = clamp((x - h.x) / h.w, 0, 1)
    mp.commandv("seek", tostring(f * 100), "absolute-percent", exact and "exact" or "keyframes")
end

local function volume_to(h, x)
    mp.set_property_number("volume", math.floor(clamp((x - h.x) / h.w, 0, 1) * 100 + 0.5))
end

-- The pointer where it is at the click (the property, not the last change heard: a click right
-- after a movement comes before the movement's news).
local function pointer()
    if S.test then return end
    local m = S.get("mouse-pos", nil)
    if m and m.x then S.mouse = { x = m.x, y = m.y, hover = m.hover ~= false } end
end

local function on_down()
    pointer()
    S.shown = true
    render()
    local h = hit_at(S.mouse.x, S.mouse.y)
    if S.menu and not (h and h.id:find("^menu")) then
        -- Outside the menu: it closes, nothing else.
        S.down = nil
        S.close_menu()
        render()
        return
    end
    S.down = h
    if h and h.kind == "seek" then
        S.dragging = "seek"
        seek_to(h, S.mouse.x, false)
    elseif h and h.kind == "volume" then
        S.dragging = "volume"
        volume_to(h, S.mouse.x)
    end
    render()
end

local function on_up()
    pointer()
    local h = S.down
    S.down = nil
    if S.dragging and h then
        if h.kind == "seek" then seek_to(h, S.mouse.x, true) end
        S.dragging = nil
    elseif h then
        local at = hit_at(S.mouse.x, S.mouse.y)
        if at and at.id == h.id and at.act then at.act() end
    end
    show_for_a_while()
    render()
end

local function noop() end
for _, name in ipairs(SECTIONS) do
    local list = { { "mbtn_left", on_up, on_down }, { "mbtn_left_dbl", noop } }
    if name == "ddm-panel" then
        list[#list + 1] = { "wheel_up", function() P.scroll(S, -1); schedule() end }
        list[#list + 1] = { "wheel_down", function() P.scroll(S, 1); schedule() end }
    end
    mp.set_key_bindings(list, name, "force")
    set_area(name, nil)
    mp.enable_key_bindings(name)
end
mp.set_key_bindings({
    { "esc", function()
        if S.menu then S.close_menu() else S.toggle_panel(false) end
    end },
}, "ddm-esc", "force")
mp.add_key_binding(nil, "playlist", function() S.toggle_panel() end)

local function inside(r, x, y)
    return r and x >= r[1] and x <= r[3] and y >= r[2] and y <= r[4]
end

local function moved(x, y, hover)
    S.mouse = { x = x, y = y, hover = hover }
    S.over = hover and (inside(rects.bar, x, y) or inside(rects.panel, x, y) or inside(rects.menu, x, y)) or false
    if S.dragging and S.down then
        if S.down.kind == "seek" then seek_to(S.down, x, false) end
        if S.down.kind == "volume" then volume_to(S.down, x) end
    end
    if hover then
        show_for_a_while()
    else
        S.until_t = 0
        if not keep_shown() then S.shown = false end
        schedule()
    end
end

mp.observe_property("mouse-pos", "native", function(_, m)
    if not m or S.test then return end
    moved(m.x or -1, m.y or -1, m.hover ~= false)
end)

for _, p in ipairs({ "pause", "time-pos", "duration", "volume", "mute", "fullscreen", "ontop", "speed",
    "playlist-count", "playlist-pos", "playlist-playing-pos", "playlist", "osd-dimensions",
    "demuxer-cache-state", "track-list", "sid", "aid", "media-title", "idle-active", "chapter-list" }) do
    mp.observe_property(p, "native", function(name)
        if name == "pause" then
            if keep_shown() then S.shown = true else show_for_a_while() end
        end
        if name == "time-pos" then
            S.last_pos = S.get("time-pos", nil)
        end
        if S.shown or S.panel_open then schedule() end
    end)
end

-- What a key or a button did, said in the picture (the player's own words and bar are off:
-- `--osd-bar=no`, `--osd-on-seek=no`, the keys `no-osd`). Never for what a file's start sets.
local function settled()
    return now() - S.loaded_at > 1.5
end
-- From a file's start (its tracks chosen then) until a moment after it is loaded.
mp.register_event("start-file", function() S.loaded_at = now() + 600 end)
mp.register_event("file-loaded", function() S.loaded_at = now() end)
mp.register_event("end-file", function() S.loaded_at = now() end)

local function feedback(name, fn)
    local first = true
    mp.observe_property(name, "native", function(_, v)
        if first then
            first = false
            return
        end
        if settled() and v ~= nil then fn(v) end
    end)
end
feedback("volume", function(v)
    toast({ text = string.format("%s %d%%", opts.tip_volume, math.floor(v + 0.5)), level = clamp(v / 100, 0, 1) })
end)
feedback("mute", function(v) toast({ text = v and opts.tip_mute or opts.tip_unmute }) end)
feedback("speed", function(v) toast({ text = B.speed_label(v), sub = opts.tip_speed }) end)
local function track_said(prop, kind, title)
    feedback(prop, function(v)
        local label = opts.word_off
        for _, t in ipairs(S.get("track-list", {})) do
            if t.type == kind and t.id == v then label = M.track_name(t, opts) end
        end
        toast({ text = label, sub = title })
    end)
end
track_said("sid", "sub", opts.tip_subs)
track_said("aid", "audio", opts.tip_audio)

-- A seek (a button, a key, the wheel of a remote): the bar shows where it is now, and how far it
-- went is said ("+10 s"); the seek bar's own clicks and drags show themselves.
local seek_from, seek_quiet = nil, false
mp.register_event("seek", function()
    -- The seek bar's own (it asked for it a moment ago): no note.
    if S.dragging or now() - bar_seek < 0.25 then
        seek_quiet = true
    elseif seek_from == nil then
        seek_from = S.last_pos
    end
end)
mp.register_event("playback-restart", function()
    local from, quiet = seek_from, seek_quiet
    seek_from, seek_quiet = nil, false
    if quiet or from == nil or not settled() then return end
    local pos = S.get("time-pos", nil)
    if not pos then return end
    local d = pos - from
    local duration = S.get("duration", 0) or 0
    local sub = B.time(pos) .. (duration > 0 and ("  /  " .. B.time(duration)) or "")
    local text = string.format("%s%d s", d >= 0 and "+" or "−", math.floor(math.abs(d) + 0.5))
    toast({ text = text, sub = sub })
    show_for_a_while()
end)

-- What the player shows (a video, a song with its cover, a song alone): a song gets its own
-- view, its cover moved up to make room for its words.
local function follow_mode()
    local m = N.mode(S.get)
    if m ~= S.mode then
        S.mode = m
        N.apply(m)
    end
    schedule()
end
for _, p in ipairs({ "current-tracks/video", "current-tracks/audio", "metadata" }) do
    mp.observe_property(p, "native", follow_mode)
end

-- A picture of the video (the Settings menu, the S key), said in the controls' own design.
mp.register_script_message("ddm-shot", function(what)
    mp.command("no-osd screenshot " .. (what == "video" and "video" or "subtitles"))
    toast({ text = opts.word_saved })
end)

-- For DDM's own checks: the controls shown with the pointer at (x, y), pictures taken of them.
mp.register_script_message("ddm-controls-test", function(x, y)
    S.test = true
    S.shown = true
    moved(tonumber(x) or -1, tonumber(y) or -1, true)
    render()
end)

S.shown = S.get("pause", false)
schedule()
