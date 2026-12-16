-- The Dannex Player's menus over the control bar: Speed, Subtitles (off, each track, Find
-- subtitles...), Sound track and Settings (repeat, shuffle, the picture's shape, a picture). A row
-- clicked chooses; a click anywhere else, or Esc, closes it.

local D = require "draw"
local B = require "bar"
local M = {}

local SPEEDS = { 0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2 }
-- The picture's shapes Settings goes through ("no": the video's own).
local SHAPES = { { "no", nil }, { "16:9", "16:9" }, { "4:3", "4:3" }, { "21:9", "2.333" } }

-- Whether loop option `prop` (loop-file, loop-playlist) repeats now.
local function looping(get, prop)
    local v = get(prop, "no")
    return v ~= "no" and v ~= false and v ~= 0
end

local function clamp(v, lo, hi) return math.max(lo, math.min(hi, v)) end

-- A track's name: its title, its language, or "Track 2". A subtitle file's title is its file
-- name's end ("en.srt"): its language says more.
function M.track_name(t, opts)
    local title, lang = t.title, t.lang
    if title and t.external then
        title = title:gsub("%.[%w]+$", "")
        if lang and title:lower() == lang:lower() then title = nil end
    end
    if lang and #lang <= 3 then lang = lang:upper() end
    if title and title ~= "" and lang and lang ~= "" and not title:lower():find(lang:lower(), 1, true) then
        return title .. "  (" .. lang .. ")"
    end
    if title and title ~= "" then return title end
    if lang and lang ~= "" then return lang end
    return string.format("%s %d", opts.word_track, t.id or 0)
end

-- The rows of menu `kind`: {key, label, on, act} or {sep = true}.
local function rows(kind, S)
    local get, opts, list = S.get, S.opts, {}
    if kind == "speed" then
        local now = get("speed", 1) or 1
        for _, v in ipairs(SPEEDS) do
            local label = B.speed_label(v)
            if v == 1 then label = label .. "   " .. opts.word_normal end
            list[#list + 1] = { key = tostring(v), label = label, on = math.abs(now - v) < 0.001,
                act = function() mp.set_property_number("speed", v) end }
        end
    elseif kind == "subs" or kind == "audio" then
        local typ, prop = kind == "subs" and "sub" or "audio", kind == "subs" and "sid" or "aid"
        local current = get(prop, false)
        if kind == "subs" then
            list[#list + 1] = { key = "no", label = opts.word_off, on = current == false or current == "no",
                act = function() mp.set_property("sid", "no") end }
        end
        for _, t in ipairs(get("track-list", {})) do
            if t.type == typ then
                local id = t.id
                list[#list + 1] = { key = tostring(id), label = M.track_name(t, opts), on = t.selected == true,
                    act = function() mp.set_property_number(prop, id) end }
            end
        end
        if kind == "subs" then
            list[#list + 1] = { sep = true }
            list[#list + 1] = { key = "find", label = opts.word_find_subs,
                act = function() mp.commandv("script-message", "ddm-find-subs") end }
        end
    elseif kind == "more" then
        local say = S.say or function() end
        local function toggle(key, prop, label)
            local on = looping(get, prop)
            list[#list + 1] = { key = key, label = label, on = on, act = function()
                mp.set_property(prop, on and "no" or "inf")
                say({ text = label, sub = on and opts.word_off or opts.word_on })
            end }
        end
        toggle("loop-file", "loop-file", opts.word_loop_file)
        local count = get("playlist-count", 1) or 1
        if count > 1 then
            toggle("loop-list", "loop-playlist", opts.word_loop_list)
            list[#list + 1] = { key = "shuffle", label = opts.word_shuffle, act = function()
                mp.command("playlist-shuffle")
                say({ text = opts.word_shuffle })
            end }
        end
        if S.mode == "video" then
            list[#list + 1] = { sep = true }
            local i = S.shape or 1
            local name = SHAPES[i][1] == "no" and opts.word_auto or SHAPES[i][1]
            list[#list + 1] = { key = "shape", label = opts.word_aspect .. ":  " .. name, keep = true,
                act = function()
                    S.shape = i % #SHAPES + 1
                    local next = SHAPES[S.shape]
                    mp.set_property("video-aspect-override", next[2] or "no")
                    say({ text = next[1] == "no" and opts.word_auto or next[1], sub = opts.word_aspect })
                end }
            list[#list + 1] = { key = "shot", label = opts.word_screenshot,
                act = function() mp.commandv("script-message", "ddm-shot", "video") end }
        end
    end
    return list
end

-- Menu S.menu ({kind, x: the button's middle}) over the bar whose top is `above`.
function M.render(c, S, above)
    local out, u, opts = c.out, c.u, S.opts
    local kind = S.menu.kind
    local list = rows(kind, S)
    local title = ({ speed = opts.tip_speed, subs = opts.tip_subs, audio = opts.tip_audio,
        more = opts.tip_settings })[kind] or ""
    local fs, rh, pad, head = 15 * u, 36 * u, 8 * u, 40 * u
    local w = D.width(title, 13 * u) + 40 * u
    for _, r in ipairs(list) do
        if r.label then w = math.max(w, D.width(r.label, fs) + 64 * u) end
    end
    w = clamp(w, 200 * u, c.W - 16 * u)
    local most = math.max(2, math.floor((above - 16 * u - head - 2 * pad) / rh))
    local shown = {}
    for _, r in ipairs(list) do
        if #shown < most then shown[#shown + 1] = r end
    end
    local h = head + pad * 2
    for _, r in ipairs(shown) do h = h + (r.sep and 9 * u or rh) end
    local x = clamp(S.menu.x - w / 2, 8 * u, c.W - w - 8 * u)
    local y = math.max(8 * u, above - h - 6 * u)
    D.shape(out, x, y + 3 * u, D.SHADE, "A0", D.round(w, h, 12 * u))
    D.shape(out, x, y, D.PANEL, "08", D.round(w, h, 12 * u))
    c.hit("menu", x, y, x + w, y + h, {})
    D.text(out, x + 18 * u, y + head / 2 + 4 * u, 4, 13 * u, D.MUTED, "00", title, true)
    local ry = y + head
    for _, r in ipairs(shown) do
        if r.sep then
            D.shape(out, x + 14 * u, ry + 4 * u, D.WHITE, "D8", D.rect(w - 28 * u, u))
            ry = ry + 9 * u
        else
            local hot = c.over(x + 4 * u, ry, x + w - 4 * u, ry + rh)
            if hot then D.shape(out, x + 6 * u, ry + 2 * u, D.HOVER, "00", D.round(w - 12 * u, rh - 4 * u, 8 * u)) end
            if r.on then D.icons.check(out, x + 14 * u, ry + rh / 2 - 9 * u, 18 * u, D.ACCENT, "00") end
            D.text(out, x + 42 * u, ry + rh / 2, 4, fs, r.on and D.ACCENT or D.WHITE, "00",
                D.fit(r.label, fs, w - 56 * u), r.on)
            local act, keep = r.act, r.keep
            c.hit("menu:" .. kind .. ":" .. r.key, x + 4 * u, ry, x + w - 4 * u, ry + rh, {
                act = function()
                    act()
                    -- A row that goes through choices (the picture's shape) keeps it open.
                    if not keep then S.close_menu() end
                end,
            })
            ry = ry + rh
        end
    end
    c.no_tip = true
end

return M
