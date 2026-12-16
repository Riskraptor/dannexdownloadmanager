//! The Dannex Player's command line: what mpv is told, built from what DDM plays (pure, tested
//! here). Its own settings folder (the person's own mpv settings never apply), its window's title
//! and controls, the streaming cache, the subtitles in the interface's language first, and the
//! playlist: one group of per-file options per entry (`--{ … --}`: its title, where it starts, its
//! subtitles), so next and previous work in the player itself.

use std::path::Path;

/// The window's name, before the file's.
pub const PLAYER_NAME: &str = "Dannex Player";

/// One entry of the playlist as mpv is given it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// An address on DDM's loopback server, or a file on the disk.
    pub target: String,
    /// The name shown (the window's title, the playlist): a video's file name. None: mpv's own
    /// (a song's tags).
    pub title: Option<String>,
    /// Its subtitle files (addresses or paths), in the order they are preferred.
    pub subs: Vec<String>,
    /// Where it starts, seconds (where it was left last time).
    pub start: Option<f64>,
}

/// Where the window goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    /// On the screen, as the person left it.
    Normal,
    /// Far off the screens (DDM's off-screen test runs, `MDM_OFFSCREEN=1`): below and right of
    /// them, where mpv never moves it back (it moves only a window above the screen).
    Offscreen,
    /// No window and no sound at all (the end-to-end tests).
    Headless,
}

/// What the command line depends on beside the entries.
#[derive(Clone, Debug)]
pub struct Opts<'a> {
    /// DDM's own settings folder for the player (input.conf...).
    pub config_dir: &'a Path,
    /// The JSON IPC's pipe (Windows) or socket.
    pub ipc: &'a str,
    /// The volume it was left at last time.
    pub volume: Option<f64>,
    /// The interface's language ("de", "pt-br"): subtitles in it first, then English.
    pub lang: &'a str,
    /// The player's version (major, minor): options newer than it are left out.
    pub version: (u32, u32),
    /// It plays DDM's stream of a torrent still downloading: a cache that reads ahead, and no
    /// time limit while the first pieces come.
    pub streaming: bool,
    pub window: Window,
    /// The entry it starts at.
    pub start: usize,
}

/// The longest command line given to the player (Windows takes 32,767 characters): a longer
/// playlist keeps the entries nearest the one it starts at.
pub const BUDGET: usize = 30_000;

/// The ISO 639-2 codes of a language's ISO 639-1 one, for players that match only the code a
/// file names (mpv before 0.36 never took "en" for "eng").
fn three_letter(code: &str) -> &'static [&'static str] {
    match code {
        "en" => &["eng"],
        "fr" => &["fre", "fra"],
        "de" => &["ger", "deu"],
        "es" => &["spa"],
        "pt" => &["por"],
        "it" => &["ita"],
        "nl" => &["dut", "nld"],
        "ru" => &["rus"],
        "ar" => &["ara"],
        "zh" => &["chi", "zho"],
        "ja" => &["jpn"],
        "ko" => &["kor"],
        "tr" => &["tur"],
        "pl" => &["pol"],
        "sv" => &["swe"],
        "da" => &["dan"],
        "fi" => &["fin"],
        "nb" | "nn" | "no" => &["nor", "nob", "nno"],
        "hi" => &["hin"],
        "id" => &["ind"],
        "vi" => &["vie"],
        "he" => &["heb"],
        "el" => &["gre", "ell"],
        "cs" => &["cze", "ces"],
        "hu" => &["hun"],
        "ro" => &["rum", "ron"],
        "uk" => &["ukr"],
        "fa" => &["per", "fas"],
        "th" => &["tha"],
        "ms" => &["may", "msa"],
        "bn" => &["ben"],
        "bg" => &["bul"],
        "hr" => &["hrv"],
        "sr" => &["srp"],
        "sk" => &["slo", "slk"],
        "sl" => &["slv"],
        "ca" => &["cat"],
        "ta" => &["tam"],
        "te" => &["tel"],
        "ur" => &["urd"],
        _ => &[],
    }
}

/// The subtitle languages in the order the player prefers them: the interface's (its ISO 639-1
/// code and its ISO 639-2 ones), then English.
pub fn subtitle_languages(lang: &str) -> String {
    let primary = lang
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut list: Vec<String> = Vec::new();
    let mut add = |code: &str| {
        if !code.is_empty() && !list.iter().any(|c| c == code) {
            list.push(code.to_owned());
        }
    };
    if primary.len() == 2 || primary.len() == 3 {
        add(&primary);
        if primary == "nb" || primary == "nn" {
            add("no");
        }
        for c in three_letter(&primary) {
            add(c);
        }
    }
    add("en");
    for c in three_letter("en") {
        add(c);
    }
    list.join(",")
}

/// The options before the playlist.
fn options(opts: &Opts<'_>) -> Vec<String> {
    let at_least = |major: u32, minor: u32| opts.version >= (major, minor);
    let mut a = vec![
        format!("--config-dir={}", opts.config_dir.display()),
        format!("--input-ipc-server={}", opts.ipc),
        // "Dannex Player — Sintel.mp4"; before a file has a name, "Dannex Player".
        format!(
            "--title=${{?media-title:{PLAYER_NAME} — ${{media-title}}}}${{!media-title:{PLAYER_NAME}}}"
        ),
        // Never asked about its own settings again: DDM keeps the position and the volume.
        "--save-position-on-quit=no".into(),
        // Never hand DDM's addresses to a video site's tool.
        "--ytdl=no".into(),
        "--idle=no".into(),
        "--keep-open=no".into(),
        // DDM's own controls (`memory::CONTROLS`), not the player's stock ones.
        "--osc=no".into(),
        // Nor its own bar floating over the picture at a seek or a volume change: DDM's controls
        // show where it is and say what changed, in their own design.
        "--osd-bar=no".into(),
        "--osd-on-seek=no".into(),
        "--osd-duration=2500".into(),
        "--autofit-larger=85%x85%".into(),
        "--cursor-autohide=1000".into(),
        format!("--slang={}", subtitle_languages(opts.lang)),
        // Subtitles beside a file on the disk ("Movie.en.srt", a "Subs" folder).
        "--sub-auto=fuzzy".into(),
        "--sub-file-paths=Subs:subs:Subtitles:subtitles".into(),
        "--msg-level=all=warn".into(),
        "--msg-color=no".into(),
    ];
    // The controls' words in the interface's language, one option each (a word may hold a
    // comma, which a list of options would split).
    for (key, words) in control_words() {
        a.push(format!(
            "--script-opts-append=ddm-{key}={}",
            words.replace('\n', " ")
        ));
    }
    if at_least(0, 33) {
        // The graphics card decodes what it can (4K HEVC, AV1), safely.
        a.push("--hwdec=auto-safe".into());
    }
    if cfg!(windows) {
        a.push("--snap-window=yes".into());
        // The controls' and the player's words in the system's own typeface (Windows' apps'),
        // not the generic sans-serif the player falls back to (Arial's look).
        a.push("--osd-font=Segoe UI".into());
    }
    if let Some(v) = opts.volume {
        a.push(format!("--volume={}", v.clamp(0.0, 130.0).round()));
    }
    if opts.streaming {
        a.extend([
            // Read well ahead of what plays (the torrent's pieces come in that order), and keep
            // what played for seeking back.
            "--cache=yes".into(),
            "--cache-secs=600".into(),
            "--demuxer-max-bytes=256MiB".into(),
            "--demuxer-max-back-bytes=64MiB".into(),
            // The first frame as soon as it can be shown; after a stall, two seconds in hand
            // before it plays on (DDM makes that longer after each stall: `Tuning::adaptive`).
            "--cache-pause-initial=no".into(),
            "--cache-pause-wait=2".into(),
            // A torrent's first pieces may take minutes: no time limit (DDM's server is local).
            "--network-timeout=0".into(),
        ]);
    }
    match opts.window {
        Window::Normal => a.push("--force-window=immediate".into()),
        Window::Offscreen => {
            a.push("--force-window=immediate".into());
            a.push("--geometry=960x540+29000+29000".into());
            if at_least(0, 38) {
                // Never the keyboard's focus either: what the person types stays theirs.
                a.push("--focus-on=never".into());
            }
        }
        Window::Headless => {
            a.extend([
                "--vo=null".into(),
                "--ao=null".into(),
                "--force-window=no".into(),
            ]);
        }
    }
    a
}

/// The names the controls show on hover, in the interface's language.
fn control_words() -> Vec<(&'static str, String)> {
    let t = |s: &str| crate::i18n::t(s).to_owned();
    vec![
        // i18n: the Dannex Player's controls, a button's name on hover: plays the video
        ("tip_play", t("Play")),
        // i18n: the Dannex Player's controls, a button's name on hover: pauses the video
        ("tip_pause", t("Pause")),
        // i18n: the Dannex Player's controls, a button's name on hover: the file before this one in the list (a series' episode, an album's track)
        ("tip_prev", t("Previous")),
        // i18n: the Dannex Player's controls, a button's name on hover: the file after this one in the list (a series' episode, an album's track)
        ("tip_next", t("Next")),
        // i18n: the Dannex Player's controls, a button's name on hover: goes back 10 seconds ("s" for seconds)
        ("tip_back", t("Back 10 s")),
        // i18n: the Dannex Player's controls, a button's name on hover: goes forward 10 seconds ("s" for seconds)
        ("tip_forward", t("Forward 10 s")),
        // i18n: the Dannex Player's controls, a button's name on hover: silences the sound
        ("tip_mute", t("Mute")),
        // i18n: the Dannex Player's controls, a button's name on hover: the sound comes back after Mute
        ("tip_unmute", t("Sound on")),
        // i18n: the Dannex Player's controls, a button's name on hover: chooses the subtitles (or none)
        ("tip_subs", t("Subtitles")),
        // i18n: the Dannex Player's controls, a button's name on hover: chooses one of the video's sound tracks (another language, commentary)
        ("tip_audio", t("Sound track")),
        // i18n: the Dannex Player's controls, a button's name on hover: the list of the files it plays (a series' episodes, an album's tracks)
        ("tip_list", t("Playlist")),
        // i18n: the Dannex Player's controls, a button's name on hover: keeps the player's window above the other windows
        ("tip_ontop", t("Always on top")),
        // i18n: the Dannex Player's controls, a button's name on hover: the video fills the screen
        ("tip_full", t("Full screen")),
        // i18n: the Dannex Player's controls, a button's name on hover: back from full screen to a window
        ("tip_window", t("Leave full screen")),
        // i18n: the Dannex Player's controls, the playback speed's name on hover (1×, 1.5×, 2×...)
        ("tip_speed", t("Speed")),
        // i18n: the Dannex Player's controls, the volume slider's name on hover; a percentage follows ("Volume 80%")
        ("tip_volume", t("Volume")),
        // i18n: the Dannex Player's controls, the time's name on hover: clicking it shows the time left instead of the time played
        ("tip_remaining", t("Time left")),
        // i18n: the Dannex Player's Subtitles and Sound track menus: a track without a name or a language, with its number after ("Track 2")
        ("word_track", t("Track")),
        // i18n: the Dannex Player's Subtitles menu: no subtitles shown
        ("word_off", t("Off")),
        // i18n: the Dannex Player's Speed menu, beside 1×: the video's own speed
        ("word_normal", t("Normal")),
        // i18n: the Dannex Player's Subtitles menu: finds subtitles for the video on subtitle sites and shows them (the D key)
        ("word_find_subs", t("Find subtitles...")),
        // i18n: the Dannex Player's playlist, its button: adds video or sound files to the list (the system's file picker opens)
        ("word_add_files", t("Add files...")),
        // i18n: the Dannex Player's playlist, a file's button on hover: moves it one place up the list
        ("word_move_up", t("Move up")),
        // i18n: the Dannex Player's playlist, a file's button on hover: moves it one place down the list
        ("word_move_down", t("Move down")),
        // i18n: the Dannex Player's playlist, a file's button on hover: takes it off the list (the file stays on the disk)
        ("word_remove", t("Remove from the list")),
        // i18n: the Dannex Player's controls, a button's name on hover, and the title of its menu: repeat, shuffle, the picture's shape, a picture of the video
        ("tip_settings", t("Settings")),
        // i18n: the Dannex Player's Settings menu: plays the same file again and again (ticked while on)
        ("word_loop_file", t("Repeat this file")),
        // i18n: the Dannex Player's Settings menu: plays the whole list again from its start once it ends (ticked while on)
        ("word_loop_list", t("Repeat the list")),
        // i18n: the Dannex Player's Settings menu: puts the list's files in a random order
        ("word_shuffle", t("Shuffle the list")),
        // i18n: the Dannex Player's Settings menu: the picture's shape (Auto, 16:9, 4:3, 21:9); the current one follows after a colon
        ("word_aspect", t("Picture shape")),
        // i18n: the Dannex Player's Settings menu, the picture's shape as the video has it
        ("word_auto", t("Auto")),
        // i18n: the Dannex Player's Settings menu: saves the picture shown now as an image in the Pictures folder (the S key)
        ("word_screenshot", t("Save a picture")),
        // i18n: said in the Dannex Player for a moment once a picture of the video was saved (the Settings menu, the S key)
        ("word_saved", t("Picture saved in Pictures")),
        // i18n: said in the Dannex Player for a moment: repeat turned on or off for the file or the list
        ("word_on", t("On")),
        // i18n: the Dannex Player, a song's view: by whom, when the file doesn't say ("Unknown artist")
        ("word_unknown_artist", t("Unknown artist")),
    ]
}

/// The arguments for `entry`: its target alone, or a group of its own options around it.
fn entry_args(e: &Entry) -> Vec<String> {
    let mut own = Vec::new();
    if let Some(t) = &e.title {
        own.push(format!("--force-media-title={t}"));
    }
    if let Some(s) = e.start.filter(|s| *s > 0.0) {
        own.push(format!("--start={s:.1}"));
    }
    for s in &e.subs {
        own.push(format!("--sub-file={s}"));
    }
    if own.is_empty() {
        return vec![e.target.clone()];
    }
    let mut a = vec!["--{".to_owned()];
    a.extend(own);
    a.push(e.target.clone());
    a.push("--}".to_owned());
    a
}

/// How many characters `args` take on a command line (each quoted, with a space).
fn length(args: &[String]) -> usize {
    args.iter().map(|a| a.len() + 3).sum()
}

/// Which entries fit in `budget` characters once `fixed` are spent: the one it starts at, then
/// the nearest on each side in turn (next first). Returns their indexes in order, and where the
/// starting one is among them.
pub fn fit(entries: &[Entry], start: usize, fixed: usize, budget: usize) -> (Vec<usize>, usize) {
    if entries.is_empty() {
        return (Vec::new(), 0);
    }
    let start = start.min(entries.len() - 1);
    let mut used = fixed;
    let mut kept = vec![start];
    used += length(&entry_args(&entries[start]));
    let (mut lo, mut hi) = (start, start + 1);
    loop {
        let mut grew = false;
        for take_next in [true, false] {
            let i = if take_next {
                if hi >= entries.len() {
                    continue;
                }
                hi
            } else {
                if lo == 0 {
                    continue;
                }
                lo - 1
            };
            let cost = length(&entry_args(&entries[i]));
            if used + cost > budget {
                continue;
            }
            used += cost;
            kept.push(i);
            if take_next {
                hi += 1;
            } else {
                lo -= 1;
            }
            grew = true;
        }
        if !grew {
            break;
        }
    }
    kept.sort_unstable();
    let at = kept.iter().position(|&i| i == start).unwrap_or(0);
    (kept, at)
}

/// The whole command line (without the program): the options, where the playlist starts, and
/// each entry kept ([`fit`]). Returns it and the entries kept (indexes into `entries`, in the
/// order mpv's playlist has them).
pub fn build(entries: &[Entry], opts: &Opts<'_>) -> (Vec<String>, Vec<usize>) {
    let mut args = options(opts);
    // Room for `--playlist-start=NNNNN`.
    let fixed = length(&args) + 30;
    let (kept, at) = fit(entries, opts.start, fixed, BUDGET);
    if at > 0 {
        args.push(format!("--playlist-start={at}"));
    }
    for &i in &kept {
        args.extend(entry_args(&entries[i]));
    }
    (args, kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(dir: &Path) -> Opts<'_> {
        Opts {
            config_dir: dir,
            ipc: r"\\.\pipe\ddm-player-test",
            volume: Some(72.4),
            lang: "de",
            version: (0, 42),
            streaming: true,
            window: Window::Normal,
            start: 0,
        }
    }

    fn entry(target: &str) -> Entry {
        Entry {
            target: target.into(),
            title: None,
            subs: Vec::new(),
            start: None,
        }
    }

    #[test]
    fn subtitles_in_the_interfaces_language_then_english() {
        assert_eq!(subtitle_languages("de"), "de,ger,deu,en,eng");
        assert_eq!(subtitle_languages("pt-br"), "pt,por,en,eng");
        assert_eq!(subtitle_languages("zh-hans"), "zh,chi,zho,en,eng");
        assert_eq!(subtitle_languages("nb"), "nb,no,nor,nob,nno,en,eng");
        assert_eq!(subtitle_languages("en"), "en,eng");
        assert_eq!(subtitle_languages("kok"), "kok,en,eng");
        assert_eq!(subtitle_languages(""), "en,eng");
    }

    /// A stream of a torrent: DDM's settings folder and pipe, the branded title, the cache for a
    /// torrent, the remembered volume, the subtitles' languages; the playlist in groups.
    #[test]
    fn a_torrents_playlist_with_its_subtitles() {
        let dir = Path::new("C:/data/player/config");
        let entries = vec![
            Entry {
                target: "http://127.0.0.1:5000/tok/1/Show.S01E01.mkv".into(),
                title: Some("Show.S01E01.mkv".into()),
                subs: vec!["http://127.0.0.1:5000/tok/3/Show.S01E01.en.srt".into()],
                start: None,
            },
            Entry {
                target: "http://127.0.0.1:5000/tok/2/Show.S01E02.mkv".into(),
                title: Some("Show.S01E02.mkv".into()),
                subs: Vec::new(),
                start: Some(754.25),
            },
        ];
        let mut o = opts(dir);
        o.start = 1;
        let (args, kept) = build(&entries, &o);
        assert_eq!(kept, vec![0, 1]);
        let has = |s: &str| args.iter().any(|a| a == s);
        assert!(has("--config-dir=C:/data/player/config"), "{args:?}");
        assert!(has(r"--input-ipc-server=\\.\pipe\ddm-player-test"));
        assert!(has(
            "--title=${?media-title:Dannex Player — ${media-title}}${!media-title:Dannex Player}"
        ));
        assert!(has("--ytdl=no"));
        // DDM's own controls, their words given one by one; the player's stock ones off.
        assert!(has("--osc=no"));
        assert!(has("--script-opts-append=ddm-tip_play=Play"));
        assert!(has("--script-opts-append=ddm-tip_back=Back 10 s"));
        assert!(!args.iter().any(|a| a.starts_with("--script-opts=")));
        assert!(has("--volume=72"));
        assert!(has("--slang=de,ger,deu,en,eng"));
        assert!(has("--cache=yes") && has("--network-timeout=0"));
        assert!(has("--hwdec=auto-safe"));
        assert!(has("--force-window=immediate"));
        assert!(has("--playlist-start=1"));
        let tail: Vec<&str> = args
            .iter()
            .skip_while(|a| !a.starts_with("--playlist-start"))
            .skip(1)
            .map(String::as_str)
            .collect();
        assert_eq!(
            tail,
            [
                "--{",
                "--force-media-title=Show.S01E01.mkv",
                "--sub-file=http://127.0.0.1:5000/tok/3/Show.S01E01.en.srt",
                "http://127.0.0.1:5000/tok/1/Show.S01E01.mkv",
                "--}",
                "--{",
                "--force-media-title=Show.S01E02.mkv",
                "--start=754.2",
                "http://127.0.0.1:5000/tok/2/Show.S01E02.mkv",
                "--}",
            ]
        );
    }

    /// A file on the disk: no streaming cache, no time limit change; an old player: no options
    /// it doesn't know; the window off the screens, or none at all.
    #[test]
    fn files_old_players_and_windows() {
        let dir = Path::new("/home/me/.local/share/ddm/player/config");
        let mut o = opts(dir);
        o.streaming = false;
        o.version = (0, 32);
        o.volume = None;
        o.window = Window::Offscreen;
        let (args, kept) = build(&[entry("/music/01 A.flac")], &o);
        assert_eq!(kept, vec![0]);
        assert!(!args.iter().any(|a| a.starts_with("--cache")));
        assert!(!args.iter().any(|a| a.starts_with("--network-timeout")));
        assert!(!args.iter().any(|a| a.starts_with("--hwdec")));
        assert!(!args.iter().any(|a| a.starts_with("--volume")));
        assert!(!args.iter().any(|a| a.starts_with("--playlist-start")));
        assert!(args.iter().any(|a| a == "--geometry=960x540+29000+29000"));
        assert_eq!(args.last().map(String::as_str), Some("/music/01 A.flac"));
        o.window = Window::Headless;
        let (args, _) = build(&[entry("x.mp4")], &o);
        for a in ["--vo=null", "--ao=null", "--force-window=no"] {
            assert!(args.iter().any(|x| x == a), "{a}");
        }
        assert!(!args.iter().any(|a| a == "--force-window=immediate"));
    }

    /// A playlist longer than a command line holds keeps the entries nearest the starting one,
    /// in their order, and starts at it.
    #[test]
    fn a_long_playlist_keeps_the_entries_nearest_the_start() {
        let entries: Vec<Entry> = (0..2000)
            .map(|i| Entry {
                title: Some(format!("Track {i:04} with a fairly long name.flac")),
                ..entry(&format!(
                    "http://127.0.0.1:5000/abcdef0123456789/{i}/Track{i:04}.flac"
                ))
            })
            .collect();
        let mut o = opts(Path::new("/c"));
        o.start = 1000;
        let (args, kept) = build(&entries, &o);
        assert!(length(&args) <= BUDGET + 40, "{}", length(&args));
        assert!(kept.len() > 50 && kept.len() < 2000, "{}", kept.len());
        assert!(kept.windows(2).all(|w| w[1] == w[0] + 1), "contiguous");
        let at = kept.iter().position(|&i| i == 1000).unwrap();
        assert!(args.contains(&format!("--playlist-start={at}")));
        // Both sides, about evenly.
        let (before, after) = (at, kept.len() - at - 1);
        assert!(before.abs_diff(after) <= 1, "{before} {after}");
        // Near an end: the rest from the other side.
        let (kept, at) = fit(&entries, 0, 0, 2000);
        assert_eq!(at, 0);
        assert_eq!(kept[0], 0);
        assert!(kept.windows(2).all(|w| w[1] == w[0] + 1));
        assert_eq!(fit(&[], 3, 0, 100), (Vec::new(), 0));
    }
}
