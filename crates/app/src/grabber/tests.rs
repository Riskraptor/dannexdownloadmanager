use std::path::{Path, PathBuf};

use super::link::{Answer, better_name, file_like};
use super::lookup::{CHECKS, CHECKS_PER_HOST};
use super::shown::natural;
use super::*;

mod pages;
mod tabs;

fn link(url: &str, referer: Option<&str>) -> Imported {
    Imported {
        url: url.into(),
        referer: referer.map(str::to_owned),
        ..Default::default()
    }
}

fn grabber() -> Grabber {
    Grabber::new(PathBuf::from("D:\\dl"), Vec::new(), true)
}

fn info(name: &str, at: &str, size: Option<u64>) -> mdm_engine::ProbeInfo {
    mdm_engine::ProbeInfo {
        final_url: at.parse().unwrap(),
        size,
        file_name: name.into(),
        server: None,
    }
}

/// The names of the links shown, in the rows' order (a split archive's row as `[name]`).
fn shown_names(g: &mut Grabber) -> Vec<String> {
    let rows = g.rows().to_vec();
    rows.into_iter()
        .map(|r| match r {
            Row::Link(i) => g.links[i].name.clone(),
            Row::Set(k) => format!("[{}]", g.sets[k].name),
            Row::Site(k) => format!("<{}>", g.sites[k].name),
        })
        .collect()
}

/// Answer link `i`'s look-up as a server would.
fn answer(g: &mut Grabber, i: usize, a: Answer) {
    g.checking(i);
    g.answers().send((i, a)).unwrap();
    g.tick(None);
}

/// The root cause of "each link in its own folder": a page's links from the browser all have
/// the page as their referer, but a lone `.rar` (an old-style set's volume 1 to mdm-extract)
/// and each page of an IDM export were packages of their own, each with a folder. Now they are
/// one plain list, each file to its own category's folder.
#[test]
fn one_page_is_one_plain_list() {
    let page = Some("https://www.softsite.test/category/games?page=2");
    let mut g = grabber();
    g.add(
        [
            "https://www.softsite.test/files/game-one.rar",
            "https://www.softsite.test/files/game-two.rar",
            "https://dl.softsite.test/files/tool.zip",
            "https://www.softsite.test/files/game-three.rar",
            "https://www.softsite.test/files/manual.pdf",
            "https://www.softsite.test/files/big.7z.001",
        ]
        .iter()
        .map(|u| link(u, page))
        .collect(),
        "Links from the browser".into(),
        |_| false,
    );
    assert!(g.rows().iter().all(|r| matches!(r, Row::Link(_))));
    assert_eq!(g.rows().len(), 6);
    let ef2 = "<\r\nhttps://cdn.softsite.test/a.zip\r\nreferer: https://www.softsite.test/get/a\r\n>\r\n\
               <\r\nhttps://cdn.softsite.test/b.zip\r\nreferer: https://www.softsite.test/get/b\r\n>\r\n\
               <\r\nhttps://cdn.softsite.test/c.pdf\r\nreferer: https://www.softsite.test/get/c\r\n>\r\n";
    g.add(crate::transfer::import(ef2), "list.ef2".into(), |_| false);
    assert_eq!(g.rows().len(), 9);
    assert!(g.rows().iter().all(|r| matches!(r, Row::Link(_))));
    let picked = g.picked();
    assert_eq!(picked.folder, None, "each file to its category's folder");
    assert!(picked.sets.is_empty());
    let cat = |name: &str| {
        picked
            .links
            .iter()
            .find(|l| l.name == name)
            .unwrap()
            .category
    };
    assert_eq!(cat("manual.pdf"), Category::of("manual.pdf"));
    assert_eq!(cat("game-one.rar"), Category::of("game-one.rar"));
    assert_ne!(cat("manual.pdf"), cat("game-one.rar"));
}

/// A split archive's volumes (two at least) are one row, ticked together, extracted when done,
/// all in one folder; the same names on another host are another archive.
#[test]
fn split_archive_volumes_are_one_row() {
    let mut g = grabber();
    g.add(
        vec![
            link("https://cdn.site.org/Movie.part1.rar", None),
            link("https://site.org/notes.txt", None),
            link("https://cdn.site.org/movie.PART3.rar", None),
            link("https://cdn.site.org/movie.part2.rar#x", None),
            link("https://other.org/x.7z.002", None),
            link("https://other.org/x.7z.001", None),
            link("https://other.org/old.r00", None),
            link("https://other.org/old.rar", None),
            link("https://b.org/Movie.part4.rar", None),
        ],
        String::new(),
        |_| false,
    );
    assert_eq!(
        shown_names(&mut g),
        [
            "[Movie]",
            "Movie.part1.rar",
            "movie.part2.rar",
            "movie.PART3.rar",
            "notes.txt",
            "[x]",
            "x.7z.001",
            "x.7z.002",
            "[old]",
            "old.rar",
            "old.r00",
            "Movie.part4.rar",
        ]
    );
    assert!(g.sets.iter().all(|s| s.extract));
    // One folder for every volume: `old.r00` and `x.7z.001` go where their archive does.
    let picked = g.picked();
    let cat = |n: &str| picked.links.iter().find(|l| l.name == n).unwrap().category;
    assert_eq!(cat("old.r00"), cat("old.rar"));
    assert_eq!(cat("x.7z.001"), Category::of("x.7z"));
    assert_eq!(picked.sets.len(), 3);
    // Its box ticks or unticks them all; closed, its volumes hide.
    g.tick_row(Row::Set(0));
    assert_eq!(g.summary().0, 6);
    assert_eq!(g.counts_now(Row::Set(0)).ticked(), Some(false));
    g.toggle_link(0);
    g.rows();
    assert_eq!(g.counts_now(Row::Set(0)).ticked(), None);
    g.flip_row(Row::Set(0));
    assert!(!g.rows().contains(&Row::Link(0)));
    g.set_extract(0, false);
    let picked = g.picked();
    let movie = picked.sets.iter().find(|s| s.name == "Movie").unwrap();
    assert!(!movie.extract);
}

/// The real name: the server's (Content-Disposition), else the address it ended at when that
/// names a file; a CDN's nameless address never replaces a good one.
#[test]
fn names_come_from_the_server() {
    let named = info("Report 2026.pdf", "https://x.org/dl", Some(9));
    assert_eq!(better_name("download", &named), "Report 2026.pdf");
    let moved = info("real.zip", "https://cdn.x.org/real.zip", None);
    assert_eq!(better_name("redirect", &moved), "real.zip");
    let hashed = info("9f3c2a", "https://cdn.x.org/9f3c2a?token=1", None);
    assert_eq!(better_name("holiday.zip", &hashed), "holiday.zip");
    assert_eq!(better_name("view.php", &hashed), "9f3c2a");
    assert!(file_like("a.zip") && !file_like("a.php") && !file_like("download"));
}

/// Web pages hide (and are never ticked); a link whose name is no file's hides until its
/// look-up finds a file behind it, then shows ticked under the server's name.
#[test]
fn web_pages_hide_and_files_behind_links_show() {
    let mut g = grabber();
    g.add(
        vec![
            link("https://s.org/index.html", Some("https://s.org/")),
            link("https://s.org/a.zip", Some("https://s.org/")),
            link("https://s.org/download?id=5", Some("https://s.org/")),
            link("https://s.org/about", Some("https://s.org/")),
        ],
        String::new(),
        |_| false,
    );
    assert_eq!(shown_names(&mut g), ["a.zip"]);
    answer(
        &mut g,
        2,
        Ok(info("Fonts.zip", "https://s.org/download?id=5", Some(10))),
    );
    answer(&mut g, 3, Err(LinkState::Page));
    assert_eq!(shown_names(&mut g), ["a.zip", "Fonts.zip"]);
    assert_eq!(g.summary().0, 2);
    g.set_hide_pages(false);
    assert_eq!(g.rows().len(), 4);
    assert_eq!(g.summary().0, 2, "pages shown are left unticked");
    assert_eq!(g.picked().links.len(), 2);
}

/// A link the server says isn't there is unticked; ticked by hand, it stays ticked.
#[test]
fn offline_links_are_unticked_unless_ticked_by_hand() {
    let mut g = grabber();
    g.add(
        vec![
            link("https://a.org/x.zip", None),
            link("https://a.org/y.zip", None),
        ],
        String::new(),
        |_| false,
    );
    g.toggle_link(1);
    g.toggle_link(1);
    for i in 0..2 {
        answer(&mut g, i, Err(LinkState::Offline(404)));
    }
    assert_eq!(g.summary().0, 1, "y.zip was ticked by hand");
    assert!(!g.links[0].on && g.links[1].on);
    assert_eq!(state_text(&g.links[0].state), "Offline (404)");
}

/// The same file twice is shown once: two links ending at one address, or one name of one size
/// on two hosts; another size, or a size not known, is another file.
#[test]
fn the_same_file_twice_is_shown_once() {
    let mut g = grabber();
    g.add(
        vec![
            link("https://a.org/manual.pdf", None),
            link("https://mirror.org/Manual.PDF", None),
            link("https://b.org/manual.pdf?x=1", None),
            link("https://a.org/get?f=manual", None),
            link("https://c.org/manual.pdf", None),
        ],
        String::new(),
        |_| false,
    );
    assert_eq!(g.rows().len(), 4, "sizes not known yet: four files");
    answer(
        &mut g,
        0,
        Ok(info("manual.pdf", "https://a.org/manual.pdf", Some(100))),
    );
    answer(
        &mut g,
        1,
        Ok(info(
            "Manual.PDF",
            "https://mirror.org/Manual.PDF",
            Some(100),
        )),
    );
    answer(
        &mut g,
        2,
        Ok(info(
            "manual.pdf",
            "https://b.org/manual.pdf?x=1",
            Some(999),
        )),
    );
    answer(
        &mut g,
        3,
        Ok(info("manual.pdf", "https://a.org/manual.pdf", None)),
    );
    let rows = g.rows().to_vec();
    assert_eq!(
        rows,
        [Row::Link(0), Row::Link(2), Row::Link(4)],
        "the mirror's copy and the redirect to it are the first one"
    );
    assert_eq!(g.links[1].dup_of, Some(0));
    assert_eq!(g.links[3].dup_of, Some(0));
    assert!(!g.links[1].on);
    assert_eq!(g.picked().links.len(), 3);
    assert_eq!(g.summary().1, 3);
}

/// Look-ups go a few at a time from one host, links named as files first; an answer frees its
/// place.
#[test]
fn checks_are_limited_files_first() {
    let mut g = grabber();
    let many: Vec<Imported> = (0..10)
        .map(|k| link(&format!("https://one.org/page{k}"), None))
        .chain((0..20).map(|k| link(&format!("https://one.org/f{k}.bin"), None)))
        .chain((0..30).map(|k| link(&format!("https://h{k}.org/f.bin"), None)))
        .collect();
    g.add(many, String::new(), |_| false);
    let first = g.next_checks();
    assert_eq!(first.len(), CHECKS);
    let one: Vec<&Url> = first
        .iter()
        .map(|(_, u, _)| u)
        .filter(|u| u.host_str() == Some("one.org"))
        .collect();
    assert_eq!(one.len(), CHECKS_PER_HOST);
    assert!(
        one.iter().all(|u| u.path().ends_with(".bin")),
        "files first"
    );
    for (i, _, _) in &first {
        g.checking(*i);
    }
    assert!(g.next_checks().is_empty());
    let (i, _, _) = &first[0];
    g.answers()
        .send((
            *i,
            Ok(info("real-name.bin", "https://one.org/x", Some(4096))),
        ))
        .unwrap();
    g.tick(None);
    assert_eq!(g.links[*i].name, "real-name.bin");
    assert_eq!(g.links[*i].size, Some(4096));
    assert_eq!(g.look_ups().0, 1);
    assert_eq!(g.next_checks().len(), 1);
}

/// Filters by kind and the search box; ticking what is shown.
#[test]
fn kinds_filter_search_and_tick() {
    let mut g = grabber();
    g.add(
        vec![
            Imported {
                url: "https://a.org/clip.mp4".into(),
                text: "Holiday clip".into(),
                ..Default::default()
            },
            link("https://a.org/song.flac", None),
            link("https://a.org/pic.JPG", None),
            link("https://a.org/b.zip", None),
            link("https://a.org/setup.msi", None),
            link("https://a.org/notes.pdf", None),
            link("https://a.org/data.bin2", None),
        ],
        String::new(),
        |_| false,
    );
    let kinds: Vec<Kind> = g.links.iter().map(|l| l.kind).collect();
    assert_eq!(
        kinds,
        [
            Kind::Video,
            Kind::Audio,
            Kind::Image,
            Kind::Archive,
            Kind::Program,
            Kind::Document,
            Kind::Other
        ]
    );
    assert_eq!(g.kind_counts(), [1, 1, 1, 1, 1, 1, 1, 0]);
    g.set_filter(Some(Kind::Video));
    assert_eq!(g.rows(), [Row::Link(0)]);
    g.tick_shown(false);
    assert_eq!(g.summary().0, 6, "only the clip was shown");
    g.set_filter(None);
    g.set_search("holiday".into());
    assert_eq!(g.rows(), [Row::Link(0)], "found by its text");
    g.set_search(String::new());
    g.invert_shown();
    assert_eq!(g.summary().0, 1);
    // A page's pictures without its icons: by size, as each one's is known.
    g.set_filter(Some(Kind::Image));
    g.set_search(">100 kb".into());
    assert!(g.rows().is_empty(), "its size isn't known yet");
    let at = "https://a.org/pic.JPG";
    answer(&mut g, 2, Ok(info("pic.JPG", at, Some(200 * 1024))));
    assert_eq!(g.rows(), [Row::Link(2)]);
    g.set_search(">1 mb".into());
    assert!(g.rows().is_empty());
    g.set_search(String::new());
    g.set_filter(None);
    g.tick_shown(true);
    assert_eq!(g.summary(), (7, 7, 200 * 1024, 6));
}

#[test]
fn sorted_by_any_column_and_back_to_the_page_order() {
    let mut g = grabber();
    g.add(
        vec![
            link("https://c.org/part10.zip", None),
            link("https://a.org/part2.zip", None),
            link("https://b.org/Part1.zip", None),
        ],
        String::new(),
        |_| false,
    );
    g.sort_by(Col::Name);
    assert_eq!(
        shown_names(&mut g),
        ["Part1.zip", "part2.zip", "part10.zip"]
    );
    g.sort_by(Col::Name);
    assert_eq!(
        shown_names(&mut g),
        ["part10.zip", "part2.zip", "Part1.zip"]
    );
    g.sort_by(Col::Name);
    assert_eq!(g.sort, None);
    assert_eq!(
        shown_names(&mut g),
        ["part10.zip", "part2.zip", "Part1.zip"]
    );
    g.sort_by(Col::Address);
    assert_eq!(
        shown_names(&mut g),
        ["part2.zip", "Part1.zip", "part10.zip"]
    );
    for (i, size) in [(0, 30), (1, 10)] {
        let at = g.links[i].url.to_string();
        let name = g.links[i].name.clone();
        answer(&mut g, i, Ok(info(&name, &at, Some(size))));
    }
    g.sort = None;
    g.sort_by(Col::Size);
    assert_eq!(
        shown_names(&mut g),
        ["part2.zip", "part10.zip", "Part1.zip"]
    );
    g.sort_by(Col::Size);
    assert_eq!(
        shown_names(&mut g),
        ["part10.zip", "part2.zip", "Part1.zip"],
        "an unknown size stays last"
    );
}

/// Grouped by site on demand: a row per site, its box ticking its links.
#[test]
fn grouped_by_site_on_demand() {
    let mut g = grabber();
    g.add(
        vec![
            link("https://www.a.org/1.zip", None),
            link("https://b.org/2.zip", None),
            link("https://a.org/3.zip", None),
        ],
        String::new(),
        |_| false,
    );
    g.set_grouped(true);
    assert_eq!(
        shown_names(&mut g),
        ["<a.org>", "1.zip", "3.zip", "<b.org>", "2.zip"]
    );
    g.tick_row(Row::Site(0));
    assert_eq!(g.summary().0, 1);
    g.flip_row(Row::Site(0));
    assert_eq!(shown_names(&mut g), ["<a.org>", "<b.org>", "2.zip"]);
    g.remove(Row::Site(1));
    assert_eq!(shown_names(&mut g), ["<a.org>"]);
}

/// "Save all to": every file to that folder, the disk asked there.
#[test]
fn save_all_to_one_folder() {
    let mut g = grabber();
    g.add(
        vec![
            link("https://a.org/x.pdf", None),
            link("https://a.org/y.exe", None),
        ],
        String::new(),
        |_| false,
    );
    assert_eq!(g.picked().folder, None);
    g.save_all = true;
    // A folder of the system the test runs on ("E:\\Mine" is a relative name on Linux).
    let mine = std::env::temp_dir().join("Mine");
    g.save_to = mine.to_string_lossy().into_owned();
    g.save_all_changed();
    assert_eq!(g.picked().folder, Some(mine));
    g.save_to = "  ".into();
    assert_eq!(g.picked().folder, None, "an empty box: each to its own");
}

/// IDM's export file through Tasks → Import: every download keeps its referrer, cookies and
/// User-Agent, as the browser's links keep theirs.
#[test]
fn an_idm_export_file_keeps_its_request_context() {
    let ef2 = "<\r\nhttps://files.example.org/setup.exe\r\nreferer: https://example.org/get\r\n\
               cookie: sid=42; theme=dark\r\nUser-Agent: Mozilla/5.0 Test\r\n>\r\n\
               <\r\nhttps://files.example.org/manual.pdf\r\nreferer: https://example.org/get\r\n\
               cookie: sid=42\r\n>\r\n<\r\nhttps://other.org/song.mp3\r\n>\r\n";
    let found = crate::transfer::import(ef2);
    assert_eq!(found.len(), 3);
    let mut g = grabber();
    g.add(found, "list.ef2".into(), |_| false);
    let picked = g.picked();
    assert_eq!(picked.links.len(), 3);
    let setup = &picked.links.iter().find(|l| l.name == "setup.exe").unwrap();
    assert_eq!(
        setup.found.referer.as_deref(),
        Some("https://example.org/get")
    );
    assert_eq!(setup.found.cookies.as_deref(), Some("sid=42; theme=dark"));
    assert_eq!(setup.found.user_agent.as_deref(), Some("Mozilla/5.0 Test"));
    assert!(!setup.named, "not looked up: the address's guess");
}

/// Links in the download list already come unticked; a link sent twice is added once.
#[test]
fn known_and_repeated_links() {
    let mut g = grabber();
    g.add(
        vec![
            link("https://a.org/x.zip", None),
            link("https://a.org/x.zip#again", None),
            link("https://known.org/k.zip", None),
        ],
        String::new(),
        |u| u.host_str() == Some("known.org"),
    );
    assert_eq!(g.links.len(), 2);
    assert!(g.links[1].known() && !g.links[1].on);
    assert_eq!(g.next_checks().len(), 1, "a known link isn't looked up");
    assert_eq!(g.summary(), (1, 2, 0, 1));
}

/// Thousands of links: added, shown, sorted, searched and ticked without delay.
#[test]
fn thousands_of_links_are_quick() {
    let mut g = grabber();
    let page = Some("https://big.org/list");
    let many: Vec<Imported> = (0..20_000)
        .map(|k| link(&format!("https://cdn{}.big.org/file{k}.zip", k % 7), page))
        .collect();
    let t = std::time::Instant::now();
    g.add(many, String::new(), |_| false);
    assert_eq!(g.rows().len(), 20_000);
    g.sort_by(Col::Name);
    g.rows();
    g.tick_shown(false);
    assert_eq!(g.summary().0, 0);
    g.set_search("file19".into());
    assert_eq!(g.rows().len(), 1 + 10 + 100 + 1000);
    g.set_grouped(true);
    assert_eq!(g.rows().len(), 1111 + 7);
    let took = t.elapsed();
    assert!(took < std::time::Duration::from_secs(3), "{took:?}");
}

#[test]
fn names_sort_naturally() {
    let mut names = ["b10", "B2", "a", "b1", "b02x"];
    names.sort_by(|a, b| natural(a, b));
    assert_eq!(names, ["a", "b1", "B2", "b02x", "b10"]);
}

#[test]
fn links_are_taken_out() {
    let mut g = grabber();
    g.add(
        vec![
            link("https://a.org/x.zip", None),
            link("https://a.org/y.zip", None),
        ],
        String::new(),
        |_| false,
    );
    g.remove(Row::Link(0));
    assert_eq!(g.summary(), (1, 1, 0, 1));
    assert_eq!(g.picked().links.len(), 1);
    g.remove(Row::Link(1));
    assert!(g.picked().links.is_empty());
    assert!(g.rows().is_empty());
}

/// The made-up pages draw as the docs show them: a split archive's row, the mirror's manual
/// shown once, the web page hidden, the 404 unticked.
#[test]
fn the_sample_is_as_the_docs_show() {
    let mut g = grabber();
    g.sample();
    let names = shown_names(&mut g);
    assert_eq!(names[0], "[holiday]");
    assert!(names.contains(&"Font collection 2026.zip".to_owned()));
    assert_eq!(names.iter().filter(|n| *n == "manual.pdf").count(), 1);
    assert!(!names.contains(&"index.html".to_owned()));
    let old = g
        .links
        .iter()
        .find(|l| l.name == "old-version.zip")
        .unwrap();
    assert!(!old.on);
}

/// Link grabber with thousands of links from a page (Download all links with DDM): taking them
/// and making the list's rows, timed (2.3, item 21: the window opens with them at once).
#[test]
fn thousands_of_links_are_taken_at_once() {
    let mut g = grabber();
    // The catalogs unpacked first (the app has them from its start).
    let _ = crate::i18n::t("Links from the browser");
    let page = Some("https://big.org/list");
    let links: Vec<Imported> = (0..5000)
        .map(|k| {
            link(
                &format!("https://cdn{}.big.org/item-{k:04}.mp4", k % 3),
                page,
            )
        })
        .collect();
    let t = std::time::Instant::now();
    grabber().add(links, String::new(), |_| false);
    let added = t.elapsed();
    let t = std::time::Instant::now();
    g.many(5000);
    let took = t.elapsed();
    println!("5000 links: added in {added:?}");
    let t = std::time::Instant::now();
    let rows = g.rows().len();
    let made = t.elapsed();
    let t = std::time::Instant::now();
    let again = g.rows().len();
    let kept = t.elapsed();
    println!("5000 links: taken in {took:?}, rows made in {made:?}, kept in {kept:?}");
    assert_eq!(rows, again);
    assert!(rows >= 5000, "{rows}");
}

/// A page of videos: its links lead to the videos' pages, which were hidden as web pages (the
/// list stayed empty), and downloaded as HTML when shown. They are videos, by their titles, one
/// row each whichever of its links came first, and go to Download video.
#[test]
fn a_page_of_videos_lists_its_videos() {
    let page = Some("https://www.youtube.com/@NASA/videos");
    let said = |url: &str, text: &str| Imported {
        text: text.into(),
        ..link(url, page)
    };
    let mut g = grabber();
    g.add(
        vec![
            said("https://www.youtube.com/", "Home"),
            // Its picture's link says only its length, its title's link the rest.
            said(
                "https://www.youtube.com/watch?v=aaaaaaaaaaa",
                "12:34 Now playing",
            ),
            said(
                "https://www.youtube.com/watch?v=aaaaaaaaaaa&pp=x",
                "The Moon, again",
            ),
            said("https://www.youtube.com/shorts/bbbbbbbbbbb", "Part 2.001"),
            said("https://www.youtube.com/watch?v=ccccccccccc", "1:02:03"),
            said("https://www.youtube.com/watch?v=ddddddddddd", "Downloaded"),
            said("https://www.youtube.com/@NASA/playlists", "Playlists"),
            said("https://files.example/pictures.zip", "Pictures"),
        ],
        String::new(),
        |u| u.as_str().contains("ddddddddddd"),
    );
    assert!(g.hide_pages);
    assert_eq!(
        shown_names(&mut g),
        [
            "The Moon, again",
            "Part 2.001",
            "ccccccccccc",
            "Downloaded",
            "pictures.zip"
        ]
    );
    assert_eq!(g.kind_counts(), [0, 0, 1, 0, 0, 0, 0, 4]);
    assert_eq!(g.hidden(), 2);
    // Nothing is asked of the site here: only the file is looked up.
    let asked: Vec<usize> = g.next_checks().into_iter().map(|(i, ..)| i).collect();
    assert!(asked.iter().all(|i| !g.links[*i].video()), "{asked:?}");
    let p = g.picked();
    assert_eq!(p.links.len(), 1, "the archive, as a file");
    assert_eq!(p.videos.len(), 1, "one site's, one lot");
    let videos: Vec<(&str, &str)> = (p.videos[0].videos.iter())
        .map(|(u, t)| (u.as_str(), t.as_str()))
        .collect();
    assert_eq!(
        videos,
        [
            (
                "https://www.youtube.com/watch?v=aaaaaaaaaaa",
                "The Moon, again"
            ),
            ("https://www.youtube.com/shorts/bbbbbbbbbbb", "Part 2.001"),
            ("https://www.youtube.com/watch?v=ccccccccccc", "ccccccccccc"),
        ]
    );
    assert_eq!(p.videos[0].found.referer.as_deref(), page);
}

/// A page that is a playlist's or a channel's itself is offered whole, whatever of it the page
/// shows; a video played from a playlist offers the playlist.
#[test]
fn a_list_is_offered_whole() {
    let list = "https://www.youtube.com/playlist?list=PL6n9fhu94yhUbctIoxoVTrklN3LMwTCmd";
    let played =
        "https://www.youtube.com/watch?v=aaaaaaaaaaa&list=PL6n9fhu94yhUbctIoxoVTrklN3LMwTCmd";
    for (page, channel, asked) in [
        (list, Some(false), list),
        (played, Some(false), list),
        (
            "https://www.youtube.com/@NASA/playlists",
            Some(true),
            "https://www.youtube.com/@NASA/playlists",
        ),
        ("https://www.youtube.com/watch?v=aaaaaaaaaaa", None, ""),
        ("https://forum.example/topic", None, ""),
    ] {
        let mut g = grabber();
        g.add(
            vec![link("https://www.youtube.com/about/", Some(page))],
            String::new(),
            |_| false,
        );
        assert_eq!(g.list_page(), channel, "{page}");
        assert!(g.take_list_asked().is_none());
        g.ask_list();
        let got = g.take_list_asked();
        assert_eq!(
            got.as_ref().map(|(f, _)| f.url.as_str()),
            channel.map(|_| asked)
        );
        assert!(got.is_none_or(|(f, idle)| idle && f.referer.as_deref() == Some(page)));
    }
}

/// A look-up that failed says its advice in the list, whole: the sentence, cut to the column, lost
/// just that. The sentence is the tooltip. Every short answer is one of those the column is made
/// wide enough for, and each of them is given by some failure.
#[test]
fn a_failure_says_its_advice() {
    use mdm_engine::{Error, Refusal};
    let failures = [
        Error::BotCheck,
        Error::Refused(Refusal::NeedsBrowser {
            site: "gofile".into(),
        }),
        Error::LinkExpired,
        Error::ChecksumMismatch("SHA-256"),
        Error::NoRanges,
        Error::Refused(Refusal::Drive {
            message: "Too many people downloaded it.".into(),
        }),
    ];
    let told: Vec<String> = failures
        .iter()
        .map(|e| {
            let state = state_of(e);
            let tip = state_tip(&state).expect("the sentence behind the advice");
            assert_eq!(tip, crate::errors::describe(e));
            state_text(&state)
        })
        .collect();
    assert_eq!(told, super::link::ADVICE);
    let wide: Vec<String> = short_texts().collect();
    assert!(told.iter().all(|s| wide.contains(s)));

    // One without advice is told as it is, cut where it must be, and whole on hover then.
    let other = state_of(&Error::FileChanged);
    assert_eq!(
        state_text(&other),
        crate::errors::describe(&Error::FileChanged)
    );
    assert!(state_tip(&other).is_none());
    // What the window has words of its own for stays so.
    assert_eq!(state_of(&Error::GotWebPage), LinkState::Page);
    let status = |n| Error::Status(reqwest::StatusCode::from_u16(n).unwrap());
    assert_eq!(state_of(&status(404)), LinkState::Offline(404));
    assert_eq!(state_of(&status(403)), LinkState::NeedsLogin);
    assert_eq!(state_of(&status(503)), LinkState::Busy);
}
