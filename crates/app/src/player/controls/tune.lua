-- What the person sets once and keeps in the Dannex Player: how the subtitles look, the sound of
-- the night, louder sound, and the small window. DDM remembers them between plays
-- (`ddm-keep-setting`, given back as the script option `ddm-settings`).

local T = {}

-- The subtitles' looks, for those that bring none of their own.
local LOOKS = {
    { key = "plain", colour = "#FFFFFFFF", style = "outline-and-shadow", back = "#00000000" },
    { key = "yellow", colour = "#FFFFE45C", style = "outline-and-shadow", back = "#00000000" },
    { key = "box", colour = "#FFFFFFFF", style = "background-box", back = "#B0000000" },
}
local GAINS = { 0, 6, 12 }
local NIGHT = "@ddm-night:lavfi=[dynaudnorm=f=250:g=11:p=0.85:m=8]"

local S, opts
local now = { scale = 1, look = 1, gain = 0, night = false }

local function clamp(v, lo, hi) return math.max(lo, math.min(hi, v)) end
local function keep(name, value) mp.commandv("script-message", "ddm-keep-setting", name, tostring(value)) end
local function say(text, sub) S.say({ text = text, sub = sub }) end

local function look_name(i)
    return ({ plain = opts.word_look_plain, yellow = opts.word_look_yellow, box = opts.word_look_box })[LOOKS[i].key]
end

local function apply_look()
    local l = LOOKS[now.look]
    mp.set_property("sub-color", l.colour)
    mp.set_property("sub-border-style", l.style)
    mp.set_property("sub-back-color", l.back)
end

local function apply_night()
    mp.commandv("no-osd", "af", now.night and "add" or "remove", now.night and NIGHT or "@ddm-night")
end

-- As DDM remembers them: "sub_scale=1.2;sub_look=yellow;night=yes;gain=6".
function T.start(state, given)
    S, opts = state, state.opts
    for name, value in tostring(given or ""):gmatch("([%w_]+)=([^;]*)") do
        if name == "sub_scale" then now.scale = clamp(tonumber(value) or 1, 0.5, 3) end
        if name == "gain" then now.gain = clamp(tonumber(value) or 0, 0, 12) end
        if name == "night" then now.night = value == "yes" end
        if name == "sub_look" then
            for i, l in ipairs(LOOKS) do
                if l.key == value then now.look = i end
            end
        end
    end
    if now.scale ~= 1 then mp.set_property_number("sub-scale", now.scale) end
    if now.look ~= 1 then apply_look() end
    if now.gain ~= 0 then mp.set_property_number("volume-gain", now.gain) end
    if now.night then apply_night() end
end

local function seconds(v)
    if math.abs(v) < 0.005 then return "0 s" end
    return string.format("%s%.1f s", v > 0 and "+" or "−", math.abs(v))
end
T.seconds = seconds

-- A row that goes up and down: {label, value, less, more}.
local function delay(key, label, prop)
    local function by(d)
        return function()
            local v = math.floor(((S.get(prop, 0) or 0) + d) * 10 + 0.5) / 10
            mp.set_property_number(prop, clamp(v, -60, 60))
        end
    end
    return { key = key, label = label, value = seconds(S.get(prop, 0) or 0), less = by(-0.1), more = by(0.1) }
end

-- The Subtitles menu's own settings, while subtitles show.
function T.subs_rows()
    local function size(d)
        return function()
            now.scale = clamp(math.floor((now.scale + d) * 10 + 0.5) / 10, 0.5, 3)
            mp.set_property_number("sub-scale", now.scale)
            keep("sub_scale", now.scale)
        end
    end
    return {
        { key = "size", label = opts.word_sub_size, value = string.format("%d%%", math.floor(now.scale * 100 + 0.5)),
            less = size(-0.1), more = size(0.1) },
        delay("delay", opts.word_sub_delay, "sub-delay"),
        { key = "look", label = opts.word_sub_look .. ":  " .. look_name(now.look), keep = true, act = function()
            now.look = now.look % #LOOKS + 1
            apply_look()
            keep("sub_look", LOOKS[now.look].key)
        end },
    }
end

-- The Sound menu's.
function T.sound_rows()
    local louder = now.gain == 0 and opts.word_off or string.format("+%d dB", now.gain)
    return {
        { key = "louder", label = opts.word_louder .. ":  " .. louder, keep = true, act = function()
            local i = 1
            for n, g in ipairs(GAINS) do
                if g == now.gain then i = n end
            end
            now.gain = GAINS[i % #GAINS + 1]
            mp.set_property_number("volume-gain", now.gain)
            keep("gain", now.gain)
        end },
        { key = "night", label = opts.word_night, on = now.night, keep = true, act = function()
            now.night = not now.night
            apply_night()
            keep("night", now.night and "yes" or "no")
            say(opts.word_night, now.night and opts.word_on or opts.word_off)
        end },
        delay("delay", opts.word_sound_delay, "audio-delay"),
    }
end

-- A part of the file again and again: its start, its end, then no more.
function T.part()
    local a, b = S.get("ab-loop-a", "no"), S.get("ab-loop-b", "no")
    local set_a, set_b = type(a) == "number", type(b) == "number"
    return set_a and a or nil, set_b and b or nil
end
function T.part_label()
    local a, b = T.part()
    if a and b then return opts.word_part_stop end
    if a then return opts.word_part_to end
    return opts.word_part
end
function T.part_step()
    local a, b = T.part()
    local pos = S.get("time-pos", 0) or 0
    if a and b then
        mp.set_property("ab-loop-a", "no")
        mp.set_property("ab-loop-b", "no")
        say(opts.word_part, opts.word_off)
    elseif a then
        -- Marked the wrong way round: the part is between the two all the same.
        if pos < a then a, pos = pos, a end
        if pos - a < 0.5 then pos = a + 0.5 end
        mp.set_property_number("ab-loop-a", a)
        mp.set_property_number("ab-loop-b", pos)
        say(opts.word_part, opts.word_on)
    else
        mp.set_property_number("ab-loop-a", pos)
        say(opts.word_part_to)
    end
end

-- The small window: at the screen's lower right, above the others, without its frame.
local before
function T.is_small() return before ~= nil end
function T.small()
    if before then
        local b = before
        before = nil
        mp.set_property_bool("border", b.border)
        mp.set_property_bool("ontop", b.ontop)
        mp.set_property("geometry", b.geometry)
        mp.set_property_number("window-scale", b.scale)
        return
    end
    local scale = S.get("current-window-scale", 1) or 1
    before = { border = S.get("border", true), ontop = S.get("ontop", false),
        geometry = mp.get_property("geometry", ""), scale = scale }
    mp.set_property_bool("fullscreen", false)
    mp.set_property_bool("window-maximized", false)
    mp.set_property_bool("border", false)
    mp.set_property_bool("ontop", true)
    mp.set_property("geometry", "26%x26%-24-24")
end

return T
