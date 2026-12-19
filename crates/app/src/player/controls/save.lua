-- Saving what is watched without being saved (Watch now): the bar's Save button and its menu, the
-- "Not saved" mark beside the title, and the question once it has played to its end. DDM says the
-- folder it goes to (`ddm-unsaved`) and when it is saved (`ddm-saved`).

local D = require "draw"
local Z = {}

-- Asked of DDM: saved in its usual folder, or in one the person picks (above this window).
function Z.save() mp.commandv("script-message", "ddm-keep") end
function Z.save_in()
    local id = mp.get_property_number("window-id")
    mp.commandv("script-message", "ddm-keep-in", id and string.format("%d", id) or "")
end

-- The menu's rows over the Save button (menu.lua draws them).
function Z.rows(S)
    return {
        { key = "save", label = S.opts.word_save, act = Z.save },
        { key = "other", label = S.opts.word_save_in, act = Z.save_in },
    }
end

-- "Not saved" at the picture's top right, beside the title, while the bar shows. Returns how much
-- room it takes there.
function Z.mark(c, S, band)
    if not S.unsaved then return 0 end
    local u, text = c.u, S.opts.word_unsaved
    local w = D.width(text, 13 * u) + 24 * u
    local x, y = c.W - w - 20 * u, band * 0.43 - 13 * u
    D.shape(c.out, x, y, D.INK, "40", D.pill(w, 26 * u))
    D.outline(c.out, x, y, D.ACCENT, "40", u, D.pill(w, 26 * u))
    D.text(c.out, x + w / 2, y + 13 * u, 5, 13 * u, D.WHITE, "00", text, true)
    return w + 16 * u
end

-- It has played to its end and isn't saved: the question, in the picture's middle.
function Z.asks(S)
    return S.unsaved ~= nil and S.get("eof-reached", false) == true
end

-- The question drawn in frame `c`; returns its rectangle (its clicks).
function Z.render(c, S)
    local out, u, opts = c.out, c.u, S.opts
    local big, small, fs, bh, gap = 20 * u, 14 * u, 15 * u, 40 * u, 10 * u
    local list = {
        { "save", opts.word_save, Z.save, true },
        { "other", opts.word_save_in, Z.save_in },
        { "delete", opts.word_delete, function() mp.command("quit") end },
    }
    local w = math.max(D.width(opts.word_save_ask, big), D.width(opts.word_save_why, small)) + 56 * u
    local row = -gap
    for _, b in ipairs(list) do
        b.w = D.width(b[2], fs) + 36 * u
        row = row + b.w + gap
    end
    -- Side by side when they fit, else one under the other.
    local stacked = row + 48 * u > c.W - 32 * u
    if not stacked then w = math.max(w, row + 48 * u) end
    w = math.min(w, c.W - 32 * u)
    local h = 104 * u + (stacked and (bh + gap) * #list - gap or bh) + 24 * u
    local x, y = (c.W - w) / 2, math.max(8 * u, (c.H - h) / 2)
    D.shape(out, 0, 0, D.SHADE, "60", D.rect(c.W, c.H))
    D.shape(out, x, y, D.PANEL, "08", D.round(w, h, 14 * u))
    D.text(out, c.W / 2, y + 36 * u, 5, big, D.WHITE, "00", D.fit(opts.word_save_ask, big, w - 32 * u), true)
    D.text(out, c.W / 2, y + 66 * u, 5, small, D.MUTED, "00", D.fit(opts.word_save_why, small, w - 32 * u), false)
    local bx, by = (c.W - row) / 2, y + 100 * u
    for _, b in ipairs(list) do
        local bw = stacked and w - 48 * u or b.w
        if stacked then bx = x + 24 * u end
        local hot = c.over(bx, by, bx + bw, by + bh)
        if b[4] then
            D.shape(out, bx, by, D.ACCENT, hot and "00" or "18", D.round(bw, bh, 9 * u))
        else
            D.shape(out, bx, by, D.WHITE, hot and "C8" or "E0", D.round(bw, bh, 9 * u))
        end
        D.text(out, bx + bw / 2, by + bh / 2, 5, fs, b[4] and D.INK or D.WHITE, "00", D.fit(b[2], fs, bw - 12 * u), true)
        c.hit("end:" .. b[1], bx, by, bx + bw, by + bh, { act = b[3] })
        if stacked then by = by + bh + gap else bx = bx + bw + gap end
    end
    c.no_tip = true
    return { x, y, x + w, y + h }
end

return Z
