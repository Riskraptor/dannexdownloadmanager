//! A DASH manifest read: one period's pictures and sounds, each with its pieces (a
//! `SegmentTemplate` by number or by time, a `SegmentList`), or its one file (`BaseURL` with a
//! `SegmentBase` or nothing more). A live manifest, a protected one or one of several periods is
//! left to yt-dlp.

use roxmltree::Node;

use super::*;

/// The most pieces one format may have (a two-hour video in two-second pieces is 3,600).
const MAX_PIECES: usize = 200_000;

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children()
        .find(|c| c.is_element() && c.tag_name().name() == name)
}

fn children<'a, 'i>(n: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children()
        .filter(move |c| c.is_element() && c.tag_name().name() == name)
}

/// An ISO 8601 duration (`PT1H2M3.5S`, `P1DT2H`) in seconds.
pub(crate) fn iso_seconds(s: &str) -> Option<f64> {
    let s = s.trim().strip_prefix('P')?;
    let (days, time) = match s.split_once('T') {
        Some((d, t)) => (d, t),
        None => (s, ""),
    };
    let mut total = 0.0;
    let mut num = String::new();
    for c in days.chars() {
        match c {
            'D' => {
                total += num.parse::<f64>().ok()? * 86_400.0;
                num.clear();
            }
            'Y' | 'M' | 'W' => return None,
            _ => num.push(c),
        }
    }
    for c in time.chars() {
        let unit = match c {
            'H' => 3600.0,
            'M' => 60.0,
            'S' => 1.0,
            _ => {
                num.push(c);
                continue;
            }
        };
        total += num.parse::<f64>().ok()? * unit;
        num.clear();
    }
    num.is_empty().then_some(total)
}

/// `base` joined with each `BaseURL` from the MPD down to `nodes` (the innermost last).
fn base_of(manifest: &Url, nodes: &[Node]) -> Option<Url> {
    let mut base = manifest.clone();
    for n in nodes {
        if let Some(b) = child(*n, "BaseURL").and_then(|b| b.text()) {
            base = base.join(b.trim()).ok()?;
        }
    }
    Some(base)
}

/// A template's `$Name$` (or `$Name%05d$`) filled in.
fn fill(template: &str, id: &str, bandwidth: u64, number: u64, time: u64) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('$') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('$') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let field = &after[..end];
        let (name, format) = match field.split_once('%') {
            Some((n, f)) => (n, Some(f)),
            None => (field, None),
        };
        let number_text = |v: u64| match format
            .and_then(|f| f.strip_suffix('d'))
            .and_then(|w| w.trim_start_matches('0').parse::<usize>().ok())
        {
            Some(width) => format!("{v:0width$}"),
            None => v.to_string(),
        };
        match name {
            "" => out.push('$'),
            "RepresentationID" => out.push_str(id),
            "Number" => out.push_str(&number_text(number)),
            "Bandwidth" => out.push_str(&number_text(bandwidth)),
            "Time" => out.push_str(&number_text(time)),
            _ => {
                out.push('$');
                out.push_str(field);
                out.push('$');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// An attribute of the innermost of `nodes` that has it.
fn inherited<'a>(nodes: &[Node<'a, '_>], name: &str) -> Option<&'a str> {
    nodes.iter().rev().find_map(|n| n.attribute(name))
}

/// The element named `name` of the innermost of `nodes` that has one (a template, a list).
fn inherited_child<'a, 'i>(nodes: &[Node<'a, 'i>], name: &str) -> Option<Node<'a, 'i>> {
    nodes.iter().rev().find_map(|n| child(*n, name))
}

/// A range `a-b` as (start, length).
fn range_of(s: &str) -> Option<(u64, u64)> {
    let (a, b) = s.split_once('-')?;
    let (a, b): (u64, u64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    Some((a, b.checked_sub(a)?.checked_add(1)?))
}

fn piece(url: Url, range: Option<(u64, u64)>) -> crate::pieces::Piece {
    crate::pieces::Piece {
        url,
        range,
        key: None,
        ms: None,
    }
}

/// A representation's pieces, or its one file.
fn source_of(
    nodes: &[Node],
    base: &Url,
    id: &str,
    bandwidth: u64,
    period_secs: Option<f64>,
) -> Option<Source> {
    if let Some(t) = inherited_child(nodes, "SegmentTemplate") {
        let scale: f64 = t
            .attribute("timescale")
            .and_then(|s| s.parse().ok())
            .filter(|s: &f64| *s > 0.0)
            .unwrap_or(1.0);
        let start: u64 = t
            .attribute("startNumber")
            .and_then(|s| s.parse().ok())
            .unwrap_or(1);
        let media = t.attribute("media")?;
        let mut pieces = Vec::new();
        if let Some(init) = t.attribute("initialization") {
            pieces.push(piece(
                base.join(&fill(init, id, bandwidth, start, 0)).ok()?,
                None,
            ));
        }
        if let Some(timeline) = child(t, "SegmentTimeline") {
            let (mut time, mut number) = (0u64, start);
            let end = period_secs.map(|s| (s * scale) as u64);
            let ss: Vec<Node> = children(timeline, "S").collect();
            for (k, s) in ss.iter().enumerate() {
                if let Some(at) = s.attribute("t").and_then(|v| v.parse().ok()) {
                    time = at;
                }
                let d: u64 = s.attribute("d")?.parse().ok()?;
                if d == 0 {
                    return None;
                }
                let r: i64 = s.attribute("r").and_then(|v| v.parse().ok()).unwrap_or(0);
                // r = -1: repeated until the next S's time, or the period's end.
                let repeat = if r < 0 {
                    let until = ss
                        .get(k + 1)
                        .and_then(|n| n.attribute("t"))
                        .and_then(|v| v.parse::<u64>().ok())
                        .or(end)?;
                    until.saturating_sub(time).div_ceil(d).saturating_sub(1)
                } else {
                    r as u64
                };
                for _ in 0..=repeat {
                    pieces.push(piece(
                        base.join(&fill(media, id, bandwidth, number, time)).ok()?,
                        None,
                    ));
                    if pieces.len() > MAX_PIECES {
                        return None;
                    }
                    time += d;
                    number += 1;
                }
            }
        } else {
            let each: f64 = t.attribute("duration")?.parse().ok()?;
            let secs = period_secs?;
            if each <= 0.0 {
                return None;
            }
            let count = ((secs * scale) / each).ceil() as u64;
            if count as usize > MAX_PIECES {
                return None;
            }
            for k in 0..count {
                let number = start + k;
                let time = (k as f64 * each) as u64;
                pieces.push(piece(
                    base.join(&fill(media, id, bandwidth, number, time)).ok()?,
                    None,
                ));
            }
        }
        return (pieces.len() > usize::from(t.attribute("initialization").is_some()))
            .then_some(Source::Pieces(pieces));
    }
    if let Some(list) = inherited_child(nodes, "SegmentList") {
        let mut pieces = Vec::new();
        if let Some(init) = child(list, "Initialization") {
            let url = match init.attribute("sourceURL") {
                Some(u) => base.join(u).ok()?,
                None => base.clone(),
            };
            pieces.push(piece(url, init.attribute("range").and_then(range_of)));
        }
        for s in children(list, "SegmentURL") {
            let url = match s.attribute("media") {
                Some(u) => base.join(u).ok()?,
                None => base.clone(),
            };
            pieces.push(piece(url, s.attribute("mediaRange").and_then(range_of)));
            if pieces.len() > MAX_PIECES {
                return None;
            }
        }
        return (!pieces.is_empty()).then_some(Source::Pieces(pieces));
    }
    // A file of its own (its BaseURL, with or without a SegmentBase's index).
    Some(Source::File(base.clone()))
}

/// The DASH manifest `text`, from `at`.
pub(super) fn read(at: &Url, text: &str) -> Result<Read, Unread> {
    let doc = roxmltree::Document::parse(text).map_err(|_| Unread::NotOne)?;
    let mpd = doc.root_element();
    if mpd.tag_name().name() != "MPD" {
        return Err(Unread::NotOne);
    }
    if mpd.attribute("type") == Some("dynamic") {
        return Err(Unread::Live);
    }
    if mpd
        .descendants()
        .any(|n| n.is_element() && n.tag_name().name() == "ContentProtection")
    {
        return Err(Unread::Protected);
    }
    let periods: Vec<Node> = children(mpd, "Period").collect();
    let [period] = periods.as_slice() else {
        return Err(Unread::NotOne);
    };
    let duration = mpd
        .attribute("mediaPresentationDuration")
        .and_then(iso_seconds)
        .or_else(|| period.attribute("duration").and_then(iso_seconds))
        .filter(|d| *d > 0.0);
    let mut formats = Vec::new();
    let mut captions = captions::Found::default();
    for set in children(*period, "AdaptationSet") {
        for rep in children(set, "Representation") {
            let nodes = [mpd, *period, set, rep];
            let mime = inherited(&nodes, "mimeType")
                .unwrap_or("")
                .to_ascii_lowercase();
            let content = inherited(&nodes[..3], "contentType")
                .unwrap_or("")
                .to_ascii_lowercase();
            let codecs = inherited(&nodes, "codecs").unwrap_or("");
            let kinds = hls::codecs(codecs);
            let video =
                mime.starts_with("video/") || content == "video" || kinds.is_some_and(|k| k.0);
            let audio = !video
                && (mime.starts_with("audio/") || content == "audio" || kinds.is_some_and(|k| k.1));
            if !video && !audio {
                // Subtitles as one WebVTT file (a BaseURL of its own).
                if mime == "text/vtt"
                    && child(rep, "BaseURL").or(child(set, "BaseURL")).is_some()
                    && let Some(base) = base_of(at, &nodes)
                    && let Some(Source::File(url)) = source_of(&nodes, &base, "", 0, duration)
                {
                    let label = child(set, "Label").and_then(|l| l.text());
                    let forced = children(set, "Role")
                        .any(|r| r.attribute("value") == Some("forced-subtitle"));
                    captions.add(inherited(&nodes, "lang"), label, forced, url, false);
                }
                continue;
            }
            // A picture with its sound in the same file says so in its codecs.
            let audio = audio || (video && kinds.is_some_and(|k| k.1));
            let Some(id) = rep.attribute("id") else {
                continue;
            };
            let bandwidth: u64 = rep
                .attribute("bandwidth")
                .and_then(|b| b.parse().ok())
                .unwrap_or(0);
            let Some(base) = base_of(at, &nodes) else {
                continue;
            };
            let Some(source) = source_of(&nodes, &base, id, bandwidth, duration) else {
                continue;
            };
            let num = |name: &str| inherited(&nodes, name).and_then(|v| v.parse::<u32>().ok());
            let fps = inherited(&nodes, "frameRate").and_then(|f| match f.split_once('/') {
                Some((n, d)) => {
                    let (n, d): (f64, f64) = (n.parse().ok()?, d.parse().ok()?);
                    (d > 0.0).then(|| n / d)
                }
                None => f.parse().ok(),
            });
            let tbr = (bandwidth > 0).then(|| bandwidth as f64 / 1000.0);
            let ext = if mime.contains("webm") {
                "webm"
            } else if video {
                "mp4"
            } else {
                "m4a"
            };
            formats.push(DFormat {
                id: id_of(&format!("dash-{id}")),
                width: if video { num("width") } else { None },
                height: if video { num("height") } else { None },
                fps: if video { fps } else { None },
                tbr,
                video,
                audio,
                ext: ext.into(),
                size: estimate(duration, tbr),
                group: None,
                language: inherited(&nodes, "lang").map(str::to_owned),
                default: false,
                source,
                listed: None,
            });
        }
    }
    if !formats.iter().any(|f| f.video || f.audio) {
        return Err(Unread::NotOne);
    }
    // Worst first, as the choices take them (sounds, then pictures by height and rate).
    formats.sort_by(|a, b| {
        (a.video, a.height, a.tbr.unwrap_or(0.0))
            .partial_cmp(&(b.video, b.height, b.tbr.unwrap_or(0.0)))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    unique(&mut formats);
    Ok(Read {
        manifest: at.clone(),
        kind: Kind::Dash,
        title: title_of(at),
        duration,
        formats,
        captions: captions.done(),
    })
}
