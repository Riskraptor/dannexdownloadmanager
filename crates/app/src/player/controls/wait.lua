-- The Dannex Player's sign of a wait: never a still picture that says nothing. After a quarter of
-- a second without playing, a ring in the picture's middle (filling while how far it is is known,
-- else going round), under it why it waits (starting, going elsewhere in the film, another sound
-- track or subtitles, loading more) and what DDM knows of it (the speed, the people it waits for).
-- Why is known here at once; DDM's part comes with `ddm-wait`.

local D = require "draw"
local B = require "bar"
local W = {}

local SHOW_AFTER, REPEATING = 0.25, 1.5
local FADE = 0.18

local since = nil -- waiting since
local cause = nil -- why, as seen here
local cause_at = 0
local told = {} -- what DDM said: cause, part (0 to 1, or nil), line
local after = SHOW_AFTER

-- Why it waits next, seen here: a file opened ("start"), the person's change ("seek", "audio",
-- "subs"). A file's start stays its start (its own place and tracks are chosen then).
function W.because(what)
    if cause == "start" and what ~= "start" then return end
    cause = what
    cause_at = mp.get_time()
end

function W.said(what, part, line)
    told = { cause = what, part = tonumber(part or ""), line = line ~= "" and line or nil }
end

-- It shows its picture: what it waited for is over.
function W.done()
    cause = nil
    told = {}
end

-- Whether the player waits now (never while it is paused by the person, or has ended).
local function waits(get)
    if get("idle-active", false) or get("eof-reached", false) then return false end
    if get("seeking", false) or cause == "start" then return true end
    return get("core-idle", false) and not get("pause", false)
end

-- How long until the sign shows: nil when nothing waits, 0 when it is shown. `repeating`: a part
-- plays again and again, each turn's short stop is no wait.
function W.update(get, now, repeating)
    after = repeating and REPEATING or SHOW_AFTER
    if not waits(get) then
        since = nil
        told = {}
        return nil
    end
    if not since then
        since = now
        -- A change long ago (served without a wait) isn't what this one is for.
        if cause ~= "start" and now - cause_at > 3 then cause = nil end
    end
    return math.max(0, since + after - now)
end

-- What it shows now ("" for nothing), for DDM's own checks.
function W.shown(now)
    if not since or now - since < after then return "" end
    return cause or told.cause or "stall"
end

-- How far it has faded in, as an ASS alpha on top of `alpha` (00 solid, FF gone).
local function faded(alpha, f)
    return string.format("%02X", math.floor(255 - (255 - tonumber(alpha, 16)) * f + 0.5))
end

-- The sign in frame `c`, drawn at `now`. True while it moves (the frame is drawn again soon).
function W.render(c, S, now)
    local why = W.shown(now)
    if why == "" then return false end
    local out, u, opts, get = c.out, c.u, S.opts, S.get
    local f = opts.still and 1 or math.min(1, (now - since - after) / FADE)
    local words = why == "start" and opts.wait_start or why == "audio" and opts.wait_audio
        or why == "subs" and opts.wait_subs or opts.wait_stall
    if why == "seek" then
        words = opts.wait_seek:gsub("{time}", (B.time(get("time-pos", 0) or 0):gsub("%%", "%%%%")))
    end
    local part = told.part
    local line = told.line
    local big, small, d = 18 * u, 14 * u, 64 * u
    local x, y = c.W / 2, c.H / 2
    local song = S.mode ~= "video"
    if song then
        -- A song's view keeps its place: a small ring and the words on one pill at the top.
        big, d = 15 * u, 22 * u
        local w = D.width(words, big) + d + 46 * u
        x, y = c.W / 2 - w / 2 + 16 * u + d / 2, 40 * u
        D.shape(out, c.W / 2 - w / 2, y - 20 * u, D.INK, faded("18", f), D.pill(w, 40 * u))
        D.text(out, x + d / 2 + 12 * u, y, 4, big, D.WHITE, faded("00", f), words, true)
    else
        -- The picture stands dimmed behind it.
        D.shape(out, 0, 0, D.SHADE, faded("78", f), D.rect(c.W, c.H))
        D.text(out, x, y + d / 2 + 26 * u, 5, big, D.WHITE, faded("00", f), D.fit(words, big, c.W - 48 * u), true)
        if line then
            D.text(out, x, y + d / 2 + 50 * u, 5, small, D.MUTED, faded("00", f), D.fit(line, small, c.W - 48 * u), false)
        end
    end
    local thick = song and 3 * u or 5 * u
    D.arc(out, x, y, d, thick, 0, 1, D.WHITE, faded("B8", f))
    if part then
        if part > 0.005 then D.arc(out, x, y, d, thick, 0, part, D.ACCENT, faded("00", f)) end
        if not song then
            D.text(out, x, y, 5, 15 * u, D.WHITE, faded("00", f), string.format("%d%%", math.floor(part * 100)), true)
        end
        return f < 1
    end
    -- How far isn't known: a quarter of the ring going round, or standing at its top when the
    -- system asks for less motion.
    local at = opts.still and 0 or (now * 0.9) % 1
    D.arc(out, x, y, d, thick, at, at + 0.26, D.ACCENT, faded("00", f))
    return not opts.still
end

return W
