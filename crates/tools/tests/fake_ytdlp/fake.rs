//! The fake yt-dlp itself (this program run as `fake-ytdlp`): its pages, its choice of formats,
//! its lists, and the processes it leaves behind.

use super::*;

/// What the fake does, from a file beside the output: `refuse-always` (English is refused every
/// time) or `refuse-once` (the first time only).
fn mode(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("mode.txt")).unwrap_or_default()
}

/// A process the fake leaves behind (as yt-dlp's launcher leaves its child, and ffmpeg): it
/// writes to `file` every 100 ms for 30 s, unless ended.
fn linger(file: &Path) -> ExitCode {
    use std::io::Write;
    let end = Instant::now() + Duration::from_secs(30);
    while Instant::now() < end {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)
        {
            let _ = f.write_all(b"x");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    ExitCode::SUCCESS
}

/// Raw bytes on stdout (a line in another code page than UTF-8, #79).
fn out_bytes(b: &[u8]) {
    use std::io::Write;
    let mut o = std::io::stdout().lock();
    let _ = o.write_all(b);
    let _ = o.flush();
}

/// The page the fake's look-up (`-J`) gives.
pub(super) const PAGE: &str = r#"{"title": "Talk", "language": "ru", "formats": [
    {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a"}],
    "automatic_captions": {"en": [{"name": "English"}], "ru": [{"name": "Russian"}]}}"#;

/// The page of `https://video.example/translated`: YouTube's automatic captions as yt-dlp lists
/// them, the language spoken (`ru-orig`, `ru`) and the site's machine translation into English
/// (its address asks for one, `tlang=en`), which YouTube refuses to programs.
/// How long a page's links stay good after a look-up (`{EXPIRES}`). 2.5 s: long enough for the
/// look-up's answer to be used on a busy machine (at 1.5 s, a run once failed while other builds
/// held it, the new addresses expired before their first request), short enough that the tests
/// downloading for longer (3 s and more) still see them expire and ask again.
const EXPIRES_MS: u64 = 2500;

const TRANSLATED_PAGE: &str = r#"{"title": "Talk", "language": "ru", "formats": [
    {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a"}],
    "automatic_captions": {
      "en": [{"name": "English", "ext": "srt",
               "url": "https://www.youtube.com/api/timedtext?v=t&kind=asr&lang=ru&tlang=en&fmt=srt"}],
      "ru": [{"name": "Russian", "ext": "srt",
               "url": "https://www.youtube.com/api/timedtext?v=t&kind=asr&lang=ru&fmt=srt"}],
      "ru-orig": [{"name": "Russian (Original)", "ext": "srt",
               "url": "https://www.youtube.com/api/timedtext?v=t&kind=asr&lang=ru&fmt=srt"}]}}"#;

/// The page of `https://video.example/uploaders`: German of Austria the uploader wrote, and what
/// the site heard.
const UPLOADERS_PAGE: &str = r#"{"title": "Talk", "language": "ru", "formats": [
    {"format_id": "18", "ext": "mp4", "height": 360, "vcodec": "avc1", "acodec": "mp4a"}],
    "subtitles": {
      "de-AT": [{"name": "German (Austria)", "ext": "srt",
                 "url": "https://captions.example/timedtext?v=u&lang=de-AT"}]},
    "automatic_captions": {
      "ru": [{"name": "Russian", "ext": "srt",
              "url": "https://captions.example/timedtext?v=u&kind=asr&lang=ru"}]}}"#;

pub(super) fn fake_ytdlp() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--linger") {
        return linger(Path::new(&args[1]));
    }
    // Every run of the fake, one line each, beside it: which ones a download needed.
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_owned))
    {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("runs.txt"))
        {
            let _ = writeln!(f, "{}", args.join(" "));
        }
    }
    let after = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let has = |flag: &str| args.iter().any(|a| a == flag);
    // The extension's `lists` case (tools/extension/e2e/cases/lists.mjs) gives a copy of this to
    // the app as its video helper: its version, and that case's sample playlist.
    if has("--version") {
        println!("2026.01.01");
        return ExitCode::SUCCESS;
    }
    if args
        .last()
        .is_some_and(|u| u == "https://www.youtube.com/playlist?list=PLsampleSAMPLEsample0001")
    {
        return fake_list("playlist/6", has("-J"), after("--playlist-items"));
    }
    // #69: `https://list.example/playlist/<n>` (its size said) or `.../channel/<n>` (not).
    if let Some(list) = args
        .last()
        .and_then(|u| u.strip_prefix("https://list.example/"))
    {
        return fake_list(list, has("-J"), after("--playlist-items"));
    }
    // A channel: its own page says its lists of videos, its page of playlists lists those.
    if let Some(tab) = args
        .last()
        .and_then(|u| u.strip_prefix("https://www.youtube.com/@ddm-fake"))
    {
        return fake_channel(tab);
    }
    // #352: yt-dlp's answers when the cookies leave it nothing to offer, when the site refuses
    // them and when they can't be read.
    let with_cookies = match args.last().map(String::as_str) {
        Some("https://cookies.example/none") => Some(
            "[youtube] abc: Requested format is not available. Use --list-formats for a list of available formats",
        ),
        Some("https://cookies.example/robots") => {
            Some("[youtube] abc: Sign in to confirm you're not a bot.")
        }
        Some("https://cookies.example/refused") => {
            Some("[generic] Unable to download webpage: HTTP Error 403: Forbidden")
        }
        Some("https://cookies.example/unreadable") => Some("Could not copy Chrome cookie database"),
        _ => None,
    };
    if let Some(error) = with_cookies.filter(|_| has("--cookies")) {
        eprintln!("ERROR: {error}");
        return ExitCode::FAILURE;
    }
    let home = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_owned))
        .expect("the fake's folder");
    if has("-J") {
        // Each look-up counted beside the fake: the quality menu's is taken instead (A2).
        let file = home.join("looked.txt");
        let n = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| t.trim().parse::<u32>().ok())
            .unwrap_or(0);
        let _ = std::fs::write(&file, (n + 1).to_string());
        // #769: a page of the test's, its links signed for a little while from now.
        // One for a look-up with cookies, when the test has it.
        let page = Some(home.join("page-cookies.json"))
            .filter(|p| has("--cookies") && p.is_file())
            .unwrap_or_else(|| home.join("page.json"));
        match std::fs::read_to_string(page) {
            Ok(page) => {
                let ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as u64;
                println!(
                    "{}",
                    page.replace("{EXPIRES}", &(ms + EXPIRES_MS).to_string())
                );
            }
            Err(_)
                if args
                    .last()
                    .is_some_and(|u| u == "https://video.example/translated") =>
            {
                println!("{TRANSLATED_PAGE}")
            }
            Err(_)
                if args
                    .last()
                    .is_some_and(|u| u == "https://video.example/uploaders") =>
            {
                println!("{UPLOADERS_PAGE}")
            }
            // On the air, whatever the download was started as.
            Err(_)
                if args
                    .last()
                    .is_some_and(|u| u == "https://video.example/on-air") =>
            {
                println!("{}", PAGE.replacen('{', r#"{"is_live": true, "#, 1))
            }
            Err(_) => println!("{PAGE}"),
        }
        return ExitCode::SUCCESS;
    }
    // #769: the choice (`-O "MDMJ %()j"`), as yt-dlp prints it after choosing the formats.
    if after("-O").is_some_and(|o| o.starts_with("MDMJ")) {
        let info =
            std::fs::read_to_string(after("--load-info-json").expect("a page")).expect("the page");
        let info: serde_json::Value = serde_json::from_str(&info).expect("json");
        let template = after("-o").expect("-o").replace("%%", "%");
        let chosen = choice(&info, &after("-f").unwrap_or_default(), &template);
        println!("MDMJ {chosen}");
        return ExitCode::SUCCESS;
    }
    let template = after("-o").expect("-o");
    let dir = Path::new(&template).parent().expect("a folder").to_owned();
    let mode = mode(&dir);
    // Its arguments, one a line, for the checks (a part of a video, a live broadcast).
    let _ = std::fs::write(
        dir.join("args.txt"),
        args.join(
            "
",
        ),
    );
    // The page it was given to download from, kept for the checks to read.
    if let Some(info) = after("--load-info-json") {
        let _ = std::fs::copy(info, dir.join("loaded.txt"));
    }
    let tries = dir.join("tries.txt");
    let tried = std::fs::read_to_string(&tries)
        .ok()
        .and_then(|t| t.trim().parse::<u32>().ok())
        .unwrap_or(0);
    std::fs::write(&tries, (tried + 1).to_string()).unwrap();
    let format = after("-f").unwrap_or_default();
    // #94: the chosen height isn't offered (the reroute left it out); a fallback is.
    if mode == "unavailable" && format.contains("[height=") {
        eprintln!(
            "ERROR: [youtube] abc: Requested format is not available. Use --list-formats for a list of available formats"
        );
        return ExitCode::FAILURE;
    }
    // #94: a media server that resolved when looked up doesn't when downloading, once.
    if mode == "dns-once" && tried == 0 {
        eprintln!(
            "ERROR: [download] Got error: HTTPSConnection(host='rr1---sn-dead.googlevideo.com', port=443): Failed to resolve 'rr1---sn-dead.googlevideo.com' ([Errno 11004] getaddrinfo failed). Giving up after 10 retries"
        );
        return ExitCode::FAILURE;
    }
    println!("MDMP 1024 4096 NA 1000 18");
    println!("MDMQ 18 640x360");
    // The server ends the connection half-way, more often than yt-dlp tries again.
    if mode == "cut-once" && tried == 0 || mode == "cut-always" {
        eprintln!(
            "ERROR: [download] Got error: 1024 bytes read, 3072 more expected. Giving up after 10 retries"
        );
        return ExitCode::FAILURE;
    }
    // A live broadcast recorded as ffmpeg records one for yt-dlp: a transport stream growing in
    // `<stem>.mp4.part` until it is ended (Stop), never finished by itself within a test; begun
    // anew by each run, over what was there. `live-drops`: the connection is lost after
    // a while; `live-ends`: the run ends then, well; `live-over`: the broadcast has ended
    // already; `live-refused`: nothing can be recorded; `live-still`: it runs on, but nothing
    // more comes after a while. `-once`: the first run only, the next
    // records on; `live-lost`: the first breaks off, and the broadcast is never reached again.
    if let Some(how) = mode.strip_prefix("live") {
        use std::io::Write;
        let how = match how.strip_suffix("-once") {
            Some(how) if tried == 0 => how,
            Some(_) => "",
            None => how,
        };
        if how == "-refused" {
            eprintln!("ERROR: ffmpeg exited with code 8");
            return ExitCode::FAILURE;
        }
        if how == "-lost" && tried > 0 {
            eprintln!("[in#0 @ 0000000000796d80] Error opening input: Error number -138 occurred");
            eprintln!("ERROR: ffmpeg exited with code 4294967158");
            return ExitCode::FAILURE;
        }
        if how == "-over" {
            eprintln!("ERROR: [video] talk: This live event has ended.");
            return ExitCode::FAILURE;
        }
        println!("MDMQ 18 640x360");
        let part = template.replace("%(ext)s", "mp4.part").replace("%%", "%");
        let mut packet = [0u8; 188];
        packet[0] = 0x47;
        // Whose recording it is.
        packet[4] = tried as u8 + 1;
        let _ = std::fs::File::create(&part);
        let end = Instant::now() + Duration::from_secs(60);
        let mut written = 0u64;
        while Instant::now() < end {
            if !how.is_empty() && written >= 20 * 188 * 16 {
                if how == "-still" {
                    std::thread::sleep(Duration::from_millis(100));
                    continue;
                }
                if how == "-ends" {
                    let file = part.trim_end_matches(".part");
                    std::fs::rename(&part, file).unwrap();
                    println!("MDMF {file}");
                    return ExitCode::SUCCESS;
                }
                eprintln!("ERROR: unable to download video data: Connection reset by peer");
                return ExitCode::FAILURE;
            }
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&part)
            {
                let _ = f.write_all(&packet.repeat(16));
                written += 188 * 16;
            }
            println!("MDMP {written} NA NA 30000 18");
            std::thread::sleep(Duration::from_millis(100));
        }
        return ExitCode::FAILURE;
    }
    // #79: it falls over mid-way, leaving a helper running (Windows: the launcher's child).
    if mode == "crash" {
        let me = std::env::current_exe().unwrap();
        let _ = Command::new(me)
            .args(["--linger", &dir.join("linger.log").to_string_lossy()])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        std::thread::sleep(Duration::from_millis(500));
        eprintln!("ERROR: unable to download video data: HTTP Error 500");
        return ExitCode::FAILURE;
    }
    // It ends well, but something it started keeps its output open.
    if mode == "holds" {
        let me = std::env::current_exe().unwrap();
        let _ = Command::new(me)
            .args(["--linger", &dir.join("linger.log").to_string_lossy()])
            .stdin(std::process::Stdio::null())
            .spawn();
    }
    // #79: lines that aren't UTF-8, before and as the final path (a legacy code page).
    if mode == "odd-lines" {
        out_bytes(b"\xff\xfe [download] Destination: \xde\xfd.mp4\n");
        println!("not one of our lines");
        println!("MDMP NA NA NA NA");
    }
    // #79: silent for a while, as when ffmpeg merges a long video.
    if let Some(secs) = mode.strip_prefix("quiet:") {
        std::thread::sleep(Duration::from_secs(secs.trim().parse().unwrap_or(1)));
    }
    let langs = after("--sub-langs").unwrap_or_default();
    for lang in langs.split(',').filter(|l| !l.is_empty()) {
        let refused = lang == "en" && mode != "give" && (mode == "refuse-always" || tried == 0);
        if refused {
            let why =
                "Unable to download video subtitles for 'en': HTTP Error 429: Too Many Requests";
            if has("--ignore-errors") {
                eprintln!("WARNING: {why}");
                continue;
            }
            eprintln!("ERROR: {why}");
            return ExitCode::FAILURE;
        }
        let file = template.replace("%(ext)s", &format!("{lang}.srt"));
        std::fs::write(file, "1\n00:00:00,000 --> 00:00:01,000\nHello\n").unwrap();
    }
    // #569: the format asked for, for the checks.
    std::fs::write(dir.join("format.txt"), &format).unwrap();
    // #769: a choice whose streams DDM's engine downloaded: merged as yt-dlp merges them.
    if let Some(info) = after("--load-info-json")
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .filter(|i| i["formats"][0]["url"].is_string())
        && !has("--skip-download")
    {
        let template = template.replace("%%", "%");
        let chosen = choice(&info, &format, &template);
        let output = chosen["filename"].as_str().unwrap().to_owned();
        let streams: Vec<String> = match chosen["requested_formats"].as_array() {
            Some(fs) => fs
                .iter()
                .map(|f| {
                    output.replace(
                        ".mp4",
                        &format!(
                            ".f{}.{}",
                            f["format_id"].as_str().unwrap(),
                            f["ext"].as_str().unwrap()
                        ),
                    )
                })
                .collect(),
            None => vec![output.clone()],
        };
        let mut merged = Vec::new();
        for s in &streams {
            match std::fs::read(s) {
                // "has already been downloaded"
                Ok(b) => merged.extend(b),
                Err(_) => merged.extend(b"downloaded by yt-dlp"),
            }
        }
        for s in streams.iter().filter(|s| **s != output) {
            let _ = std::fs::remove_file(s);
        }
        std::fs::write(&output, merged).unwrap();
        println!("MDMF {output}");
        return ExitCode::SUCCESS;
    }
    if !has("--skip-download") {
        let video = template.replace("%(ext)s", "mp4").replace("%%", "%");
        // #569: YouTube's HLS sound joined without ffmpeg, as yt-dlp leaves it: pieces each led
        // by an ID3 tag, then raw AAC (ADTS) frames, under the format's `.mp4` name.
        let content = if mode == "hls-audio" {
            let mut piece = b"ID3     ".to_vec();
            piece.extend([0u8; 16]);
            piece.extend([0xff, 0xf1, 0x50, 0x80, 0x2e, 0x7f, 0xfc]);
            piece.repeat(64)
        } else {
            vec![0u8; 4096]
        };
        std::fs::write(&video, content).unwrap();
        if mode == "odd-lines" {
            // The path in a one-byte code page: every letter beyond ASCII one byte, not UTF-8.
            let mut line = b"MDMF ".to_vec();
            line.extend(
                video
                    .chars()
                    .map(|c| if c.is_ascii() { c as u8 } else { 0xde }),
            );
            line.push(b'\n');
            out_bytes(&line);
        } else {
            println!("MDMF {video}");
        }
    }
    ExitCode::SUCCESS
}

/// yt-dlp's choice of formats on page `info` for `selector`: a format id the page has, that one;
/// else every format of the page merged (two or more), or the only one. With `filename` from the
/// output `template`.
fn choice(info: &serde_json::Value, selector: &str, template: &str) -> serde_json::Value {
    let formats = info["formats"].as_array().cloned().unwrap_or_default();
    let mut chosen = info.clone();
    let one = formats
        .iter()
        .find(|f| f["format_id"].as_str() == Some(selector))
        .or((formats.len() == 1).then(|| &formats[0]));
    match one {
        Some(f) => {
            for (k, v) in f.as_object().unwrap() {
                chosen[k] = v.clone();
            }
        }
        None => {
            chosen["requested_formats"] = serde_json::Value::Array(formats.clone());
            chosen["ext"] = "mp4".into();
            chosen["format_id"] = formats
                .iter()
                .map(|f| f["format_id"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
                .join("+")
                .into();
        }
    }
    let ext = chosen["ext"].as_str().unwrap_or("mp4").to_owned();
    chosen["filename"] = template.replace("%(ext)s", &ext).into();
    chosen
}

/// A list of `n` videos as yt-dlp lists them: `-J` (flat, one entry) says what it is; flat
/// `-j` prints the entries in `--playlist-items`' range, a line each, a little at a time (as
/// YouTube's pages of 100 come). Every 7th is private.
fn fake_channel(tab: &str) -> ExitCode {
    let entry = |url: &str, title: &str| {
        format!(r#"{{"_type": "url", "ie_key": "YoutubeTab", "url": "{url}", "title": "{title}"}}"#)
    };
    match tab {
        "" => {
            let page = "https://www.youtube.com/@ddm-fake";
            // Each a list within the list, as YouTube's channels come.
            let tabs = ["videos", "shorts"].map(|t| {
                format!(
                    r#"{{"_type": "playlist", "title": "A fake channel - {t}", "webpage_url": "{page}/{t}", "entries": []}}"#
                )
            });
            println!(
                r#"{{"_type": "playlist", "title": "A fake channel", "channel": "A fake channel", "channel_id": "UC0123456789abcdefghijkl", "playlist_count": 2, "webpage_url": "{page}", "entries": [{}]}}"#,
                tabs.join(", ")
            );
        }
        "/playlists" => {
            for (n, title) in [(6, "The first course"), (40, "The second course")] {
                println!(
                    "{}",
                    entry(&format!("https://list.example/playlist/{n}"), title)
                );
            }
        }
        _ => {
            eprintln!("ERROR: [youtube:tab] @ddm-fake: This channel does not have a {tab} tab");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn fake_list(list: &str, whole: bool, items: Option<String>) -> ExitCode {
    let (kind, n) = list.split_once('/').unwrap_or((list, "0"));
    // `?fail=<i>`: the site stops answering at entry i (on a listing from the start only: listed
    // again from there, as after a pause, it goes on). `?lost=<i>`: its page from entry i comes
    // without videos, there too, of which yt-dlp only warns. `?hidden=<i>`: it lists none from
    // entry i on, and says nothing.
    let (n, way, at) = match n
        .split_once('?')
        .and_then(|(n, q)| Some((n, q.split_once('=')?)))
    {
        Some((n, (way, at))) => (n, way, at.parse::<u64>().ok()),
        None => (n, "", None),
    };
    let n: u64 = n.parse().unwrap_or(0);
    let count = if kind == "playlist" {
        format!(r#", "playlist_count": {n}"#)
    } else {
        String::new()
    };
    if whole {
        println!(r#"{{"_type": "playlist", "title": "A fake {kind}"{count}, "entries": []}}"#);
        return ExitCode::SUCCESS;
    }
    let (from, to) = items
        .as_deref()
        .and_then(|r| r.split_once(':'))
        .map(|(a, b)| (a.parse().unwrap_or(1), b.parse().unwrap_or(n)))
        .unwrap_or((1, n));
    for i in from..=to.min(n) {
        if way == "hidden" && at == Some(i) {
            return ExitCode::SUCCESS;
        }
        if way == "lost" && at == Some(i) && from == 1 {
            // Its warnings as it gives them, none when told not to.
            if !std::env::args().any(|a| a == "--no-warnings") {
                let said = "WARNING: [youtube:tab] Incomplete data received.";
                for n in 1..=3 {
                    eprintln!("{said} Retrying ({n}/3)...");
                }
                eprintln!("{said} Giving up after 3 retries");
            }
            return ExitCode::SUCCESS;
        }
        if way == "fail" && at == Some(i) && from == 1 {
            eprintln!(
                "ERROR: [youtube:tab] Unable to download API page: HTTP Error 429: Too Many Requests"
            );
            return ExitCode::FAILURE;
        }
        let title = if i % 7 == 0 {
            "[Private video]".to_owned()
        } else {
            format!("Video {i}")
        };
        println!(
            r#"{{"_type": "url", "url": "https://video.example/v{i}", "title": "{title}", "duration": {}, "playlist_index": {i}, "playlist_title": "A fake {kind}"{count}}}"#,
            60 + i % 600
        );
        if i % 100 == 0 {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    ExitCode::SUCCESS
}
