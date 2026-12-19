//! IDM-style formatting: the times a download was added or tried, sizes, speeds and time left.

/// The "Last Try Date" and "Added" columns as stored, e.g. `Oct 28 21:44:12 2026` (the list's
/// format; read back by `stamp_time`).
pub fn now_stamp() -> String {
    crate::clock::now().format(STAMP).to_string()
}

const STAMP: &str = "%b %d %H:%M:%S %Y";

/// A stored stamp as a time (local), for sorting and for `date_text`.
pub fn stamp_time(stored: &str) -> Option<chrono::NaiveDateTime> {
    chrono::NaiveDateTime::parse_from_str(stored.trim(), STAMP).ok()
}

/// A stored stamp as a number that sorts as the times do (`YYYYMMDDhhmmss`), read without
/// chrono's format parser: sorting 10,000 rows by date read each stamp at every frame, and
/// that took 5 ms a frame (MDM_FRAME_STATS). A stamp not in the list's own format goes
/// through [`stamp_time`].
pub fn stamp_key(stored: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let fast = || {
        let s = stored.trim();
        let (mon, rest) = s.split_once(' ')?;
        let month = MONTHS.iter().position(|m| *m == mon)? as i64 + 1;
        let mut parts = rest.split(' ').filter(|p| !p.is_empty());
        let day: i64 = parts.next()?.parse().ok()?;
        let mut hms = parts.next()?.split(':');
        let h: i64 = hms.next()?.parse().ok()?;
        let m: i64 = hms.next()?.parse().ok()?;
        let sec: i64 = hms.next()?.parse().ok()?;
        let year: i64 = parts.next()?.parse().ok()?;
        let ok = (1..=31).contains(&day) && h < 24 && m < 60 && sec < 61 && parts.next().is_none();
        ok.then_some(((((year * 100 + month) * 100 + day) * 100 + h) * 100 + m) * 100 + sec)
    };
    fast().or_else(|| {
        use chrono::{Datelike, Timelike};
        let t = stamp_time(stored)?;
        Some(
            ((((i64::from(t.year()) * 100 + i64::from(t.month())) * 100 + i64::from(t.day()))
                * 100
                + i64::from(t.hour()))
                * 100
                + i64::from(t.minute()))
                * 100
                + i64::from(t.second()),
        )
    })
}

/// A stored stamp as the list shows it: in the formats chosen in Options → Regional; else IDM's
/// own text in English (on the system's 12- or 24-hour clock), and the interface language's way
/// elsewhere (its order, separators, digits and clock; the system region's own when it is in
/// that language: `regional`).
pub fn date_text(stored: &str) -> String {
    let Some(t) = stamp_time(stored) else {
        return stored.to_owned();
    };
    when_text(t)
}

/// A local time as the interface writes dates and times (Options → Regional; IDM's text in
/// English, on the system's clock; the interface language's elsewhere).
pub fn when_text(t: chrono::NaiveDateTime) -> String {
    let formats = crate::regional::current();
    if english() && !formats.custom {
        return stamp_text(t, formats.clock24);
    }
    crate::i18n::ltr(&crate::regional::short_date_time(t))
}

/// IDM's text for a time, as stored (`Oct 28 21:44:12 2026`) on a 24-hour clock, and with the
/// system's 12-hour clock (#392) `Oct 28 9:44:12 PM 2026`.
pub(super) fn stamp_text(t: chrono::NaiveDateTime, clock24: bool) -> String {
    use chrono::Timelike;
    format!(
        "{} {} {}",
        t.format("%b %d"),
        crate::regional::clock_text(t.hour(), t.minute(), t.second(), clock24),
        t.format("%Y")
    )
}

/// Whether numbers are written IDM's way (English): `7.05 MB`, `13.38%`, `1 min 22 sec`.
/// Every other language writes them as its region does (digits, decimal mark, unit names; D-019).
fn english() -> bool {
    crate::i18n::code() == "en"
}

/// `13.38%` (IDM), or the interface language's percentage (`13,38 %`).
pub fn percent(ratio: f64) -> String {
    crate::i18n::percent(ratio, 2)
}

/// `{n} MB`-style unit text in the interface language (catalog context `unit`).
fn unit(n: f64, decimals: usize, template: &str) -> String {
    crate::i18n::i18n().measure(crate::i18n::lang(), n, decimals, template)
}

/// `7.05 MB`, `412.20 KB`, `1.97 GB` — IDM shows two decimals.
pub fn size(b: u64) -> String {
    let (v, at) = in_unit(b);
    if !english() {
        return match at {
            3 => unit(v, 2, "{n} GB"),
            2 => unit(v, 2, "{n} MB"),
            1 => unit(v, 2, "{n} KB"),
            _ => crate::i18n::tn(b, "{n} byte", "{n} bytes"),
        };
    }
    match at {
        3 => format!("{v:.2} GB"),          // not translated: English path
        2 => format!("{v:.2} MB"),          // not translated: English path
        1 => format!("{v:.2} KB"),          // not translated: English path
        _ if b == 1 => "1 Byte".to_owned(), // not translated: English path
        _ => format!("{b} Bytes"),          // not translated: English path
    }
}

/// `b` in the largest unit it fills once rounded to two decimals, and which (0 bytes, 1 KB, 2 MB,
/// 3 GB): a byte less than a megabyte is 1.00 MB, never 1024.00 KB.
fn in_unit(b: u64) -> (f64, usize) {
    let (mut v, mut at) = (b as f64, 0);
    while at < 3 && (v * 100.0).round() / 100.0 >= 1024.0 {
        v /= 1024.0;
        at += 1;
    }
    (v, at)
}

/// A size text (`size`, `size3`, `dialogs::dialog_size`) written as an estimate when `approx`:
/// `~1.20 GB`. A video's quality is often sized from its bitrate and length (#2), and the
/// browser's menu writes those the same way.
pub fn approx_size(text: String, approx: bool) -> String {
    if approx {
        crate::i18n::fmt(
            // i18n: a size that is only an estimate (a video sized from its bitrate and length, before it downloads), e.g. "~1.20 GB"; {size} is the size with its unit
            crate::i18n::t("~{size}"),
            &[("size", &text)],
        )
    } else {
        text
    }
}

/// `200.000 MB` — the progress dialog uses three decimals (and KB below a kilobyte).
pub fn size3(b: u64) -> String {
    let v = b as f64;
    let k = 1024.0;
    if !english() {
        return if v >= k * k * k {
            unit(v / (k * k * k), 3, "{n} GB")
        } else if v >= k * k {
            unit(v / (k * k), 3, "{n} MB")
        } else {
            unit(v / k, 3, "{n} KB")
        };
    }
    if v >= k * k * k {
        format!("{:.3} GB", v / (k * k * k)) // not translated: English path
    } else if v >= k * k {
        format!("{:.3} MB", v / (k * k)) // not translated: English path
    } else {
        format!("{:.3} KB", v / k) // not translated: English path
    }
}

/// `bytes` a second in bits, as internet plans count them (a thousand to the next unit), with
/// the unit's text and at most `decimals` decimals.
fn in_bits(bytes: f64, decimals: usize) -> (f64, usize, &'static str) {
    let bits = bytes * 8.0;
    if bits >= 999_500_000.0 {
        (bits / 1e9, decimals.max(1), "{n} Gbit/s")
    } else if bits >= 999_500.0 {
        (bits / 1e6, decimals, "{n} Mbit/s")
    } else {
        (bits / 1e3, 0, "{n} kbit/s")
    }
}

/// A speed in bits a second when Options → Regional says so (every writer of speeds asks here
/// first).
pub fn rate_bits(bps: f64, decimals: usize) -> Option<String> {
    crate::regional::speed_bits().then(|| {
        let (n, decimals, template) = in_bits(bps, decimals);
        if english() {
            template.replace("{n}", &format!("{n:.decimals$}")) // not translated: English path
        } else {
            unit(n, decimals, template)
        }
    })
}

/// What holds the speed back, after it: `2 downloading, 1.95 MB/sec (limit: 2 MB/sec)`. `all`:
/// the limit of all downloads together, `each`: each one's, in bytes a second.
pub fn with_limit(speed: String, all: Option<u64>, each: Option<u64>) -> String {
    let (template, limit) = match (all, each) {
        // i18n: status strip and tray tip: the speed now, and the Speed Limiter's limit for all downloads together; {speed} = "2 downloading, 1.95 MB/sec", {limit} = "2 MB/sec"
        (Some(all), _) => (crate::i18n::t("{speed} (limit: {limit})"), all),
        // i18n: status strip and tray tip: the speed now, and the Speed Limiter's limit for each download; {speed} = "2 downloading, 1.95 MB/sec", {limit} = "2 MB/sec"
        (None, Some(each)) => (crate::i18n::t("{speed} (limit for each: {limit})"), each),
        (None, None) => return speed,
    };
    let limit = crate::speedgraph::rate_short(limit as f64);
    crate::i18n::fmt(template, &[("speed", &speed), ("limit", &limit)])
}

/// A speed in a narrow column (a torrent's peers): `1.2 MB/s`, `512 KB/s`.
pub fn rate_short(bps: f64) -> String {
    if let Some(bits) = rate_bits(bps, 1) {
        return bits;
    }
    let k = 1024.0;
    let (n, decimals, template) = if bps >= k * k {
        (bps / (k * k), 1, "{n} MB/s")
    } else {
        (bps / k, 0, "{n} KB/s")
    };
    if english() {
        return template.replace("{n}", &format!("{n:.decimals$}"));
    }
    unit(n, decimals, template)
}

/// `11.623 MB/sec`, `512.000 KB/sec` (IDM's progress dialog uses three decimals).
pub fn rate(bps: f64) -> String {
    if let Some(bits) = rate_bits(bps, 2) {
        return bits;
    }
    if !english() {
        return if bps >= 1024.0 * 1024.0 {
            unit(bps / (1024.0 * 1024.0), 3, "{n} MB/sec")
        } else {
            unit(bps / 1024.0, 3, "{n} KB/sec")
        };
    }
    if bps >= 1024.0 * 1024.0 {
        format!("{:.3} MB/sec", bps / (1024.0 * 1024.0)) // not translated: English path
    } else {
        format!("{:.3} KB/sec", bps / 1024.0) // not translated: English path
    }
}

/// `14 sec`, `1 min 22 sec`, `2 hour(s) 5 min`.
pub fn time(secs: f64) -> String {
    let s = secs.round() as u64;
    if !english() {
        let n = crate::i18n::integer;
        let (h, m, sec) = (n(s / 3600), n((s % 3600) / 60), n(s % 60));
        let t = crate::i18n::t;
        return match s {
            0..60 => crate::i18n::fmt(t("{s} sec"), &[("s", &sec)]),
            60..3600 => crate::i18n::fmt(t("{m} min {s} sec"), &[("m", &m), ("s", &sec)]),
            _ => crate::i18n::fmt(t("{h} hour(s) {m} min"), &[("h", &h), ("m", &m)]),
        };
    }
    match s {
        0..60 => format!("{s} sec"), // not translated: English path
        60..3600 => format!("{} min {} sec", s / 60, s % 60), // not translated: English path
        _ => format!("{} hour(s) {} min", s / 3600, (s % 3600) / 60), // not translated: English path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_rounded_before_its_unit_is_chosen() {
        assert_eq!(in_unit(1023), (1023.0, 0));
        assert_eq!(in_unit(1024), (1.0, 1));
        assert_eq!(size((1 << 20) - 1), "1.00 MB");
        assert_eq!(size((1 << 30) - 1), "1.00 GB");
        assert_eq!(size(1023 << 10), "1023.00 KB");
        assert_eq!(size(1), "1 Byte");
        assert_eq!(size(0), "0 Bytes");
    }

    #[test]
    fn bits_are_counted_as_internet_plans_do() {
        assert_eq!(in_bits(12_500_000.0, 2), (100.0, 2, "{n} Mbit/s"));
        assert_eq!(in_bits(64_000.0, 2), (512.0, 0, "{n} kbit/s"));
        assert_eq!(in_bits(125_000_000.0, 0), (1.0, 1, "{n} Gbit/s"));
        // Never "1000 kbit/s".
        assert_eq!(in_bits(124_990.0, 1).2, "{n} Mbit/s");
        assert_eq!(in_bits(0.0, 2), (0.0, 0, "{n} kbit/s"));
    }

    #[test]
    fn the_limit_is_said_after_the_speed() {
        let speed = || "1.950 MB/sec".to_owned();
        let mb = Some(2 * 1024 * 1024);
        let kb = Some(512 * 1024);
        assert_eq!(with_limit(speed(), None, None), "1.950 MB/sec");
        assert_eq!(
            with_limit(speed(), mb, kb),
            "1.950 MB/sec (limit: 2 MB/sec)"
        );
        assert_eq!(
            with_limit(speed(), None, kb),
            "1.950 MB/sec (limit for each: 512 KB/sec)"
        );
    }
}
