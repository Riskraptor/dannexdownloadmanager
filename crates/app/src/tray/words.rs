//! What the icon says: its tip (each running download, within Windows' 127 characters) and its
//! menu's names and Speed Limiter speeds.

/// The longest download name in the tray menu, in characters (the rest ends in "…").
pub(super) const MENU_NAME_MAX: usize = 48;

/// The speeds the menu's Speed Limiter offers, KBytes/sec for one file.
pub const LIMITER_PRESETS: [u64; 7] = [128, 256, 512, 1024, 2048, 5120, 10240];

/// A preset's label: `512 KB/sec`, `2 MB/sec`, in the interface language.
pub(super) fn preset_label(kb: u64) -> String {
    let (n, unit) = if kb >= 1024 && kb.is_multiple_of(1024) {
        (kb / 1024, "{n} MB/sec")
    } else {
        (kb, "{n} KB/sec")
    };
    // The language's own units, as the list writes speeds (`model::rate`).
    crate::i18n::i18n().measure(crate::i18n::lang(), n as f64, 0, unit)
}

/// Windows' longest tip, in UTF-16 units (128 with the end mark).
pub(super) const TIP_MAX: usize = 127;

/// A running download as the tip shows it.
pub struct TipRow {
    pub name: String,
    /// Its part done (None: no size known), and its speed in bytes a second.
    pub done: Option<f64>,
    pub rate: f64,
}

/// A speed as short as the tip needs it: `4.2 MB/sec`, `980 KB/sec`, in the language's units.
fn short_rate(bps: f64) -> String {
    if let Some(bits) = crate::model::rate_bits(bps, 1) {
        return bits;
    }
    let (n, decimals, unit) = if bps >= 1024.0 * 1024.0 {
        (bps / (1024.0 * 1024.0), 1, "{n} MB/sec")
    } else {
        (bps / 1024.0, 0, "{n} KB/sec")
    };
    crate::i18n::i18n().measure(crate::i18n::lang(), n, decimals, unit)
}

/// The tip: the app's name while nothing runs; else DDM's short name with how many run and how
/// fast together, then each, with its part done and speed (`45% movie.mkv, 2.1 MB/sec`), its
/// name shortened so that as many as Windows' tip holds show, the rest counted ("+3 more").
/// Over `networks` internet connections at once, that too (under two: nothing to say). `limits`:
/// the Speed Limiter's, of all together and of each, said after the speed.
pub fn tip_text(
    title: &str,
    rows: &[TipRow],
    networks: usize,
    limits: (Option<u64>, Option<u64>),
) -> String {
    if rows.is_empty() {
        return title.to_owned();
    }
    let len = |s: &str| s.encode_utf16().count();
    let total: f64 = rows.iter().map(|r| r.rate).sum();
    let mut speed = crate::i18n::fmt(
        crate::i18n::t("{count}, {speed}"),
        &[
            (
                "count",
                &crate::i18n::tn(rows.len() as u64, "{n} downloading", "{n} downloading"),
            ),
            ("speed", &short_rate(total)),
        ],
    );
    if networks > 1 {
        speed = crate::networks::over_text(&speed, networks);
    }
    let speed = crate::model::with_limit(speed, limits.0, limits.1);
    let mut tip = format!("DDM: {speed}");
    for (k, row) in rows.iter().enumerate() {
        let left = rows.len() - k - 1;
        // Room for "+n more" when rows stay behind.
        let more = if left > 0 {
            let s = crate::i18n::tn(left as u64, "+{n} more", "+{n} more");
            len(&s) + 1
        } else {
            0
        };
        let done = row
            .done
            .map(|f| format!("{} ", crate::i18n::percent(f, 0)))
            .unwrap_or_default();
        let speed = short_rate(row.rate);
        let fixed = len(&done) + len(&speed) + 3;
        let room = TIP_MAX.saturating_sub(len(&tip) + fixed + more);
        // A name shorter than 10 characters says too little: the rest are counted instead.
        if room < 10 {
            let rest = rows.len() - k;
            let s = crate::i18n::tn(rest as u64, "+{n} more", "+{n} more");
            if len(&tip) + 1 + len(&s) <= TIP_MAX {
                tip.push('\n');
                tip.push_str(&s);
            }
            return tip;
        }
        let name = shorten(&row.name, room.min(26));
        tip.push('\n');
        tip.push_str(&format!("{done}{name}, {speed}"));
    }
    tip
}

/// `s` at most `max` characters, the rest "…" (in UTF-16 units, as Windows counts).
fn shorten(s: &str, max: usize) -> String {
    if s.encode_utf16().count() <= max {
        return s.to_owned();
    }
    let mut out = String::new();
    for c in s.chars() {
        if out.encode_utf16().count() + c.len_utf16() + 1 > max {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}

/// A download's name as the tray menu shows it: at most MENU_NAME_MAX characters, the rest "…";
/// "&" doubled, which menus would read as a shortcut mark.
pub(super) fn short(name: &str) -> String {
    let mut s: String = name.chars().take(MENU_NAME_MAX).collect();
    if name.chars().count() > MENU_NAME_MAX {
        s.push('…');
    }
    s.replace('&', "&&")
}
