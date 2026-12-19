-- The Dannex Player's playlist: a panel at the right with every file it plays (a series' episodes,
-- an album's tracks, a folder's files), what plays now marked. A file clicked plays; on hover each
-- moves up or down or leaves the list; Add files... adds more (DDM asks which); the wheel scrolls.

local D = require "draw"
local P = {}

local function clamp(v, lo, hi) return math.max(lo, math.min(hi, v)) end

-- A file's name from what the player was given: a path, or an address on DDM's server.
function P.name(entry)
    if entry.title and entry.title ~= "" then return entry.title end
    local f = tostring(entry.filename or "")
    f = f:gsub("[?#].*$", "")
    f = f:match("([^/\\]+)[/\\]*$") or f
    f = f:gsub("%%(%x%x)", function(h) return string.char(tonumber(h, 16)) end)
    return f
end

-- The panel down to `bottom` (the bar's top while it shows). Returns its rectangle.
function P.render(c, S, bottom)
    local out, u, W, opts, get = c.out, c.u, c.W, S.opts, S.get
    local w = clamp(W * 0.34, 300 * u, 440 * u)
    if w > W - 40 * u then w = W end
    local x, y, h = W - w, 0, bottom
    D.shape(out, x, y, D.PANEL, "04", D.rect(w, h))
    D.shape(out, x, y, D.WHITE, "E8", D.rect(u, h))
    c.hit("panel", x, y, x + w, y + h, {})

    local list = get("playlist", {})
    local n = #list
    local head, foot, rh = 60 * u, 60 * u, 48 * u
    -- The header: its name, how many, close.
    D.text(out, x + 22 * u, head / 2, 4, 18 * u, D.WHITE, "00", opts.tip_list, true)
    local tw = D.width(opts.tip_list, 18 * u)
    D.text(out, x + 30 * u + tw, head / 2 + u, 4, 14 * u, D.MUTED, "00", tostring(n), false)
    do
        local bx = x + w - 48 * u
        local hot = c.over(bx, head / 2 - 18 * u, bx + 36 * u, head / 2 + 18 * u)
        if hot then D.shape(out, bx, head / 2 - 18 * u, D.HOVER, "00", D.circle(36 * u)) end
        D.icons.close(out, bx + 7 * u, head / 2 - 11 * u, 22 * u, D.WHITE, hot and "00" or "30")
        c.hit("panel-close", bx, head / 2 - 18 * u, bx + 36 * u, head / 2 + 18 * u,
            { act = function() S.toggle_panel(false) end })
    end
    D.shape(out, x + 16 * u, head - u, D.WHITE, "E0", D.rect(w - 32 * u, u))

    -- The files.
    local top, last = head + 6 * u, h - foot - 6 * u
    local fit = math.max(1, math.floor((last - top) / rh))
    S.panel_fit = fit
    S.panel_scroll = clamp(S.panel_scroll or 0, 0, math.max(0, n - fit))
    local playing = get("playlist-playing-pos", -1) or -1
    if playing < 0 then playing = get("playlist-pos", -1) or -1 end
    for i = S.panel_scroll + 1, math.min(n, S.panel_scroll + fit) do
        local e = list[i]
        local ry = top + (i - 1 - S.panel_scroll) * rh
        local now = (i - 1) == playing
        local hot = c.over(x + 6 * u, ry, x + w - 6 * u, ry + rh)
        if now then
            D.shape(out, x + 8 * u, ry + 3 * u, D.ACCENT, "D8", D.round(w - 16 * u, rh - 6 * u, 10 * u))
            D.shape(out, x + 8 * u, ry + 10 * u, D.ACCENT, "00", D.round(4 * u, rh - 20 * u, 2 * u))
        elseif hot then
            D.shape(out, x + 8 * u, ry + 3 * u, D.HOVER, "00", D.round(w - 16 * u, rh - 6 * u, 10 * u))
        end
        if now then
            D.icons.playing(out, x + 22 * u, ry + rh / 2 - 9 * u, 18 * u, D.ACCENT, "00")
        else
            D.text(out, x + 31 * u, ry + rh / 2, 5, 13 * u, D.MUTED, "00", tostring(i), false)
        end
        local buttons = hot and 3 or 0
        local room = w - 64 * u - buttons * 32 * u - 12 * u
        D.text(out, x + 52 * u, ry + rh / 2, 4, 15 * u, now and D.ACCENT or D.WHITE, "00",
            D.fit(P.name(e), 15 * u, room), now)
        local index = i - 1
        c.hit("row:" .. i, x + 6 * u, ry, x + w - 6 * u, ry + rh,
            { act = function() mp.commandv("playlist-play-index", tostring(index)) end })
        if hot then
            local bx = x + w - 14 * u - 3 * 32 * u
            local function small(id, icon, tip, ok, act)
                local over = c.over(bx, ry + rh / 2 - 15 * u, bx + 30 * u, ry + rh / 2 + 15 * u)
                if over and ok then D.shape(out, bx, ry + rh / 2 - 15 * u, D.WHITE, "D0", D.circle(30 * u)) end
                D.icons[icon](out, bx + 5 * u, ry + rh / 2 - 10 * u, 20 * u, D.WHITE, ok and (over and "00" or "40") or "B0")
                if over then c.tip_at(bx + 15 * u, tip, ry - 6 * u) end
                c.hit(id .. ":" .. i, bx, ry + rh / 2 - 15 * u, bx + 30 * u, ry + rh / 2 + 15 * u,
                    { act = ok and act or nil })
                bx = bx + 32 * u
            end
            small("up", "up", opts.word_move_up, i > 1,
                function() mp.commandv("playlist-move", tostring(index), tostring(index - 1)) end)
            small("down", "down", opts.word_move_down, i < n,
                function() mp.commandv("playlist-move", tostring(index), tostring(index + 2)) end)
            small("remove", "remove", opts.word_remove, true,
                function() mp.commandv("playlist-remove", tostring(index)) end)
        end
    end
    if n > fit then
        -- Where the list is scrolled to.
        local th = (last - top) * fit / n
        local ty = top + (last - top - th) * S.panel_scroll / math.max(1, n - fit)
        D.shape(out, x + w - 6 * u, ty, D.WHITE, "B0", D.round(3 * u, th, 1.5 * u))
    end

    -- Add files...
    D.shape(out, x + 16 * u, h - foot, D.WHITE, "E0", D.rect(w - 32 * u, u))
    do
        local label = opts.word_add_files
        local bw = D.width(label, 15 * u) + 56 * u
        local bx, by = x + 16 * u, h - foot / 2 - 18 * u
        local hot = c.over(bx, by, bx + bw, by + 36 * u)
        D.shape(out, bx, by, hot and D.HOVER or D.PANEL, "00", D.round(bw, 36 * u, 18 * u))
        D.outline(out, bx, by, D.WHITE, hot and "80" or "C0", u, D.round(bw, 36 * u, 18 * u))
        D.icons.add(out, bx + 12 * u, by + 7 * u, 22 * u, D.WHITE, "00")
        D.text(out, bx + 40 * u, by + 18 * u, 4, 15 * u, D.WHITE, "00", label, false)
        c.hit("add-files", bx, by, bx + bw, by + 36 * u,
            -- With the window's id: DDM's picker opens above the player, never behind it.
            { act = function()
                local id = mp.get_property_number("window-id")
                mp.commandv("script-message", "ddm-add-files", id and string.format("%d", id) or "")
            end })
    end
    return { x, y, x + w, y + h }
end

-- Scrolled by `d` rows (the wheel over the panel).
function P.scroll(S, d)
    S.panel_scroll = math.max(0, (S.panel_scroll or 0) + d)
end

-- Opened: what plays now in sight.
function P.reveal(S)
    local playing = S.get("playlist-pos", 0) or 0
    local fit = S.panel_fit or 8
    S.panel_scroll = math.max(0, playing - math.floor(fit / 2))
end

return P
