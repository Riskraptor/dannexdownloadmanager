-- The Dannex Player's menus over the control bar: Speed, Subtitles (off, each track, their size,
-- delay and look, Find subtitles...), Sound (its tracks, louder, the night's, its delay), Save and
-- Settings (repeat, shuffle, the picture's shape, a picture, the small window, the keys). A row
-- clicked chooses, one with − and + goes down and up; a click anywhere else, or Esc, closes it; the
-- wheel scrolls one longer than the picture.

local D = require "draw"
local B = require "bar"
local Z = require "save"
local T = require "tune"
local L = require "langs"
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

-- A track's name: its language and its title, or "Track 2". A subtitle file's title is its file
-- name's end ("en.srt"): its language says more.
function M.track_name(t, opts)
    local title, lang = t.title, t.lang
    if title and t.external then
        title = title:gsub("%.[%w]+$", "")
        if lang and title:lower() == lang:lower() then title = nil end
    end
    lang = L.name(lang)
    if title and title ~= "" and lang then
        -- "English", "English (Forced)", "Forced": the language said once.
        if title:lower():find(lang:lower(), 1, true) then return title end
        return lang .. "  ·  " .. title
    end
    if title and title ~= "" then return title end
    if lang then return lang end
    return string.format("%s %d", opts.word_track, t.id or 0)
end

local function extend(list, more)
    for _, r in ipairs(more) do list[#list + 1] = r end
end

-- The rows of menu `kind`: {key, label, on, act}, {key, label, value, less, more} or {sep = true}.
local function rows(kind, S)
    local get, opts, list = S.get, S.opts, {}
    if kind == "save" then return Z.rows(S) end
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
        list[#list + 1] = { sep = true }
        if kind == "subs" then
            list[#list + 1] = { key = "find", label = opts.word_find_subs,
                act = function() mp.commandv("script-message", "ddm-find-subs") end }
            if current ~= false and current ~= "no" then extend(list, T.subs_rows()) end
        else
            extend(list, T.sound_rows())
        end
    elseif kind == "more" then
        local say = S.say or function() end
        -- The bar's buttons a small window has no room for.
        local out = S.left_out or {}
        if out.save then list[#list + 1] = { key = "save", label = opts.tip_save .. "...", goes = "save" } end
        if out.audio then list[#list + 1] = { key = "audio", label = opts.tip_audio .. "...", goes = "audio" } end
        if out.list then
            list[#list + 1] = { key = "list", label = opts.tip_list, act = function() S.toggle_panel(true) end }
        end
        if #list > 0 then list[#list + 1] = { sep = true } end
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
        list[#list + 1] = { key = "part", label = T.part_label(), on = T.part() ~= nil, act = T.part_step }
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
            local full = (get("panscan", 0) or 0) > 0.5
            list[#list + 1] = { key = "fill", label = opts.word_fill, on = full, act = function()
                mp.set_property_number("panscan", full and 0 or 1)
                say({ text = opts.word_fill, sub = full and opts.word_off or opts.word_on })
            end }
            list[#list + 1] = { key = "shot", label = opts.word_screenshot,
                act = function() mp.commandv("script-message", "ddm-shot", "video") end }
            list[#list + 1] = { key = "small", label = opts.word_mini, on = T.is_small(), act = T.small }
        end
        list[#list + 1] = { sep = true }
        list[#list + 1] = { key = "details", label = opts.word_details, act = function() S.open_sheet("details") end }
        list[#list + 1] = { key = "keys", label = opts.word_keys, act = function() S.open_sheet("keys") end }
    end
    return list
end

-- Menu S.menu ({kind, x: the button's middle}) over the bar whose top is `above`.
function M.render(c, S, above)
    local out, u, opts = c.out, c.u, S.opts
    local kind = S.menu.kind
    local list = rows(kind, S)
    local title = ({ speed = opts.tip_speed, subs = opts.tip_subs, audio = opts.tip_audio,
        more = opts.tip_settings, save = opts.tip_save })[kind] or ""
    local fs, rh, pad, head = 15 * u, 36 * u, 8 * u, 40 * u
    local w = D.width(title, 13 * u) + 40 * u
    for _, r in ipairs(list) do
        if r.label then
            w = math.max(w, D.width(r.label, fs) + (r.value and 64 + 138 or 64) * u)
        end
    end
    w = clamp(w, 200 * u, c.W - 16 * u)
    local most = math.max(2, math.floor((above - 16 * u - head - 2 * pad) / rh))
    -- Longer than the picture: from where the wheel brought it, what is chosen in sight at first.
    if not S.menu.from then
        S.menu.from = 0
        for i, r in ipairs(list) do
            if r.on and i > most then S.menu.from = i - math.floor(most / 2) end
        end
    end
    S.menu.from = clamp(S.menu.from, 0, math.max(0, #list - most))
    local shown = {}
    for i = S.menu.from + 1, math.min(#list, S.menu.from + most) do shown[#shown + 1] = list[i] end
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
                D.fit(r.label, fs, w - (r.value and 56 + 138 or 56) * u), r.on)
            if r.value then
                -- "−  +0.3 s  +": down and up, the value between them.
                local right = x + w - 14 * u
                D.text(out, right - 68 * u, ry + rh / 2, 5, fs, D.WHITE, "00", r.value, true)
                for _, b in ipairs({ { "less", right - 136 * u, "−", r.less }, { "more", right - 30 * u, "+", r.more } }) do
                    local lit = c.over(b[2], ry + 3 * u, b[2] + 30 * u, ry + rh - 3 * u)
                    D.shape(out, b[2], ry + rh / 2 - 15 * u, D.WHITE, lit and "B8" or "DC", D.circle(30 * u))
                    D.text(out, b[2] + 15 * u, ry + rh / 2, 5, 18 * u, D.WHITE, "00", b[3], true)
                end
            end
            local act, keep = r.act, r.keep
            local id = "menu:" .. kind .. ":" .. r.key
            c.hit(id, x + 4 * u, ry, x + w - 4 * u, ry + rh, {
                act = (act or r.goes) and function()
                    if r.goes then
                        S.menu.kind, S.menu.from = r.goes, nil
                        return
                    end
                    act()
                    -- A row that goes through choices (the picture's shape) keeps it open.
                    if not keep and S.menu then S.close_menu() end
                end or nil,
            })
            if r.value then
                local right = x + w - 14 * u
                c.hit(id .. ":less", right - 136 * u, ry, right - 104 * u, ry + rh, { act = r.less })
                c.hit(id .. ":more", right - 32 * u, ry, right, ry + rh, { act = r.more })
            end
            ry = ry + rh
        end
    end
    if #list > #shown then
        -- Where it is scrolled to.
        local track = ry - (y + head)
        local th = track * #shown / #list
        local ty = y + head + (track - th) * S.menu.from / math.max(1, #list - most)
        D.shape(out, x + w - 5 * u, ty, D.WHITE, "B0", D.round(3 * u, th, 1.5 * u))
    end
    c.no_tip = true
end

-- Scrolled by `d` rows (the wheel).
function M.scroll(S, d)
    if S.menu then S.menu.from = math.max(0, (S.menu.from or 0) + d) end
end

return M
