use super::*;

const SUMS: &[u8] = include_bytes!("../../tests/fixtures/gallery-dl-SHA256SUMS");
const SIG: &[u8] = include_bytes!("../../tests/fixtures/gallery-dl-SHA256SUMS.sig");

#[test]
fn a_real_release_list_is_signed_by_the_pinned_key() {
    assert!(signed_by_gallery_dl(SUMS, SIG));
    let mut forged = SUMS.to_vec();
    forged[0] = if forged[0] == b'0' { b'1' } else { b'0' };
    assert!(!signed_by_gallery_dl(&forged, SIG));
    // Each key signs for itself only.
    assert!(!crate::signed_by_ytdlp(SUMS, SIG));
    let sums = String::from_utf8_lossy(SUMS);
    assert_eq!(
        hex::encode(crate::sum_for(&sums, "gallery-dl.exe").unwrap()),
        "4dda3f14efbc8a8e616af1fc7e1e88d795995326b47692453e620117254dec18"
    );
}

/// #236: each release gets only the options it accepts, as found by asking every release
/// from 1.17 to 1.30 (Ubuntu 24.04's 1.26.9 refused `--no-input`).
#[test]
fn each_release_gets_only_the_options_it_accepts() {
    let accepts = |v: &str| {
        let a = Accepts::of(v);
        (a.no_input, a.user_agent)
    };
    assert_eq!(accepts("1.20.0"), (false, false));
    assert_eq!(accepts("1.23.5"), (false, false));
    assert_eq!(accepts("1.24.0"), (false, true));
    assert_eq!(accepts("1.26.9"), (false, true));
    assert_eq!(accepts("1.27.0"), (false, true));
    assert_eq!(accepts("1.27.1"), (true, true));
    assert_eq!(accepts("1.32.19"), (true, true));
    assert_eq!(accepts("1.31.0-dev"), (true, true));
    assert_eq!(accepts("2.0"), (true, true));
    // One that can't be read: as recent as DDM's own.
    assert_eq!(accepts("unknown"), (true, true));
    // The system's, not asked (#571): what every release from 1.20.0 accepts.
    assert_eq!(accepts("system"), (false, false));
    // #769: the files' list for DDM's engine from `--print` (1.27.7) on; the system's is
    // asked for it too (one that refuses the options downloads the files itself).
    let listing = |v: &str| Accepts::of(v).listing;
    assert!(!listing("1.20.5") && !listing("1.26.9") && !listing("1.27.6"));
    assert!(listing("1.27.7") && listing("1.29.7") && listing("1.31.0-dev"));
    assert!(listing("unknown") && listing("system"));
    assert!(!too_old("system"));
    assert!(too_old("1.17.0") && too_old("1.19.3") && too_old("0.9"));
    assert!(!too_old("1.20.0") && !too_old("1.26.9") && !too_old("unknown"));

    let args = |v: &str| -> Vec<String> {
        let tool = Installed {
            version: v.into(),
            exe: "gallery-dl".into(),
        };
        proc::gallery_dl(&tool, &["--sleep".into(), "1".into()], "https://x.test/g")
            .unwrap()
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    };
    assert_eq!(
        args("1.26.9"),
        [
            "--sleep",
            "1",
            "--ignore-config",
            "-o",
            "output.stdout=utf-8",
            "-o",
            "output.stderr=utf-8",
            "--",
            "https://x.test/g"
        ]
    );
    assert_eq!(
        args("1.27.1"),
        [
            "--sleep",
            "1",
            "--ignore-config",
            "-o",
            "output.stdout=utf-8",
            "-o",
            "output.stderr=utf-8",
            "--no-input",
            "--",
            "https://x.test/g"
        ]
    );
}

/// The browser's User-Agent (else DDM's) and cookies, as each release takes them.
#[test]
fn the_browsers_context_as_each_release_takes_it() {
    let theirs = || -> Vec<String> {
        [
            "--referer",
            "https://x.test/",
            "--user-agent",
            "Firefox/150",
            "--cookies",
            "/c.txt",
        ]
        .map(String::from)
        .to_vec()
    };
    let new = Accepts::of("1.30.0");
    let old = Accepts::of("1.20.5");
    assert_eq!(
        browser_args(theirs(), new),
        ["--cookies", "/c.txt", "--user-agent", "Firefox/150"]
    );
    assert_eq!(
        browser_args(theirs(), old),
        ["--cookies", "/c.txt", "-o", "user-agent=Firefox/150"]
    );
    assert_eq!(browser_args(Vec::new(), new), ["--user-agent", USER_AGENT]);
    assert_eq!(
        browser_args(Vec::new(), old),
        ["-o".to_owned(), format!("user-agent={USER_AGENT}")]
    );
}

/// A gallery-dl chosen before #236 checked, too old for DDM: DDM's own copy instead.
#[test]
fn a_chosen_release_too_old_gives_way_to_mdms_own() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("old-gallery-dl");
    std::fs::write(&exe, b"x").unwrap();
    let json = serde_json::json!({ "gallery-dl": { "version": "1.17.0", "exe": exe } });
    std::fs::write(dir.path().join("programs.json"), json.to_string()).unwrap();
    // Not the old one: on Linux and macOS a gallery-dl the system has may stand in (#571).
    assert!(
        installed(dir.path()).is_none_or(|i| i.version != "1.17.0"),
        "not the old one"
    );
    assert_eq!(
        chosen_too_old(dir.path()).map(|i| i.version).as_deref(),
        Some("1.17.0")
    );
    let own = crate::put(
        dir.path(),
        "gallery-dl",
        "1.32.19",
        asset().unwrap_or("gallery-dl"),
        b"x",
        "https://x/",
    )
    .unwrap();
    assert_eq!(installed(dir.path()), Some(own));
}

#[test]
fn its_lines_are_files_saved_or_already_there() {
    let saved = if cfg!(windows) {
        r"C:\Users\x\Pictures\wikimediacommons\Birds\Rhea (de11b288).jpg"
    } else {
        "/home/x/Pictures/wikimediacommons/Birds/Rhea (de11b288).jpg"
    };
    assert_eq!(
        parse_line(&format!("{saved}\r\n")),
        Some(Line::Saved(PathBuf::from(saved)))
    );
    assert_eq!(
        parse_line(&format!("# {saved}")),
        Some(Line::There(PathBuf::from(saved)))
    );
    assert_eq!(parse_line("[wikimedia][info] something"), None);
    assert_eq!(parse_line(""), None);
}

#[test]
fn a_long_output_is_counted_without_holding_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.jpg");
    let json = |s: &str| serde_json::to_string(s).unwrap();
    let mut text = String::new();
    for i in 0..5000 {
        let url = format!("https://upload.example/{i}.jpg");
        text.push_str(&format!(
            "MDMG\t{}\t{}\t\"jpg\"\tnull\n{}\n# {}\n",
            json(&url),
            json(&file.to_string_lossy()),
            file.display(),
            file.display()
        ));
    }
    // A line far longer than any path or listing is skipped to its end, whatever it holds.
    text.push_str(&format!("# {}", "x".repeat(200_000)));
    text.push('\n');
    text.push_str(&format!("{}\n", file.display()));
    let (mut listed, mut saved, mut there) = (0, 0, 0);
    lines(text.as_bytes(), |l| match l {
        Line::Listed(l) => {
            assert_eq!(l.path, file);
            listed += 1;
        }
        Line::Saved(p) => {
            assert_eq!(p, file);
            saved += 1;
        }
        Line::There(p) => {
            assert_eq!(p, file);
            there += 1;
        }
    });
    assert_eq!((listed, saved, there), (5000, 5001, 5000));
}

/// The path gallery-dl gives a file, for its place in the gallery's folder.
fn sample(folder: &Path, name: &str) -> PathBuf {
    folder.join(name)
}

/// A listing line as gallery-dl's `--print` writes it ([`LISTED`]): each field as JSON
/// (`json.dumps`: non-ASCII letters escaped, a path's backslashes doubled).
fn printed(url: &str, path: &Path, ext: Option<&str>, headers: &str) -> String {
    let ascii = |s: &str| {
        s.chars()
            .map(|c| match c {
                '"' => "\\\"".to_owned(),
                '\\' => "\\\\".to_owned(),
                c if c.is_ascii() && !c.is_ascii_control() => c.to_string(),
                c => c
                    .encode_utf16(&mut [0u16; 2])
                    .iter()
                    .map(|u| format!("\\u{u:04x}"))
                    .collect(),
            })
            .collect::<String>()
    };
    let text = |s: &str| format!("\"{}\"", ascii(s));
    format!(
        "MDMG\t{}\t{}\t{}\t{headers}\n",
        text(url),
        text(&path.to_string_lossy()),
        ext.map_or_else(|| "null".to_owned(), text)
    )
}

/// #769: gallery-dl's listing as `--print` writes it for a gallery's files (a Wikimedia
/// Commons picture with a name of its site's, one whose extractor wants a header of its own,
/// a video it hands to yt-dlp, a text, one whose type comes from the server): each one's
/// address, place and headers, and which DDM's engine downloads.
#[test]
fn its_listing_says_each_files_address_place_and_headers() {
    let folder = if cfg!(windows) {
        PathBuf::from(r"C:\Users\x\Downloads\commons.wikimedia.org - Category_Birds")
    } else {
        PathBuf::from("/home/x/Downloads/commons.wikimedia.org - Category_Birds")
    };
    let page = Url::parse("https://commons.wikimedia.org/wiki/Category:Birds").unwrap();
    let rhea = sample(&folder, "Rhea americana – Nandú (de11b288).jpg");
    let line = printed(
        "https://upload.wikimedia.org/wikipedia/commons/a/a5/Rhea_americana.jpg",
        &rhea,
        Some("jpg"),
        "null",
    );
    let Some(Line::Listed(l)) = parse_line(&line) else {
        panic!("{line}")
    };
    assert_eq!(l.path, rhea, "letters beyond ASCII come back as they were");
    assert_eq!(l.extension, "jpg");
    assert!(l.headers.is_empty());
    let f = classify(&l, &folder, &page).unwrap();
    assert_eq!(f.dest, rhea);
    assert_eq!(
        f.url.as_str(),
        "https://upload.wikimedia.org/wikipedia/commons/a/a5/Rhea_americana.jpg"
    );
    // The site as the page the file comes from, as gallery-dl's requests say.
    assert_eq!(
        f.headers,
        [(
            "Referer".to_owned(),
            "https://commons.wikimedia.org/".to_owned()
        )]
    );

    // Headers of its extractor's own (`_http_headers`): kept, its Referer the only one.
    let clip = sample(&folder, "clip-4f2a.mp4");
    let line = printed(
        "https://media-files9.bunkr.example/clip-4f2a.mp4",
        &clip,
        Some("mp4"),
        r#"{"Referer": "https://bunkr.example/", "Accept": "video/*", "X-Bad": 1}"#,
    );
    let Some(Line::Listed(l)) = parse_line(&line) else {
        panic!("{line}")
    };
    let f = classify(&l, &folder, &page).unwrap();
    assert_eq!(f.dest, clip);
    assert!(
        f.headers
            .contains(&("Referer".into(), "https://bunkr.example/".into()))
    );
    assert!(f.headers.contains(&("Accept".into(), "video/*".into())));
    assert_eq!(f.headers.len(), 2, "a header that isn't text is left out");

    // What stays gallery-dl's: a video it hands to yt-dlp (no extension of its own until
    // then), a text it writes, an address of another kind, a type the server tells.
    let theirs = |url: &str, name: &str, ext: Option<&str>| {
        let line = printed(url, &sample(&folder, name), ext, "None");
        let Some(Line::Listed(l)) = parse_line(&line) else {
            panic!("{line}")
        };
        classify(&l, &folder, &page).unwrap_err()
    };
    assert_eq!(
        theirs(
            "ytdl:https://twitter.com/i/web/status/1790000000000000000",
            "twitter_1790000000000000000_1",
            None
        ),
        Why::Delegated
    );
    assert_eq!(
        theirs("text:A caption of the post", "post-12.txt", Some("txt")),
        Why::Text
    );
    assert_eq!(
        theirs("ftp://files.example/a.jpg", "a.jpg", Some("jpg")),
        Why::Scheme("ftp".into())
    );
    assert_eq!(
        theirs("https://cdn.example/media/12", "12", None),
        Why::NoExtension
    );

    // A release without `url-metadata` / `path-metadata` writes `None`: no listing, so its
    // path line alone says the file (gallery-dl downloads it).
    assert_eq!(parse_line("MDMG\tNone\tNone\t\"jpg\"\tNone"), None);
    assert_eq!(parse_line("MDMG\tnull\tnull\tnull\tnull\r\n"), None);
}

/// A listed file's place is in the gallery's folder: gallery-dl's own path in it (letter
/// case aside on Windows), else its name there; never one that climbs out.
#[test]
fn a_listed_file_stays_in_the_gallerys_folder() {
    let folder = if cfg!(windows) {
        PathBuf::from(r"C:\Users\x\Gal")
    } else {
        PathBuf::from("/home/x/Gal")
    };
    assert_eq!(
        within(&folder, &folder.join("a.jpg")),
        Some(folder.join("a.jpg"))
    );
    assert_eq!(
        within(&folder, &folder.join("sub").join("b.png")),
        Some(folder.join("sub").join("b.png")),
        "a sub-folder of gallery-dl's"
    );
    let elsewhere = folder.parent().unwrap().join("Other").join("c.jpg");
    assert_eq!(within(&folder, &elsewhere), Some(folder.join("c.jpg")));
    assert_eq!(within(&folder, &folder.join("..").join("d.jpg")), None);
    assert_eq!(within(&folder, &folder), None);
    if cfg!(windows) {
        assert_eq!(
            within(&folder, Path::new(r"c:\users\X\gal\e.jpg")),
            Some(folder.join("e.jpg"))
        );
        assert_eq!(
            within(&folder, Path::new(r"\\?\C:\Users\x\Gal\f.jpg")),
            Some(folder.join("f.jpg"))
        );
        // Names Windows doesn't keep as written: another stream of a file, a dot or a
        // space at the end, a device's (in a sub-folder too).
        for odd in [
            "h.jpg:hidden",
            "i.jpg.",
            "j.jpg ",
            "CON.jpg",
            "nul",
            "com1.png",
            "Lpt9 .gif",
            "COM0.jpg",
            "COM\u{b9}.jpg",
        ] {
            assert_eq!(within(&folder, &folder.join(odd)), None, "{odd}");
        }
        assert_eq!(within(&folder, &folder.join("aux").join("k.jpg")), None);
        for fine in ["COM10.jpg", "console.jpg", "a.b.jpg", "lpt.png"] {
            assert_eq!(
                within(&folder, &folder.join(fine)),
                Some(folder.join(fine)),
                "{fine}"
            );
        }
    }
    // Listed outside it in a way that can't be placed: gallery-dl's to download.
    let page = Url::parse("https://x.example/g").unwrap();
    let l = Listed {
        url: "https://x.example/g.jpg".into(),
        path: folder.join("..").join("g.jpg"),
        extension: "jpg".into(),
        headers: Vec::new(),
    };
    assert_eq!(classify(&l, &folder, &page), Err(Why::Outside));
}

/// #769: the listing's arguments: the gallery's folder, nothing downloaded, the format
/// `--print` writes after each file's path is made, both spellings of the metadata options,
/// at most so many files; and no `--sleep`, which would wait a second for each file listed.
#[test]
fn the_listing_asks_for_each_files_address_and_place() {
    let folder = Path::new("/g/Birds");
    let a = listing_args(
        folder,
        &Ask {
            limit: Some(30),
            rate: Some(1000),
        },
    );
    assert_eq!(
        a,
        [
            "--directory",
            "/g/Birds",
            "--no-download",
            "--print",
            "file:MDMG\t{gdl_url!j}\t{gdl_path.path!j}\t{extension!j}\t{_http_headers!j}",
            "-o",
            "url-metadata=gdl_url",
            "-o",
            "metadata-url=gdl_url",
            "-o",
            "path-metadata=gdl_path",
            "-o",
            "metadata-path=gdl_path",
            "--range",
            "1-30",
        ]
    );
    // gallery-dl downloading itself: today's arguments, its limit at the start.
    assert_eq!(
        download_args(folder, &Ask::default(), Some(2048)),
        [
            "--directory",
            "/g/Birds",
            "--sleep",
            "1",
            "--limit-rate",
            "2048"
        ]
    );
}

#[test]
fn a_gallery_is_named_by_its_address() {
    let u = |s: &str| url::Url::parse(s).unwrap();
    assert_eq!(
        name_of(&u(
            "https://commons.wikimedia.org/wiki/Category:Featured_pictures_of_birds"
        )),
        "commons.wikimedia.org - Category_Featured pictures of birds"
    );
    assert_eq!(
        name_of(&u(
            "https://www.flickr.com/photos/nasawebbtelescope/albums/72177720313923911/"
        )),
        "flickr.com - 72177720313923911"
    );
    assert_eq!(name_of(&u("https://imgur.com/")), "imgur.com");
}

#[test]
fn installs_go_in_their_own_folder() {
    let dir = tempfile::tempdir().unwrap();
    let name = asset().unwrap_or("gallery-dl");
    let now = crate::put(
        dir.path(),
        "gallery-dl",
        "1.32.19",
        name,
        b"x",
        "https://x/",
    )
    .unwrap();
    assert_eq!(installed(dir.path()), Some(now));
    assert!(crate::own_ytdlp(dir.path()).is_none(), "not yt-dlp's");
}
