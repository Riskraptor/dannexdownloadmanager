//! The candidates best first, and whether the first is clearly the one.
//!
//! Synced to this very file (found by its hash) comes first; then the language as wanted (the
//! first language before the second...); then how well it fits the video: the right episode of
//! the right series (another episode is left out), the title and year, the release's group and
//! source (subtitles timed to that release), the release's other words; then what people chose
//! (downloads, rating). Hearing-impaired, foreign-parts-only and machine-translated ones go after
//! the others.

use super::name::{release_resolution, release_source, release_words, title_likeness};
use super::{Candidate, Query};

/// Whether `c` was made for this release: the same group, or the same source and resolution.
pub fn release_match(q: &Query, c: &Candidate) -> bool {
    let words = release_words(&c.release);
    let group = q
        .name
        .group
        .as_ref()
        .is_some_and(|g| words.iter().any(|w| w.eq_ignore_ascii_case(g)));
    let source = q.name.source.is_some() && release_source(&words) == q.name.source;
    let res = q.name.resolution.is_some() && release_resolution(&words) == q.name.resolution;
    group || (source && res)
}

/// How well `c` fits `q`; None: it doesn't (another episode, a film for a series...).
fn score(q: &Query, c: &Candidate) -> Option<i32> {
    let lang_at = q.langs.iter().position(|l| *l == c.lang)?;
    let mut s: i32 = 0;
    if c.hash_match {
        s += 1000;
    }
    s += 300 - 100 * lang_at.min(3) as i32;
    // The series' episode, or a film.
    match (q.name.episode, c.episode) {
        (Some(want), Some(got)) if want != got => return None,
        (Some(_), Some(_)) => s += 60,
        // A film's subtitle for a series, an episode's for a film.
        (Some(_), None) | (None, Some(_)) if !c.hash_match => return None,
        _ => {}
    }
    // The title (a provider found by name may answer with near misses).
    if !q.name.title.is_empty() && !c.title.is_empty() && !c.hash_match {
        let like = title_likeness(&q.name.title, &c.title).max(title_likeness(
            &q.name.title,
            c.release.split(['/', ',']).next().unwrap_or_default(),
        ));
        if like < 0.34 && q.name.episode.is_none() {
            return None;
        }
        s += (like * 60.0) as i32;
    }
    match (q.name.year, c.year) {
        (Some(a), Some(b)) if a == b => s += 30,
        (Some(a), Some(b)) if a.abs_diff(b) == 1 => s += 10,
        (Some(_), Some(_)) if q.name.episode.is_none() && !c.hash_match => s -= 120,
        _ => {}
    }
    // Timed to this release.
    let words = release_words(&c.release);
    if let Some(g) = &q.name.group
        && words.iter().any(|w| w.eq_ignore_ascii_case(g))
    {
        s += 120;
    }
    match (q.name.source, release_source(&words)) {
        (Some(a), Some(b)) if a == b => s += 60,
        (Some(_), Some(_)) => s -= 25,
        _ => {}
    }
    if q.name.resolution.is_some() && release_resolution(&words) == q.name.resolution {
        s += 15;
    }
    if !q.name.words.is_empty() && !words.is_empty() {
        let common = words.iter().filter(|w| q.name.words.contains(w)).count();
        s += (40 * common / words.len().max(1)) as i32;
    }
    // What people chose.
    if let Some(d) = c.downloads {
        s += ((d as f64 + 1.0).log10() * 8.0).min(40.0) as i32;
    }
    if let Some(r) = c.rating {
        s += (r.clamp(0.0, 10.0) * 2.0) as i32;
    }
    if c.hearing_impaired {
        s -= 15;
    }
    if c.forced {
        s -= 400;
    }
    if c.machine {
        s -= 300;
    }
    Some(s)
}

/// `list` scored against `q`, best first, those that don't fit left out (one per provider and
/// id); and whether the first is clearly the one: synced to this file, or timed to this release
/// in the most wanted language found, well ahead of the next.
pub fn rank(q: &Query, list: Vec<Candidate>) -> (Vec<Candidate>, bool) {
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<Candidate> = list
        .into_iter()
        .filter(|c| seen.insert((c.provider, c.id.clone())))
        .filter_map(|mut c| {
            c.score = score(q, &c)?;
            Some(c)
        })
        .collect();
    out.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.downloads.unwrap_or(0).cmp(&a.downloads.unwrap_or(0)))
    });
    let clear = match out.as_slice() {
        [] => false,
        [first, rest @ ..] => {
            let best_lang = out
                .iter()
                .map(|c| &c.lang)
                .min_by_key(|l| q.langs.iter().position(|w| w == *l).unwrap_or(usize::MAX));
            let in_lang = Some(&first.lang) == best_lang;
            // Well ahead of the next one like it (the same language, for the hearing impaired
            // or not): the same release's other kind is another choice, not a rival.
            let ahead = rest
                .iter()
                .find(|n| {
                    n.lang == first.lang
                        && n.hearing_impaired == first.hearing_impaired
                        && !n.forced
                        && !n.machine
                })
                .is_none_or(|n| first.score - n.score >= 60);
            in_lang
                && !first.forced
                && !first.machine
                && (first.hash_match || (release_match(q, first) && ahead))
        }
    };
    (out, clear)
}
