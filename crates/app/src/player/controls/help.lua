-- The Dannex Player's two sheets over the picture: every key it knows (F1), and what plays, in
-- plain words: its picture, its sound, where it comes from, how it goes (I).

local D = require "draw"
local H = {}

-- The keys, by what they do ({the keys, the words}); the player's own names for the arrows are
-- drawn as arrows.
local function keys(o)
    return {
        { "Space", o.key_pause }, { "← →", o.key_seek }, { "Shift + ← →", o.key_seek_fine },
        { ". ,", o.key_frame }, { "↑ ↓", o.key_volume }, { "M", o.tip_mute }, { "F", o.tip_full },
        { "[ ]", o.tip_speed }, { "Backspace", o.key_speed_normal }, { "N  Shift + N", o.key_files },
        { "J", o.tip_subs }, { "Z  Shift + Z", o.word_sub_delay }, { "#", o.tip_audio },
        { "L", o.word_part }, { "D", o.word_find_subs }, { "S", o.word_screenshot }, { "K", o.tip_save },
        { "W", o.word_mini }, { "F8", o.tip_list }, { "I", o.word_details }, { "F1", o.word_keys },
    }
end

local function kind_of(codec)
    local names = { h264 = "H.264", hevc = "H.265", av1 = "AV1", vp9 = "VP9", vp8 = "VP8", mpeg2video = "MPEG-2",
        mpeg4 = "MPEG-4", aac = "AAC", ac3 = "Dolby Digital", eac3 = "Dolby Digital Plus", dts = "DTS",
        truehd = "Dolby TrueHD", flac = "FLAC", opus = "Opus", mp3 = "MP3", vorbis = "Vorbis" }
    local c = tostring(codec or "")
    return names[c] or c:upper()
end

local function mbits(v)
    if not v or v <= 0 then return nil end
    if v >= 1e6 then return string.format("%.1f Mbit/s", v / 1e6) end
    return string.format("%d kbit/s", math.floor(v / 1e3 + 0.5))
end

local function join(list)
    local out = {}
    for i = 1, list.n do
        if list[i] and list[i] ~= "" then out[#out + 1] = list[i] end
    end
    return table.concat(out, "  ·  ")
end

-- What plays: {what, its words}, only what is known.
local function facts(S)
    local get, o = S.get, S.opts
    local rows = {}
    local function row(what, words)
        if words and words ~= "" then rows[#rows + 1] = { what, words } end
    end
    local v, a = get("current-tracks/video", nil), get("current-tracks/audio", nil)
    local p = get("video-params", {}) or {}
    if v and not v.albumart then
        local fps = get("container-fps", nil)
        local gamma = p.gamma
        row(o.word_picture, join({ n = 4, p.w and string.format("%d × %d", p.w, p.h), kind_of(v.codec),
            fps and fps > 0 and string.format("%g fps", math.floor(fps * 100 + 0.5) / 100),
            (gamma == "pq" or gamma == "hlg") and "HDR" }))
        row(o.word_picture_rate, mbits(get("video-bitrate", nil)))
        local hw = get("hwdec-current", "no")
        row(o.word_decoded, (hw ~= "no" and hw ~= "" and hw ~= false) and o.word_by_card or o.word_by_cpu)
        local lost = (get("frame-drop-count", 0) or 0) + (get("decoder-frame-drop-count", 0) or 0)
        row(o.word_lost, tostring(lost))
    end
    if a then
        local ap = get("audio-params", {}) or {}
        local ch = ap["hr-channels"] or ap["channel-count"]
        row(o.word_sound, join({ n = 4, kind_of(a.codec), ch and tostring(ch),
            ap.samplerate and string.format("%g kHz", ap.samplerate / 1000), mbits(get("audio-bitrate", nil)) }))
    end
    local ahead = get("demuxer-cache-duration", nil)
    if ahead then row(o.word_ahead, string.format("%d s", math.floor(ahead + 0.5))) end
    return rows
end

-- The sheet open now (S.sheet: "keys", "details") in frame `c`; returns its rectangle.
function H.render(c, S)
    local out, u, o = c.out, c.u, S.opts
    local details = S.sheet == "details"
    local list = details and facts(S) or keys(o)
    local fs, rh, head, pad = 14 * u, 27 * u, 54 * u, 24 * u
    local first, second = 0, 0
    for _, r in ipairs(list) do
        first = math.max(first, D.width(r[1], fs))
        second = math.max(second, D.width(r[2], fs))
    end
    first, second = first + 22 * u, second + 8 * u
    -- Two columns when the picture is too low for one.
    local cols = 1
    if not details and head + #list * rh + pad > c.H - 24 * u then cols = 2 end
    local room = c.W - 32 * u - 2 * pad
    if cols * (first + second) + (cols - 1) * pad > room then
        second = math.max(60 * u, (room - (cols - 1) * pad) / cols - first)
    end
    local per = math.ceil(#list / cols)
    local w = cols * (first + second) + (cols - 1) * pad + 2 * pad
    local title = details and o.word_details or o.word_keys
    w = math.max(w, D.width(title, 18 * u) + 2 * pad + 60 * u)
    local h = head + per * rh + pad * 0.8
    local k = math.min(1, (c.H - 16 * u) / h)
    rh, head, h = rh * k, head * k, h * k
    fs = fs * k
    local x, y = (c.W - w) / 2, math.max(8 * u, (c.H - h) / 2)
    D.shape(out, 0, 0, D.SHADE, "80", D.rect(c.W, c.H))
    D.shape(out, x, y, D.PANEL, "08", D.round(w, h, 14 * u))
    D.text(out, x + pad, y + head / 2, 4, 18 * u * k, D.WHITE, "00", title, true)
    local bx = x + w - 48 * u
    local hot = c.over(bx, y + head / 2 - 17 * u, bx + 34 * u, y + head / 2 + 17 * u)
    if hot then D.shape(out, bx, y + head / 2 - 17 * u, D.HOVER, "00", D.circle(34 * u)) end
    D.icons.close(out, bx + 6 * u, y + head / 2 - 11 * u, 22 * u, D.WHITE, hot and "00" or "30")
    for i, r in ipairs(list) do
        local col = math.floor((i - 1) / per)
        local rx = x + pad + col * (first + second + pad)
        local ry = y + head + ((i - 1) % per) * rh + rh / 2
        D.text(out, rx, ry, 4, fs, details and D.MUTED or D.ACCENT, "00", r[1], not details)
        D.text(out, rx + first, ry, 4, fs, D.WHITE, "00", D.fit(r[2], fs, second), false)
    end
    -- A click anywhere closes it.
    c.hit("sheet", 0, 0, c.W, c.H, { act = function() S.open_sheet(nil) end })
    c.no_tip = true
    return { 0, 0, c.W, c.H }
end

return H
