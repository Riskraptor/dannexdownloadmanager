//! The Dannex Player's command line: what mpv is told, built from what DDM plays (pure, tested
//! here). Its own settings folder (the person's own mpv settings never apply), its window's title
//! and controls, the streaming cache, the subtitles in the interface's language first, and the
//! playlist: one group of per-file options per entry (`--{ … --}`: its title, where it starts, its
//! subtitles), so next and previous work in the player itself.

use std::path::Path;

use super::memory::{NO_SUBS, Tracks};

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
    /// The sound and the subtitles the person chose for this show or film before.
    pub tracks: &'a Tracks,
    /// What they set in the player's menus ([`super::memory::Memory::settings_line`]).
    pub settings: &'a str,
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

/// Whether `a` and `b` are codes of one language ("en", "eng", "en-US").
pub fn same_language(a: &str, b: &str) -> bool {
    let first = |c: &str| {
        c.split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    let (a, b) = (first(a), first(b));
    !a.is_empty()
        && (a == b
            || three_letter(&a).contains(&b.as_str())
            || three_letter(&b).contains(&a.as_str()))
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

/// The subtitle languages in the order they are preferred: the one the person chose for this show
/// before, then [`subtitle_languages`].
pub fn subtitles_first(chosen: &Tracks, lang: &str) -> String {
    let usual = subtitle_languages(lang);
    let own = chosen.subs.as_str();
    if own.is_empty() || own == NO_SUBS {
        return usual;
    }
    let rest = usual.split(',').filter(|l| *l != own);
    std::iter::once(own)
        .chain(rest)
        .collect::<Vec<_>>()
        .join(",")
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
        // A file plays itself alone: one that names others (an address, another drive's file) has
        // them opened by nobody, whoever made it.
        "--access-references=no".into(),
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
        format!("--slang={}", subtitles_first(opts.tracks, opts.lang)),
        // Subtitles beside a file on the disk ("Movie.en.srt", a "Subs" folder).
        "--sub-auto=fuzzy".into(),
        "--sub-file-paths=Subs:subs:Subtitles:subtitles".into(),
        "--msg-level=all=warn".into(),
        "--msg-color=no".into(),
    ];
    if !opts.tracks.sound.is_empty() {
        a.push(format!("--alang={}", opts.tracks.sound));
    }
    if opts.tracks.subs == NO_SUBS {
        a.push("--sid=no".into());
    }
    if !opts.settings.is_empty() {
        a.push(format!(
            "--script-opts-append=ddm-settings={}",
            opts.settings
        ));
    }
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
        // i18n: the Dannex Player's controls, a button's name on hover and its menu's title: the video's sound tracks (another language, commentary), louder, the night's sound
        ("tip_audio", t("Sound")),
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
        // i18n: the Dannex Player, under the turning sign of a wait: a film or a song begins, its first pieces are coming
        ("wait_start", t("Starting")),
        // i18n: the Dannex Player, under the turning sign of a wait: it goes to another place in the film; {time} is that place ("42:10")
        ("wait_seek", t("Going to {time}")),
        // i18n: the Dannex Player, under the turning sign of a wait: another sound track was chosen and is being loaded
        ("wait_audio", t("Changing the sound")),
        // i18n: the Dannex Player, under the turning sign of a wait: other subtitles were chosen and are being loaded
        ("wait_subs", t("Changing the subtitles")),
        // i18n: the Dannex Player, under the turning sign of a wait: the film caught up with its download and waits for more of it
        ("wait_stall", t("Loading more")),
        // i18n: the Dannex Player's controls, a button's name on hover and its menu's title: saves a film watched without saving (Watch now)
        ("tip_save", t("Save")),
        // i18n: the Dannex Player, a button and a menu row: saves a film watched without saving (Watch now) in the usual folder
        ("word_save", t("Save")),
        // i18n: the Dannex Player, a button and a menu row: saves a film watched without saving (Watch now) in a folder the person picks
        ("word_save_in", t("Save to another folder...")),
        // i18n: the Dannex Player, a mark beside the title: this film is only watched (Watch now); it isn't kept on the computer
        ("word_unsaved", t("Not saved")),
        // i18n: the Dannex Player, said for a moment under "Not saved" as a film starts (Watch now)
        (
            "word_save_hint",
            t("It goes when you close the player, unless you save it"),
        ),
        // i18n: the Dannex Player, the question once a film watched without saving (Watch now) has ended; under it: "It goes when you close the player"; its buttons: Save, Save to another folder..., Delete
        ("word_save_ask", t("Save it?")),
        // i18n: the Dannex Player, under the question "Save it?" once a film watched without saving (Watch now) has ended
        ("word_save_why", t("It goes when you close the player")),
        // i18n: the Dannex Player, a button under the question "Save it?": closes the player, and the film watched goes
        ("word_delete", t("Delete")),
        // i18n: the Dannex Player, a button over the picture: goes past the opening titles
        ("word_skip_intro", t("Skip intro")),
        // i18n: the Dannex Player, a button over the picture: goes past the summary of earlier episodes
        ("word_skip_recap", t("Skip recap")),
        // i18n: the Dannex Player, a button over the picture: goes past the closing credits, to the scene after them
        ("word_skip_credits", t("Skip credits")),
        // i18n: the Dannex Player, over the next file's name near a film's end: it plays by itself in {n} seconds ("s" for seconds)
        ("word_next_in", t("Next in {n} s")),
        // i18n: the Dannex Player, a button under the next file's name: plays it now
        ("word_play_now", t("Play now")),
        // i18n: the Dannex Player, a button under the next file's name: closes this card, the film goes on to its end
        ("word_hide", t("Hide")),
        // i18n: the Dannex Player's Subtitles menu: how large the subtitles are ("100%" and − + beside it)
        ("word_sub_size", t("Size")),
        // i18n: the Dannex Player's Subtitles menu: shows the subtitles later or earlier ("+0.3 s" and − + beside it)
        ("word_sub_delay", t("Subtitle delay")),
        // i18n: the Dannex Player's Subtitles menu: the subtitles' look; the current one follows after a colon (White, Yellow, On a dark band)
        ("word_sub_look", t("Look")),
        // i18n: the Dannex Player's Subtitles menu, a look: white letters
        ("word_look_plain", t("White")),
        // i18n: the Dannex Player's Subtitles menu, a look: yellow letters
        ("word_look_yellow", t("Yellow")),
        // i18n: the Dannex Player's Subtitles menu, a look: white letters on a dark band
        ("word_look_box", t("On a dark band")),
        // i18n: the Dannex Player's Sound menu: makes a quiet film's sound louder; "Off" or "+6 dB" follows after a colon
        ("word_louder", t("Louder")),
        // i18n: the Dannex Player's Sound menu: quiet words louder and loud scenes quieter, for the evening (ticked while on)
        ("word_night", t("Night sound")),
        // i18n: the Dannex Player's Sound menu: plays the sound later or earlier ("+0.3 s" and − + beside it)
        ("word_sound_delay", t("Sound delay")),
        // i18n: the Dannex Player's Settings menu: plays a part of the film again and again; the first click marks where it starts
        ("word_part", t("Repeat a part")),
        // i18n: the Dannex Player's Settings menu, after Repeat a part: the part to repeat ends here
        ("word_part_to", t("Repeat until here")),
        // i18n: the Dannex Player's Settings menu, while a part repeats: no more
        ("word_part_stop", t("Stop repeating the part")),
        // i18n: the Dannex Player's Settings menu: the picture fills the window, its edges cut instead of black bars (ticked while on)
        ("word_fill", t("Fill the screen")),
        // i18n: the Dannex Player's Settings menu: a small window in the screen's corner, above the others (ticked while on)
        ("word_mini", t("Small window")),
        // i18n: the Dannex Player's Settings menu, and the title of the list of its keyboard keys
        ("word_keys", t("Keys")),
        // i18n: the Dannex Player's Settings menu, and the title of what is known of the film playing (its picture's size, its sound)
        ("word_details", t("Details")),
        // i18n: the Dannex Player's Details: the picture's size and format follow
        ("word_picture", t("Picture")),
        // i18n: the Dannex Player's Details: the sound's format follows
        ("word_sound", t("Sound")),
        // i18n: the Dannex Player's Details: how much data the picture takes a second ("5.2 Mbit/s" follows)
        ("word_picture_rate", t("Data rate")),
        // i18n: the Dannex Player's Details: what decodes the picture ("The graphics card" or "The processor" follows)
        ("word_decoded", t("Decoded by")),
        // i18n: the Dannex Player's Details, after "Decoded by"
        ("word_by_card", t("The graphics card")),
        // i18n: the Dannex Player's Details, after "Decoded by"
        ("word_by_cpu", t("The processor")),
        // i18n: the Dannex Player's Details: how many pictures of the film couldn't be shown in time (a number follows)
        ("word_lost", t("Frames lost")),
        // i18n: the Dannex Player's Details: how many seconds of the film are read before they play ("42 s" follows)
        ("word_ahead", t("Read ahead")),
        // i18n: the Dannex Player's list of keys: what Space does
        ("key_pause", t("Play or pause")),
        // i18n: the Dannex Player's list of keys: what the left and right arrows do ("s" for seconds)
        ("key_seek", t("Back or forward 5 s")),
        // i18n: the Dannex Player's list of keys: what Shift and the arrows do ("s" for seconds)
        ("key_seek_fine", t("Back or forward 1 s")),
        // i18n: the Dannex Player's list of keys: moves the paused film by a single picture
        ("key_frame", t("One picture on or back")),
        // i18n: the Dannex Player's list of keys: what the up and down arrows change
        ("key_volume", t("Volume")),
        // i18n: the Dannex Player's list of keys: back to the film's own speed
        ("key_speed_normal", t("Normal speed")),
        // i18n: the Dannex Player's list of keys: N and Shift+N
        ("key_files", t("Next or previous file")),
        // Not words: whether the system asks for less motion (the sign of a wait stands then).
        (
            "still",
            if crate::loading::reduced() {
                "yes"
            } else {
                "no"
            }
            .to_owned(),
        ),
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

    static NONE: Tracks = Tracks {
        sound: String::new(),
        subs: String::new(),
        at: 0,
    };

    fn opts(dir: &Path) -> Opts<'_> {
        Opts {
            config_dir: dir,
            ipc: r"\\.\pipe\ddm-player-test",
            volume: Some(72.4),
            lang: "de",
            tracks: &NONE,
            settings: "",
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

    #[test]
    fn what_was_chosen_for_this_show_comes_first() {
        let chosen = Tracks {
            sound: "jpn".into(),
            subs: "fre".into(),
            at: 5,
        };
        let mut o = opts(Path::new("C:/c"));
        o.tracks = &chosen;
        o.settings = "gain=6;night=yes";
        let a = options(&o);
        for want in [
            "--alang=jpn",
            "--slang=fre,de,ger,deu,en,eng",
            "--script-opts-append=ddm-settings=gain=6;night=yes",
        ] {
            assert!(a.iter().any(|x| x == want), "{want}: {a:?}");
        }
        assert!(!a.iter().any(|x| x == "--sid=no"));
        let off = Tracks {
            subs: NO_SUBS.into(),
            ..Tracks::default()
        };
        o.tracks = &off;
        let a = options(&o);
        assert!(a.iter().any(|x| x == "--sid=no"), "{a:?}");
        assert!(a.iter().any(|x| x == "--slang=de,ger,deu,en,eng"));
        // The same language, whichever code a file uses.
        assert!(same_language("eng", "en") && same_language("en-US", "eng"));
        assert!(!same_language("", "") && !same_language("ger", "gre"));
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
        assert!(has("--access-references=no"));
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
