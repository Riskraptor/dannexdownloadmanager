-- What the Dannex Player offers over the picture's lower right while it plays: past an opening, a
-- recap or the credits (the file's own chapters say where they are), and near a file's end the next
-- one in the list, by its name. Each goes by itself; nothing is skipped unless asked.

local D = require "draw"
local P = require "panel"
local C = {}

-- The chapters' names that say what they are, whole ("OP", "Intro") or as words of a name
-- ("Opening Credits").
local WHOLE = { op = "intro", ed = "credits", ["op1"] = "intro", ["op2"] = "intro", ["ed1"] = "credits",
    ["ed2"] = "credits", ncop = "intro", nced = "credits", avant = "recap" }
local WORDS = {
    { "recap", "recap" }, { "previously", "recap" }, { "opening", "intro" }, { "intro", "intro" },
    { "main title", "intro" }, { "title sequence", "intro" }, { "vorspann", "intro" },
    { "ending", "credits" }, { "credits", "credits" }, { "outro", "credits" }, { "abspann", "credits" },
}

-- Near its end: the next file's card this many seconds before, in a file at least so long.
local NEXT_AT, LONG = 25, 240
-- A chapter that can be gone past lasts this long.
local LEAST, MOST = 8, 420
-- How long the button stays once its chapter began (it comes back with the controls).
local STAYS = 12

function C.what(title)
    local t = tostring(title or ""):lower():gsub("^%s+", ""):gsub("%s+$", "")
    if WHOLE[t] then return WHOLE[t] end
    for _, w in ipairs(WORDS) do
        if t:find(w[1], 1, true) then return w[2] end
    end
    return nil
end

-- The part playing at `pos` that can be gone past: {what, from, to}, from chapters `list` of a file
-- `duration` long.
function C.part(list, pos, duration)
    for i, ch in ipairs(list or {}) do
        local from = ch.time or 0
        local to = list[i + 1] and list[i + 1].time or duration
        if pos >= from and pos < to then
            local what = C.what(ch.title)
            local long = to - from
            if not what or long < LEAST or long > MOST then return nil end
            -- An opening is in its first half, its credits in the second.
            if what ~= "credits" and from > duration / 2 then return nil end
            if what == "credits" and from < duration / 2 then return nil end
            return { what = what, from = from, to = to, last = list[i + 1] == nil }
        end
    end
    return nil
end

-- The file after the one playing, its place in the list (none while one file repeats).
local function following(S)
    local pl = S.get("playlist-playing-pos", -1) or -1
    local count = S.get("playlist-count", 1) or 1
    if pl < 0 or pl + 1 >= count then return nil end
    local loop = S.get("loop-file", "no")
    if loop ~= "no" and loop ~= false then return nil end
    return pl + 1
end

-- What is offered now: {kind = "skip", what, to} or {kind = "next", index, left}.
function C.now(S)
    if S.mode ~= "video" or S.get("idle-active", false) or S.get("eof-reached", false) then return nil end
    local pos, duration = S.get("time-pos", nil), S.get("duration", nil)
    if not pos or not duration or duration <= 0 then return nil end
    local part = C.part(S.get("chapter-list", {}), pos, duration)
    local after = following(S)
    local left = duration - pos
    local near = duration >= LONG and left <= NEXT_AT
    if after and S.next_hidden ~= after and (near or (part and part.what == "credits" and part.last)) then
        return { kind = "next", index = after, left = left }
    end
    if part and not (part.what == "credits" and part.last) and (S.shown or pos - part.from <= STAYS) then
        return { kind = "skip", what = part.what, to = part.to }
    end
    return nil
end

local function button(c, id, x, y, w, h, label, strong, act)
    local out, u = c.out, c.u
    local hot = c.over(x, y, x + w, y + h)
    if strong then
        D.shape(out, x, y, D.ACCENT, hot and "00" or "18", D.round(w, h, 9 * u))
    else
        D.shape(out, x, y, D.WHITE, hot and "C8" or "E0", D.round(w, h, 9 * u))
    end
    D.text(out, x + w / 2, y + h / 2, 5, 15 * u, strong and D.INK or D.WHITE, "00",
        D.fit(label, 15 * u, w - 12 * u), true)
    c.hit(id, x, y, x + w, y + h, { act = act })
end

-- Drawn in frame `c` with its foot at `bottom`; returns its rectangle (its clicks), if any.
function C.render(c, S, bottom)
    local now = C.now(S)
    S.card = now and now.kind or nil
    if not now then return nil end
    local out, u, opts = c.out, c.u, S.opts
    if now.kind == "skip" then
        local label = ({ intro = opts.word_skip_intro, recap = opts.word_skip_recap,
            credits = opts.word_skip_credits })[now.what]
        local h = 42 * u
        local w = D.width(label, 16 * u) + 68 * u
        local x, y = c.W - w - 20 * u, bottom - h - 14 * u
        local hot = c.over(x, y, x + w, y + h)
        D.shape(out, x, y, D.PANEL, hot and "00" or "18", D.round(w, h, 10 * u))
        D.outline(out, x, y, D.WHITE, hot and "40" or "90", 1.5 * u, D.round(w, h, 10 * u))
        D.text(out, x + 18 * u, y + h / 2, 4, 16 * u, D.WHITE, "00", label, true)
        D.icons.next(out, x + w - 38 * u, y + h / 2 - 11 * u, 22 * u, D.WHITE, "00")
        local to = now.to
        c.hit("skip", x, y, x + w, y + h, { act = function()
            mp.commandv("seek", tostring(to), "absolute", "exact")
        end })
        return { x, y, x + w, y + h }
    end
    local entry = S.get("playlist", {})[now.index + 1] or {}
    local name = P.name(entry)
    local speed = S.get("speed", 1) or 1
    local secs = math.max(0, math.ceil(now.left / math.max(speed, 0.1)))
    local head = opts.word_next_in:gsub("{n}", tostring(secs))
    local w = math.min(math.max(D.width(name, 16 * u) + 40 * u, 320 * u), 460 * u, c.W - 40 * u)
    local h = 126 * u
    local x, y = c.W - w - 20 * u, bottom - h - 14 * u
    D.shape(out, x, y + 3 * u, D.SHADE, "A0", D.round(w, h, 12 * u))
    D.shape(out, x, y, D.PANEL, "08", D.round(w, h, 12 * u))
    D.text(out, x + 20 * u, y + 24 * u, 4, 13 * u, D.MUTED, "00", D.fit(head, 13 * u, w - 40 * u), false)
    D.text(out, x + 20 * u, y + 48 * u, 4, 16 * u, D.WHITE, "00", D.fit(name, 16 * u, w - 40 * u), true)
    local bw, bh, by = (w - 50 * u) / 2, 36 * u, y + h - 50 * u
    local index = now.index
    button(c, "next-now", x + 20 * u, by, bw, bh, opts.word_play_now, true,
        function() mp.commandv("playlist-play-index", tostring(index)) end)
    button(c, "next-hide", x + 30 * u + bw, by, bw, bh, opts.word_hide, false,
        function() S.next_hidden = index end)
    return { x, y, x + w, y + h }
end

return C
