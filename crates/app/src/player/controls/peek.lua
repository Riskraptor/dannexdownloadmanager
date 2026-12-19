-- The small picture over the seek bar: what the film shows where the pointer is. DDM makes it
-- ("ddm-peek", on request, one per few seconds of film), this asks for it and shows it.

local D = require "draw"
local P = {}

-- The picture's number among the player's overlays.
local ID = 7
-- A picture DDM couldn't make (not on the disk yet) is asked for again after this, seconds.
local AGAIN = 6

local made = {}    -- by place (seconds, as text): { path, w, h }, or { none = when }
local last         -- the place asked for last
local turn = 0     -- the file they belong to
local showing      -- what is shown, as text

local function clamp(v, lo, hi) return math.max(lo, math.min(hi, v)) end

-- Another file plays: none of them is its.
function P.forget()
    made, last, turn = {}, nil, turn + 1
end

-- The picture's size here: the film's shape inside a box of 208 by 130.
local function size(get, u)
    local w, h = get("dwidth", 0) or 0, get("dheight", 0) or 0
    if w < 2 or h < 2 then return nil end
    if (get("video-params/rotate", 0) or 0) % 180 == 90 then w, h = h, w end
    local k = math.min(208 * u / w, 130 * u / h)
    return math.max(16, math.floor(w * k / 2) * 2), math.max(16, math.floor(h * k / 2) * 2)
end

-- The picture for `t` (seconds), asked for when it isn't made; the nearest one meanwhile.
local function at(t, duration, w, h)
    local step = clamp(duration / 180, 2, 30)
    local n = math.floor(t / step + 0.5)
    local function key(i) return string.format("%.1f", clamp(i * step, 0, math.max(duration - 1, 0))) end
    local k = key(n)
    local m = made[k]
    if (not m or (m.none and mp.get_time() - m.none > AGAIN)) and last ~= k then
        last = k
        made[k] = nil
        mp.commandv("script-message", "ddm-peek", tostring(turn), k, tostring(w), tostring(h))
    end
    if m and m.path then return m end
    for d = 1, 3 do
        for _, i in ipairs({ n - d, n + d }) do
            local near = made[key(i)]
            if near and near.path then return near end
        end
    end
    return nil
end

-- DDM's answer: the file it is in (raw pixels), none when it can't be made now.
function P.came(for_turn, key, path, w, h)
    if tonumber(for_turn) ~= turn or not key then return false end
    if last == key then last = nil end
    if path and path ~= "" then
        made[key] = { path = path, w = tonumber(w), h = tonumber(h) }
    else
        made[key] = { none = mp.get_time() }
    end
    return true
end

-- Over the seek bar at `x`, its bottom at `y`: the picture for `t`, in its frame. Returns how high it is.
function P.render(c, S, t, duration, x, y)
    if S.mode ~= "video" or duration < 20 then return 0 end
    local u = c.u
    local w, h = size(S.get, u)
    -- A low window has no room for it above the bar.
    if not w or y - h < 40 * u then return 0 end
    local m = at(t, duration, w, h)
    if not m then return 0 end
    local px = math.floor(clamp(x - m.w / 2, 8 * u, c.W - m.w - 8 * u))
    local py = math.floor(y - m.h)
    local b = 2 * u
    D.shape(c.out, px - b, py - b, D.INK, "10", D.round(m.w + 2 * b, m.h + 2 * b, 4 * u))
    c.peek = { x = px, y = py, m = m }
    return m.h + 2 * b
end

-- What the frame just drawn shows of it (nil: none).
function P.show(p)
    local sig = p and string.format("%d,%d,%s", p.x, p.y, p.m.path) or nil
    if sig == showing then return end
    showing = sig
    if p then
        mp.command_native({ name = "overlay-add", id = ID, x = p.x, y = p.y, file = p.m.path,
            offset = 0, fmt = "bgra", w = p.m.w, h = p.m.h, stride = p.m.w * 4 })
    else
        mp.command_native({ name = "overlay-remove", id = ID })
    end
end

-- For DDM's own checks: where the picture shown is from, "" for none.
function P.shown() return showing or "" end

return P
