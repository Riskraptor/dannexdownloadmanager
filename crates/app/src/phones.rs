//! What the app says about files between the paired phones and this computer, one moment at a
//! time, so nothing ever looks stuck: each stage of a file coming in (waiting for the phone to
//! start, receiving with how far, how fast, how long left and how it comes, stalled and why that
//! is likely and what to do, checking, saved), each stage of one going out (waiting for the
//! phone, sending, delivered, saved on the phone), whether a phone is here or away, and when to
//! ask before taking a file (very large, or a nearly full drive). The windows and the Phones view
//! show these (app/phone_transfers.rs, app/phones_view.rs, dialogs/phone_file.rs).

use mdm_remote::receiving::{Stage, UploadView, Via};
use mdm_remote::sent::Going;

use crate::model as format;

/// A file this large is asked about first (Options → Remote → Files and reach).
pub const BIG: u64 = 4 << 30;
/// A file that would leave less than this free on its drive is asked about first.
pub const KEEP_FREE: u64 = 2 << 30;

/// Whether to ask before taking a file of `size` bytes into a folder with `free` bytes free:
/// `large` or `nearly-full` (as `UploadPlace.confirm` says it), or None.
pub fn confirm_for(size: u64, free: Option<u64>) -> Option<&'static str> {
    if free.is_some_and(|f| f.saturating_sub(size) < KEEP_FREE) {
        Some("nearly-full")
    } else if size >= BIG {
        Some("large")
    } else {
        None
    }
}

/// How a phone's bytes come: "over the local network", "directly over the internet", "through
/// a relay".
pub fn via_text(v: Via) -> &'static str {
    match v {
        // i18n: how a file comes from a phone: the phone and the computer are on the same network (Wi-Fi or cable)
        Via::Local => crate::i18n::t("over the local network"),
        // i18n: how a file comes from a phone away from home: straight between the two over the internet, no relay
        Via::Direct => crate::i18n::t("directly over the internet"),
        // i18n: how a file comes from a phone away from home: through a relay server that only passes encrypted data along
        Via::Relay => crate::i18n::t("through a relay"),
    }
}

/// The folder a path is in, its name only ("Downloads").
pub fn folder_name(path: &std::path::Path) -> String {
    path.parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The headline of a file coming from a phone, as its stage says: "Waiting for Pixel to start",
/// "Receiving from Pixel", "No bytes from Pixel for 40 sec", "Checking...", "Saved in Video".
pub fn headline(v: &UploadView) -> String {
    let device = crate::i18n::isolate(&v.device_name);
    let d = [("device", device.as_str())];
    match v.stage {
        Stage::Asking => crate::i18n::fmt(
            // i18n: a file from a phone: DDM asks the person whether to take it (a very large file, a nearly full drive); {device} = the phone's name
            crate::i18n::t("Asking whether to take it from {device}"),
            &d,
        ),
        Stage::Waiting => crate::i18n::fmt(
            // i18n: a file from a phone: it was announced but its first bytes haven't come yet; {device} = the phone's name
            crate::i18n::t("Waiting for {device} to start"),
            &d,
        ),
        Stage::Receiving => crate::i18n::fmt(
            // i18n: a file from a phone: its bytes are coming; {device} = the phone's name
            crate::i18n::t("Receiving from {device}"),
            &d,
        ),
        Stage::Stalled(quiet) => crate::i18n::fmt(
            // i18n: a file from a phone: nothing came for a while; {device} = the phone's name, {time} = how long ("40 sec", "2 min 5 sec")
            crate::i18n::t("No bytes from {device} for {time}"),
            &[
                ("device", device.as_str()),
                ("time", &format::time(quiet.as_secs() as f64)),
            ],
        ),
        // i18n: a file from a phone: every byte came; its checksum is being checked before it takes its name
        Stage::Checking => crate::i18n::t("Checking...").to_owned(),
        Stage::Saved => crate::i18n::fmt(
            // i18n: a file from a phone is saved; {folder} = the name of the folder it is in
            crate::i18n::t("Saved in {folder}"),
            &[("folder", &crate::i18n::isolate(&folder_name(&v.dest)))],
        ),
        Stage::Mismatch => crate::i18n::fmt(
            // i18n: a file from a phone came damaged (its checksum differs from the phone's): what came was dropped and the phone sends it again; {device} = the phone's name
            crate::i18n::t("It came damaged: {device} sends it again"),
            &d,
        ),
    }
}

/// The figures of a file coming in: "45.00% · 1.20 MB of 2.67 MB · 2.1 MB/s · 12 sec left ·
/// over the local network" (what is known of them).
pub fn details(v: &UploadView) -> String {
    let mut parts = Vec::new();
    if v.size > 0 && v.stage != Stage::Saved {
        parts.push(format::percent(v.have as f64 / v.size as f64));
    }
    parts.push(if v.stage == Stage::Saved {
        format::size(v.size)
    } else {
        crate::i18n::fmt(
            // i18n: how much of a file came; {done} and {size} are sizes ("1.20 MB of 7.50 MB")
            crate::i18n::t("{done} of {size}"),
            &[
                ("done", &format::size(v.have)),
                ("size", &format::size(v.size)),
            ],
        )
    });
    if v.rate > 0 {
        parts.push(format::rate_short(v.rate as f64));
    }
    if let Some(left) = v.left {
        parts.push(crate::i18n::fmt(
            // i18n: how long a file from a phone still takes at its speed; {time} = "12 sec", "1 min 22 sec"
            crate::i18n::t("{time} left"),
            &[("time", &format::time(left as f64))],
        ));
    }
    if let Some(via) = v.via {
        parts.push(via_text(via).to_owned());
    }
    if v.verified {
        // i18n: a file from a phone was checked against the phone's own checksum: it is the same file
        parts.push(crate::i18n::t("checked").to_owned());
    }
    parts.join(" \u{b7} ")
}

/// Why a file from a phone stalled and what to do, when it has: what is likely (the phone's
/// screen off, DDM asleep on it, another network, out of range), what to do, and that it goes on
/// by itself (what came is kept).
pub fn stalled_why(v: &UploadView) -> Option<String> {
    let Stage::Stalled(_) = v.stage else {
        return None;
    };
    let device = crate::i18n::isolate(&v.device_name);
    let d = [("device", device.as_str())];
    let likely = match v.via {
        Some(Via::Direct | Via::Relay) => crate::i18n::fmt(
            // i18n: why a file from a phone away from home stalled; {device} = the phone's name
            crate::i18n::t(
                "{device} may have lost its connection or changed network (Wi-Fi to mobile data), or DDM is asleep on it.",
            ),
            &d,
        ),
        _ => crate::i18n::fmt(
            // i18n: why a file from a phone on the same network stalled; {device} = the phone's name
            crate::i18n::t(
                "{device}'s screen may be off or DDM asleep on it, or it left the Wi-Fi or is out of range.",
            ),
            &d,
        ),
    };
    let started = if v.have == 0 {
        crate::i18n::fmt(
            // i18n: a file from a phone stalled before its first byte; {device} = the phone's name
            crate::i18n::t("{device} hasn't started sending yet."),
            &d,
        ) + " "
    } else {
        String::new()
    };
    Some(format!(
        "{started}{likely} {} {}",
        // i18n: what to do when a file from a phone stalled
        crate::i18n::t("Open DDM on the phone and keep it open until the file is in."),
        // i18n: a stalled file from a phone: nothing needs doing on the computer; what came is kept
        crate::i18n::t("It goes on by itself when the phone is back: nothing is lost."),
    ))
}

/// How a file sent to a phone is going: "Waiting for Pixel", "Sending, 45%", "Delivered",
/// "Saved on the phone".
pub fn send_stage(g: &Going, device: &str) -> String {
    match g {
        Going::Waiting => crate::i18n::fmt(
            // i18n: a file sent to a phone waits for it (it is away, or DDM is closed on it); {device} = the phone's name
            crate::i18n::t("Waiting for {device}"),
            &[("device", &crate::i18n::isolate(device))],
        ),
        Going::Sending(done, size) => crate::i18n::fmt(
            // i18n: a file is being sent to a phone; {percent} = how far ("45.00%")
            crate::i18n::t("Sending, {percent}"),
            &[(
                "percent",
                &format::percent(*done as f64 / (*size).max(1) as f64),
            )],
        ),
        // i18n: a file sent to a phone: every byte went; the phone hasn't said it saved it yet
        Going::Delivered => crate::i18n::t("Delivered").to_owned(),
        // i18n: a file sent to a phone: the phone said it saved it
        Going::Received => crate::i18n::t("Saved on the phone").to_owned(),
    }
}

/// A phone's presence: "here" while its app listens or it was seen lately, else "away since
/// <time>".
pub fn presence_text(p: &mdm_remote::transfers::Presence, now: i64) -> String {
    if p.here(now) {
        // i18n: a paired phone is reachable now (DDM is open on it): it takes what is sent at once
        return crate::i18n::t("here").to_owned();
    }
    crate::i18n::fmt(
        // i18n: a paired phone isn't reachable; {time} = when it was last seen (a date and time)
        crate::i18n::t("away since {time}"),
        &[("time", &seen_text(p.seen))],
    )
}

/// When a phone was last seen (Unix seconds), as the interface writes dates and times.
pub fn seen_text(seen: i64) -> String {
    chrono::DateTime::from_timestamp(seen, 0)
        .map(|t| format::when_text(t.with_timezone(&chrono::Local).naive_local()))
        .unwrap_or_default()
}

/// What a question about a file says: "Pixel wants to send you movie.mkv (9.00 GB)." and why it
/// is asked.
pub fn ask_text(a: &mdm_remote::asks::Ask) -> (String, String) {
    let first = crate::i18n::fmt(
        // i18n: DDM asks before taking a file from a phone; {device} = the phone's name, {file} = its name, {size} = its size
        crate::i18n::t("{device} wants to send you {file} ({size})."),
        &[
            ("device", &crate::i18n::isolate(&a.device_name)),
            ("file", &crate::i18n::isolate(&a.name)),
            ("size", &format::size(a.size)),
        ],
    );
    let why = match a.why {
        mdm_remote::asks::Why::NearlyFull => crate::i18n::fmt(
            // i18n: why DDM asks before taking a file from a phone: its drive would be nearly full; {folder} = the folder it would go to, {free} = the space left after it
            crate::i18n::t("It would leave {free} free on the drive of {folder}."),
            &[
                ("folder", &crate::i18n::isolate(&a.into)),
                (
                    "free",
                    &format::size(a.free.unwrap_or(0).saturating_sub(a.size)),
                ),
            ],
        ),
        mdm_remote::asks::Why::Large => crate::i18n::fmt(
            // i18n: why DDM asks before taking a file from a phone: it is very large; {folder} = the folder it would go to
            crate::i18n::t("It is a very large file. It goes to {folder}."),
            &[("folder", &crate::i18n::isolate(&a.into))],
        ),
    };
    (first, why)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn view(stage: Stage) -> UploadView {
        UploadView {
            id: "u".into(),
            device: "d".into(),
            device_name: "Pixel".into(),
            name: "clip.mp4".into(),
            folder: None,
            batch: None,
            batch_files: None,
            size: 2 << 20,
            have: 1 << 20,
            rate: 0,
            left: None,
            via: None,
            stage,
            dest: std::path::PathBuf::from("/d/Video/clip.mp4"),
            at: 0,
            sha256: None,
            verified: false,
        }
    }

    /// Every moment of a file coming in has its words.
    #[test]
    fn each_moment_is_said() {
        let s = |st| headline(&view(st));
        assert!(s(Stage::Waiting).contains("Waiting for") && s(Stage::Waiting).contains("Pixel"));
        assert!(s(Stage::Receiving).starts_with("Receiving from"));
        assert!(s(Stage::Stalled(Duration::from_secs(40))).contains("40 sec"));
        assert_eq!(s(Stage::Checking), "Checking...");
        assert!(s(Stage::Saved).contains("Video"));
        assert!(s(Stage::Mismatch).contains("sends it again"));
        assert!(s(Stage::Asking).starts_with("Asking"));
    }

    #[test]
    fn figures_say_how_far_how_fast_and_how() {
        let mut v = view(Stage::Receiving);
        v.rate = 2 << 20;
        v.left = Some(12);
        v.via = Some(Via::Local);
        let d = details(&v);
        assert!(d.contains("50.00%"), "{d}");
        assert!(d.contains("1.00 MB of 2.00 MB"), "{d}");
        assert!(d.contains("2.0 MB/s"), "{d}");
        assert!(d.contains("12 sec left"), "{d}");
        assert!(d.contains("over the local network"), "{d}");
        v.via = Some(Via::Relay);
        assert!(details(&v).contains("through a relay"));
        v.via = Some(Via::Direct);
        assert!(details(&v).contains("directly over the internet"));
        let mut saved = view(Stage::Saved);
        saved.verified = true;
        let d = details(&saved);
        assert!(!d.contains('%') && d.contains("checked"), "{d}");
    }

    /// A stall says what is likely for how the phone came, what to do, and that nothing is lost.
    #[test]
    fn a_stall_says_why_and_what_to_do() {
        assert!(stalled_why(&view(Stage::Receiving)).is_none());
        let mut v = view(Stage::Stalled(Duration::from_secs(30)));
        let local = stalled_why(&v).unwrap();
        assert!(local.contains("screen may be off"), "{local}");
        assert!(local.contains("nothing is lost"), "{local}");
        v.via = Some(Via::Relay);
        let away = stalled_why(&v).unwrap();
        assert!(away.contains("changed network"), "{away}");
        v.have = 0;
        assert!(stalled_why(&v).unwrap().contains("hasn't started"));
    }

    #[test]
    fn each_send_stage_is_said() {
        assert!(send_stage(&Going::Waiting, "Pixel").contains("Pixel"));
        assert_eq!(
            send_stage(&Going::Sending(1, 4), "Pixel"),
            "Sending, 25.00%"
        );
        assert_eq!(send_stage(&Going::Delivered, "Pixel"), "Delivered");
        assert_eq!(send_stage(&Going::Received, "Pixel"), "Saved on the phone");
    }

    #[test]
    fn asked_before_a_very_large_file_or_a_nearly_full_drive() {
        assert_eq!(confirm_for(1 << 20, Some(100 << 30)), None);
        assert_eq!(confirm_for(BIG, Some(100 << 30)), Some("large"));
        assert_eq!(confirm_for(1 << 30, Some(2 << 30)), Some("nearly-full"));
        assert_eq!(confirm_for(1 << 20, None), None, "free space unknown");
    }

    #[test]
    fn here_or_away_since() {
        let p = mdm_remote::transfers::Presence {
            listening: false,
            seen: 1_000,
        };
        assert_eq!(presence_text(&p, 1_010), "here");
        assert!(presence_text(&p, 100_000).starts_with("away since"));
    }
}
