//! Reports on GitHub: a new issue on the Crash report form (.github/ISSUE_TEMPLATE/crash.yml)
//! filled from the report, and a search for one already filed for the same problem.

use serde::Deserialize;

pub const REPO: &str = "Riskraptor/dannexdownloadmanager";

/// GitHub turns away very long addresses: the form's address is kept under this, the report cut
/// to fit (the full one goes in as the attached file).
pub const URL_BUDGET: usize = 7000;

/// The form's fields DDM fills, besides the report: (field id, value).
pub type Fields = Vec<(&'static str, String)>;

fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// A new Crash report issue: `fields` (crash.yml's ids) and as much of `report` as fits, cut at
/// a line, with a note that the rest is in the file to attach.
pub fn new_issue_url(title: &str, fields: &Fields, report: &str, cut_note: &str) -> String {
    let mut url = format!(
        "https://github.com/{REPO}/issues/new?template=crash.yml&title={}",
        enc(title)
    );
    for (k, v) in fields {
        url.push_str(&format!("&{k}={}", enc(v)));
    }
    let head = format!("{url}&report=");
    let room = URL_BUDGET.saturating_sub(head.len());
    let whole = enc(report);
    if whole.len() <= room {
        return head + &whole;
    }
    let note = format!("\n\n{cut_note}\n");
    let room = room.saturating_sub(enc(&note).len());
    head + &enc(&(cut(report, room) + &note))
}

/// A line's size in the address, with its line break.
fn size(line: &str) -> usize {
    enc(line).len() + enc("\n").len()
}

/// The lines of a report kept, and the room they take.
struct Kept {
    keep: Vec<bool>,
    used: usize,
}

impl Kept {
    /// Keeps the lines in this order while the room used stays within `room`; false when one
    /// didn't fit.
    fn take(&mut self, lines: &[&str], order: impl Iterator<Item = usize>, room: usize) -> bool {
        for i in order {
            let n = size(lines[i]);
            if self.used + n > room {
                return false;
            }
            self.used += n;
            self.keep[i] = true;
        }
        true
    }
}

/// What fits of a report in `room`, cut at lines: its head, then the stack of the thread it is
/// about from the top, its log's newest lines and the system's details, in the report's order.
/// The other threads and the modules stay in the file. The newest lines because the log's
/// first 150 lines held only the hours before a freeze (#11, #14). A report with none of those
/// parts is cut from the top.
fn cut(report: &str, room: usize) -> String {
    use crate::report::{LOG_TITLE, SYSTEM_TITLE};
    let lines: Vec<&str> = report.lines().collect();
    // Its parts, [start, end) of lines, each after the first starting at its title.
    let mut parts = Vec::new();
    let mut start = 0;
    for (i, l) in lines.iter().enumerate().skip(1) {
        if l.starts_with("-- ") && l.ends_with(" --") {
            parts.push((start, i));
            start = i;
        }
    }
    parts.push((start, lines.len()));
    let titled = |t: &str| parts.iter().skip(1).copied().find(|&(s, _)| lines[s] == t);
    let (log, system) = (titled(LOG_TITLE), titled(SYSTEM_TITLE));
    // The thread's stack (or the panic's backtrace) comes first after the head.
    let key = parts
        .get(1)
        .copied()
        .filter(|p| Some(*p) != log && Some(*p) != system);
    let all =
        |p: Option<(usize, usize)>| p.map_or(0, |(s, e)| (s..e).map(|i| size(lines[i])).sum());
    let earlier = |n: usize| format!("({n} earlier lines are in the file)");

    let mut kept = Kept {
        keep: vec![false; lines.len()],
        used: 0,
    };
    if kept.take(&lines, 0..parts[0].1, room) {
        // Half of what is left is kept for the log and the system, the rest of the stack goes.
        if let Some((s, e)) = key {
            let rest = room - kept.used;
            let reserve = (all(log) + all(system)).min(rest / 2);
            kept.take(&lines, s..e, room - reserve);
        }
        if let Some((s, e)) = log {
            let rest = room - kept.used;
            let limit = room - all(system).min(rest / 3);
            let mark = size(&earlier(e - s));
            if kept.used + size(lines[s]) + mark <= limit {
                kept.used += mark;
                kept.take(&lines, std::iter::once(s), limit);
                kept.take(&lines, (s + 1..e).rev(), limit);
            }
        }
        if let Some((s, e)) = system {
            kept.take(&lines, s..e, room);
        }
    }
    let mut out = String::new();
    for (i, l) in lines.iter().enumerate() {
        if !kept.keep[i] {
            continue;
        }
        out.push_str(l);
        out.push('\n');
        if let Some((s, e)) = log.filter(|&(s, _)| s == i) {
            let gone = (s + 1..e).filter(|&j| !kept.keep[j]).count();
            if gone > 0 {
                out.push_str(&earlier(gone));
                out.push('\n');
            }
        }
    }
    out
}

/// An issue that matches.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Found {
    pub number: u64,
    pub title: String,
    pub html_url: String,
    pub state: String,
}

#[derive(Deserialize)]
struct Search {
    items: Vec<Found>,
}

/// Where GitHub searches issues: the address [`find`] asks.
pub const SEARCH: &str = "https://api.github.com/search/issues";

/// The issue already filed for `signature` (its body holds it: the form's Signature field), open
/// ones first. None when there is none or GitHub can't be asked.
pub async fn find(http: &reqwest::Client, signature: &str) -> Option<Found> {
    let q = format!("repo:{REPO} is:issue in:body \"{signature}\"");
    let url = format!("{SEARCH}?q={}&sort=updated&per_page=5", enc(&q));
    let r = http
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "DannexDownloadManager crash reporter")
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let s: Search = serde_json::from_slice(&r.bytes().await.ok()?).ok()?;
    let mut items = s.items;
    items.sort_by_key(|i| i.state != "open");
    items.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_report_is_cut_at_a_line_within_the_budget() {
        let fields = vec![
            ("version", "0.2.3".to_owned()),
            ("kind", "freeze".to_owned()),
        ];
        let report: String = (0..2000)
            .map(|i| format!("line {i} of the report\n"))
            .collect();
        let url = new_issue_url("Freeze in x", &fields, &report, "(cut: see the file)");
        assert!(url.len() <= URL_BUDGET);
        assert!(url.contains("template=crash.yml"));
        assert!(url.contains("&version=0.2.3"));
        let report_part = url.split("&report=").nth(1).unwrap();
        let decoded: String = url::form_urlencoded::parse(format!("r={report_part}").as_bytes())
            .next()
            .unwrap()
            .1
            .into_owned();
        assert!(decoded.starts_with("line 0 of the report\n"));
        assert!(decoded.trim_end().ends_with("(cut: see the file)"));
        // Whole lines only.
        assert!(
            decoded
                .lines()
                .all(|l| l.is_empty() || l.starts_with("line ") || l.starts_with('('))
        );
    }

    fn report_part(url: &str) -> String {
        let part = url.split("&report=").nth(1).unwrap();
        url::form_urlencoded::parse(format!("r={part}").as_bytes())
            .next()
            .unwrap()
            .1
            .into_owned()
    }

    /// #14: the newest lines of the log are the freeze's, and they are kept; other threads and
    /// the modules go first.
    #[test]
    fn a_cut_report_keeps_the_stack_and_the_newest_lines_of_its_log() {
        use crate::report::{LOG_TITLE, SYSTEM_TITLE};
        let mut r = String::from(
            "---- Dannex Download Manager crash report ----\nSignature: freeze in x\n\n-- Window thread (frozen): main --\n",
        );
        for i in 0..40 {
            r += &format!(
                "  {i}: dannexdownloadmanager::app::frame::poll_{i} (D:\\build\\mdm\\crates\\app\\src\\app\\frame.rs:{i})\n"
            );
        }
        r += &format!("\n{LOG_TITLE}\n");
        for i in 0..150 {
            r += &format!(
                "2026-12-14T19:{:02}:00Z  INFO mdm_app::thing: log line {i} of the day\n",
                i % 60
            );
        }
        r += &format!("\n{SYSTEM_TITLE}\nDDM: 2.4.3 (abc)\nSystem: Windows 10 22H2\n\n");
        r += "-- Thread watchdog --\n  0: frames of another thread\n\n-- Modules --\n";
        for i in 0..300 {
            r += &format!("module{i}.dll\n");
        }
        let url = new_issue_url("Freeze in x", &vec![], &r, "(cut: see the file)");
        assert!(url.len() <= URL_BUDGET, "{}", url.len());
        let d = report_part(&url);
        let at = |t: &str| d.find(t).unwrap_or_else(|| panic!("{t:?} in {d}"));
        assert!(
            at("Signature: freeze in x") < at("  0: dannexdownloadmanager::app::frame::poll_0")
        );
        assert!(at("poll_0 ") < at(LOG_TITLE));
        assert!(at(LOG_TITLE) < at("earlier lines are in the file"));
        assert!(at("earlier lines are in the file") < at("log line 149 of the day"));
        assert!(at("log line 149 of the day") < at("System: Windows 10 22H2"));
        assert!(at("System: Windows 10 22H2") < at("(cut: see the file)"));
        assert!(!d.contains("log line 0 of the day"), "the oldest go");
        assert!(!d.contains("-- Modules --") && !d.contains("Thread watchdog"));
        // The log's kept lines are its newest, without a gap.
        let first = d.lines().find_map(|l| {
            l.split("log line ")
                .nth(1)?
                .split(' ')
                .next()?
                .parse::<usize>()
                .ok()
        });
        let n = d.matches("of the day").count();
        assert_eq!(first, Some(150 - n));
        let gone: usize = d
            .lines()
            .find_map(|l| l.strip_prefix('(')?.split(' ').next()?.parse().ok())
            .unwrap();
        assert_eq!(gone + n, 150);
    }

    #[test]
    fn a_short_report_goes_whole() {
        let url = new_issue_url("t", &vec![], "short report", "cut");
        assert!(url.ends_with("&report=short+report"));
    }
}
