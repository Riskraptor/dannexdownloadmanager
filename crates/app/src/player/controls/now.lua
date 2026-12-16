-- The Dannex Player's look for a song: what plays, never a black window. A song without a
-- picture of its own gets a tile with a note in the accent's colour, its title and who sings it
-- under it, and bars that move while it plays; one with its cover (album art) has the cover in the
-- window's upper part and the same words under it. A video is left as it is.

local D = require "draw"
local N = {}

local function clamp(v, lo, hi) return math.max(lo, math.min(hi, v)) end

-- "video", "art" (a song with its cover) or "song" (a song alone), from the track the player
-- shows.
function N.mode(get)
    local v = get("current-tracks/video", nil)
    if type(v) ~= "table" then
        return get("current-tracks/audio", nil) and "song" or "video"
    end
    if v.albumart or v.image then return "art" end
    return "video"
end

-- What a file's tags say (`metadata`), whatever their letter case: artist, album, title.
local function tag(get, ...)
    local m = get("metadata", {})
    if type(m) ~= "table" then return nil end
    for _, want in ipairs({ ... }) do
        for k, v in pairs(m) do
            if type(k) == "string" and k:lower() == want and v ~= "" then return tostring(v) end
        end
    end
    return nil
end

-- Room for the words under a cover: the picture is kept in the window's upper part.
local ART_MARGINS = { top = 0.06, bottom = 0.30, left = 0.08, right = 0.08 }
local margins_set = false

-- The window's room for the cover, as the mode wants it (only ever undone when it was set here).
function N.apply(mode)
    local want = mode == "art"
    if want == margins_set then return end
    margins_set = want
    for side, v in pairs(ART_MARGINS) do
        mp.set_property_number("video-margin-ratio-" .. side, want and v or 0)
    end
end

-- The title and who sings it, centred at (cx, y) below a song's tile or cover; the bars after.
local function words(c, S, cx, y, width, playing)
    local out, u, get, opts = c.out, c.u, S.get, S.opts
    local title = tag(get, "title") or get("media-title", "") or ""
    local artist = tag(get, "artist", "album_artist", "albumartist", "performer") or opts.word_unknown_artist
    local album = tag(get, "album")
    -- A single's album is often the song itself: said once.
    if album and album:lower() == title:lower() then album = nil end
    local big = clamp(26 * u, 18 * u, 34 * u)
    D.text(out, cx, y, 5, big, D.WHITE, "00", D.fit(title, big, width), true)
    local line = artist .. (album and ("  ·  " .. album) or "")
    D.text(out, cx, y + big * 1.15, 5, 16 * u, D.MUTED, "00", D.fit(line, 16 * u, width), false)
    -- The bars: moving while it plays, resting low while it waits.
    local n, bw, gap, most = 5, 5 * u, 5 * u, 22 * u
    local t = mp.get_time()
    local bx = cx - (n * bw + (n - 1) * gap) / 2
    local by = y + big * 1.15 + 26 * u
    for i = 1, n do
        local h = playing and most * (0.35 + 0.65 * math.abs(math.sin(t * (2.1 + i * 0.7) + i))) or 4 * u
        D.shape(out, bx + (i - 1) * (bw + gap), by + most - h, D.ACCENT, "00", D.round(bw, h, bw / 2))
    end
end

-- The song's view in frame `c`, above `bottom` (the bar's top while it shows). True when drawn
-- (the frame then needs drawing again soon while it plays: the bars move).
function N.render(c, S, bottom, mode)
    if mode == "video" then return false end
    local out, W, H, u, get = c.out, c.W, c.H, c.u, S.get
    local playing = not get("pause", false) and not get("idle-active", false)
    if mode == "song" then
        -- A quiet light from the top, the accent's, over the player's black: many faint layers,
        -- so it fades with no bands.
        local layers = 40
        for i = 0, layers - 1 do
            D.shape(out, 0, 0, D.ACCENT, "FC", D.rect(W, H * 0.75 * (layers - i) / layers))
        end
        local room = math.max(bottom, 200 * u)
        local tile = clamp(math.min(W, room) * 0.36, 96 * u, 300 * u)
        local block = tile + 120 * u
        local top = math.max(16 * u, (room - block) / 2)
        local x = (W - tile) / 2
        D.shape(out, x, top + 8 * u, D.SHADE, "80", D.round(tile, tile, tile * 0.14))
        D.shape(out, x, top, D.PANEL, "00", D.round(tile, tile, tile * 0.14))
        D.shape(out, x, top, D.ACCENT, "A8", D.round(tile, tile, tile * 0.14))
        D.outline(out, x, top, D.WHITE, "D0", u, D.round(tile, tile, tile * 0.14))
        local s = tile * 0.52
        D.icons.note(out, x + (tile - s) / 2, top + (tile - s) / 2, s, D.WHITE, "00")
        words(c, S, W / 2, top + tile + 34 * u, W - 64 * u, playing)
    else
        -- The cover sits in the upper part (ART_MARGINS); the words in the room left under it.
        local y = H * (1 - ART_MARGINS.bottom) + 28 * u
        if y + 70 * u > bottom then y = math.max(H * 0.55, bottom - 80 * u) end
        words(c, S, W / 2, y, W - 64 * u, playing)
    end
    return playing
end

return N
