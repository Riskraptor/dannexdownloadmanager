//! DDM's command line, as IDM's (`/d URL /p dir /f name /a /n /q /s`) with DDM's own switches
//! (`/play`, `/startup`, `/show`, `/exit`), turned into the [`Command`] a running copy is sent.

use crate::Command;

/// The argument every startup entry passes (the Run key, the XDG autostart entry, the
/// LaunchAgent, the installer's), and the browser's native host when it starts DDM: DDM starts in
/// the notification area ([`Command::startup`]).
pub const STARTUP: &str = "/startup";

/// The video and sound files the Dannex Player opens from the system: what a bare file on the
/// command line is played as ("Open with", the default player), and the types DDM offers to open
/// (Windows' Default apps, Linux's desktop entry).
pub const PLAYER_EXTS: [&str; 25] = [
    "mp4", "m4v", "mkv", "webm", "avi", "mov", "wmv", "flv", "mpg", "mpeg", "ts", "m2ts", "mts",
    "3gp", "ogv", "mp3", "m4a", "aac", "flac", "ogg", "oga", "opus", "wav", "wma", "mka",
];

/// Whether `a` names a file the Dannex Player opens (`PLAYER_EXTS`).
fn player_file(a: &str) -> bool {
    std::path::Path::new(a)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| PLAYER_EXTS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// The switches [`parse_args`] knows: what ends `/play`'s files (a Linux path starts with `/`
/// too, and is never one of these).
const SWITCHES: [&str; 13] = [
    "d", "p", "f", "a", "n", "s", "q", "h", "exit", "startup", "show", "play", "updated",
];

fn switch(a: &str) -> bool {
    a.starts_with(['/', '-'])
        && SWITCHES
            .iter()
            .any(|s| a.trim_start_matches(['/', '-']).eq_ignore_ascii_case(s))
}

/// Parse IDM's command line: `/d URL [/p dir] [/f name] [/a] [/n] [/q] [/s]` (case-insensitive;
/// `-d` also accepted), and DDM's `/play <file>...`. Returns None when there is nothing to do.
pub fn parse_args(args: &[String]) -> Option<Command> {
    let mut cmd = Command::default();
    let mut it = args.iter().peekable();
    let mut any = false;
    while let Some(a) = it.next() {
        let flag = a.trim_start_matches(['/', '-']).to_ascii_lowercase();
        match flag.as_str() {
            "play" if switch(a) => {
                while let Some(f) = it.next_if(|f| !switch(f)) {
                    cmd.play.push(f.clone());
                }
            }
            "d" => cmd.url = it.next().cloned(),
            "p" => cmd.dir = it.next().cloned(),
            "f" => cmd.name = it.next().cloned(),
            "a" => cmd.later = true,
            "n" => cmd.silent = true,
            "s" => cmd.start_queue = true,
            "q" | "h" => {}
            "exit" => cmd.exit = true,
            "startup" => cmd.startup = true,
            "show" => cmd.show = it.next().map(|w| w.to_ascii_lowercase()),
            // A bare magnet link, eD2k link, .torrent file or Metalink file (what Windows passes
            // for an association, or "Open with").
            _ if a
                .get(..7)
                .is_some_and(|s| s.eq_ignore_ascii_case("magnet:"))
                || a.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("ed2k:"))
                || [".torrent", ".metalink", ".meta4"]
                    .iter()
                    .any(|ext| a.to_ascii_lowercase().ends_with(ext)) =>
            {
                cmd.url = Some(a.clone());
            }
            // A video or sound file (what the system passes "Open with" or the default player).
            _ if player_file(a) => cmd.play.push(a.clone()),
            _ => continue,
        }
        any = true;
    }
    any.then_some(cmd)
}
