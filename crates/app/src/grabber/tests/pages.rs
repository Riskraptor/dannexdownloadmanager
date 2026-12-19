//! A web page's address given to the window is read for its links, and a file whose name says
//! nothing is named by its link's words.

use super::super::named::by_words;
use mdm_sitegrab::folder::{File, Folder};

use super::super::pages::{Read, files_of, links_on};
use super::*;

fn url(s: &str) -> Url {
    s.parse().unwrap()
}

fn with_text(url: &str, text: &str) -> Imported {
    Imported {
        text: text.into(),
        ..link(url, Some("https://files.example/album/7"))
    }
}

#[test]
fn a_page_given_is_read_once_and_its_links_listed() {
    let mut g = grabber();
    let given = vec![
        link("https://files.example/album/7", None),
        link("https://files.example/a.zip", None),
    ];
    g.add(given, "Pasted".into(), |_| false);
    g.may_read(0);
    assert!(g.next_pages().is_empty(), "looked up first");
    assert!(g.looks_at_given());
    answer(&mut g, 0, Err(LinkState::Page));
    answer(&mut g, 1, Err(LinkState::Page));
    assert!(!g.looks_at_given());
    let asked = g.next_pages();
    assert_eq!(asked.len(), 1, "a file's name is no page's");
    assert_eq!((asked[0].0, g.pages_to_read()), (0, 1));
    let links = vec![
        link("https://files.example/album/8", None),
        link("https://files.example/b.zip", None),
    ];
    let read = Read {
        links,
        folder: None,
    };
    g.page_answers().send((0, Some(read))).unwrap();
    let read = g.take_pages();
    assert_eq!(read.len(), 1);
    assert_eq!((read[0].0.len(), read[0].1.as_str()), (2, "files.example"));
    assert_eq!(g.pages_to_read(), 0);
    for (found, site) in read {
        g.add(found, site, |_| false);
    }
    assert_eq!(g.source(), "Pasted, files.example");
    // The pages it links to are links like others.
    answer(&mut g, 2, Err(LinkState::Page));
    assert!(g.next_pages().is_empty() && g.pages_to_read() == 0);
}

#[test]
fn a_long_list_and_a_browsers_links_are_not_read() {
    let many = |n: usize| -> Vec<Imported> {
        let one = |k| link(&format!("https://files.example/album/{k}"), None);
        (0..n).map(one).collect()
    };
    let mut g = grabber();
    g.add(many(21), "list.txt".into(), |_| false);
    g.may_read(0);
    answer(&mut g, 0, Err(LinkState::Page));
    assert!(g.next_pages().is_empty());
    let mut g = grabber();
    g.add(many(2), "Links from the browser".into(), |_| false);
    answer(&mut g, 0, Err(LinkState::Page));
    assert!(g.next_pages().is_empty());
    // One that can't be read, or is taken out of the window, isn't waited for.
    let mut g = grabber();
    g.add(many(2), "Pasted".into(), |_| false);
    g.may_read(0);
    g.remove(Row::Link(1));
    assert!(g.looks_at_given());
    answer(&mut g, 0, Err(LinkState::Page));
    assert!(!g.looks_at_given());
    assert_eq!(g.next_pages().len(), 1);
    g.page_answers().send((0, None)).unwrap();
    assert!(g.take_pages().is_empty());
    assert_eq!(g.pages_to_read(), 0);
}

#[test]
fn a_pages_links_go_with_its_request() {
    let page = url("https://files.example/album/7");
    let given = Imported {
        cookies: Some("sid=1".into()),
        user_agent: Some("A browser".into()),
        private: true,
        ..Default::default()
    };
    let html = r##"<a href="get/a.zip">The album</a> <a href="/album/7#part">This page</a>
        <a href="https://cdn.example/b.zip">More</a> <a href="mailto:x@example.com">Mail</a>"##;
    let found = links_on(html, &page, &given);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].url, "https://files.example/album/get/a.zip");
    assert_eq!(found[0].text, "The album");
    assert_eq!(found[0].cookies.as_deref(), Some("sid=1"));
    assert_eq!(found[1].cookies, None, "another site gets no cookies");
    for l in &found {
        assert_eq!(l.referer.as_deref(), Some(page.as_str()));
        assert_eq!(l.user_agent.as_deref(), Some("A browser"));
        assert!(l.private);
    }
}

/// The test server's download page, read as the window reads one.
#[tokio::test]
async fn a_page_is_read_from_its_server() {
    let lab = mdm_labserver::LabServer::start(Default::default())
        .await
        .unwrap();
    let opts = mdm_engine::Options {
        proxy: mdm_engine::Proxy::None,
        ..Default::default()
    };
    let read = |at: String| {
        let headers = reqwest::header::HeaderMap::new();
        super::super::read_page(url(&at), headers, opts.clone(), Imported::default())
    };
    let found = read(lab.url("/fresh?file=/gen/1M/lab.bin&budget=2M")).await;
    let found = found.unwrap().links;
    assert_eq!(found.len(), 1);
    assert!(
        found[0].url.contains("/gen/1M/lab.bin?budget="),
        "{found:?}"
    );
    assert_eq!(found[0].text, "Download lab.bin");
    assert!(
        read(lab.url("/gen/1M/lab.bin")).await.is_none(),
        "a file is no page"
    );
}

#[test]
fn a_name_that_says_nothing_gives_way_to_the_links_words() {
    let page = Some("https://files.example/album/7");
    let at = url("https://files.example/get/9f3c2e1b7d4e5f6a.zip");
    let name = |name: &str, text: &str| by_words(name, text, page, &at);
    let hash = "9f3c2e1b7d4e5f6a.zip";
    for text in ["Holiday pictures 2025", " Holiday pictures 2025.ZIP "] {
        assert_eq!(
            name(hash, text).as_deref(),
            Some("Holiday pictures 2025.zip")
        );
    }
    assert_eq!(
        name("20261201.pdf", "Le bulletin").as_deref(),
        Some("Le bulletin.pdf")
    );
    assert_eq!(
        name("1459196862990387.r00", "The pictures"),
        Some("The pictures.r00".into())
    );
    for says_nothing in [
        "Télécharger",
        "下载",
        "",
        "Download",
        "Click here",
        "ZIP (45 MB)",
        "Mirror 2",
        "9f3c2e1b7d4e5f6a",
        "Gr\u{FFFD}\u{FFFD}e",
    ] {
        assert_eq!(name(hash, says_nothing), None, "{says_nothing:?}");
    }
    // A name of its own stays, and so does one of no known type.
    assert_eq!(name("holiday.zip", "The pictures"), None);
    assert_eq!(name("9f3c2e1b7d4e5f6a", "The pictures"), None);
}

#[test]
fn the_window_names_files_by_their_links_words() {
    let mut g = grabber();
    g.add(
        vec![
            with_text(
                "https://files.example/get/9f3c2e1b7d4e5f6a.zip",
                "Holiday pictures",
            ),
            with_text(
                "https://files.example/get/1b7d4e5f6a9f3c2e.zip",
                "The archive",
            ),
            with_text(
                "https://files.example/get/4e5f6a9f3c2e1b7d.zip",
                "The archive",
            ),
            with_text("https://files.example/get?id=5", "The winter album"),
        ],
        String::new(),
        |_| false,
    );
    let names = |g: &Grabber| -> Vec<String> { g.links.iter().map(|l| l.name.clone()).collect() };
    assert_eq!(names(&g)[0], "Holiday pictures.zip");
    assert_eq!(
        names(&g)[1],
        "1b7d4e5f6a9f3c2e.zip",
        "words two links share name neither"
    );
    // The server's own name is taken when it says something, the words again when it doesn't.
    let at = "https://files.example/get/9f3c2e1b7d4e5f6a.zip";
    answer(&mut g, 0, Ok(info("9f3c2e1b7d4e5f6a.zip", at, Some(5))));
    assert_eq!(names(&g)[0], "Holiday pictures.zip");
    let at = "https://files.example/get?id=5";
    answer(&mut g, 3, Ok(info("1459196862990387.rar", at, Some(5))));
    assert_eq!(names(&g)[3], "The winter album.rar");
    let mut g = grabber();
    let one = with_text(
        "https://files.example/get/9f3c2e1b7d4e5f6a.zip",
        "Holiday pictures",
    );
    g.add(vec![one], String::new(), |_| false);
    let at = "https://files.example/get/9f3c2e1b7d4e5f6a.zip";
    answer(&mut g, 0, Ok(info("summer-2025.zip", at, Some(5))));
    assert_eq!(names(&g)[0], "summer-2025.zip");
    let picked = g.picked();
    assert!(picked.links[0].named);
    // A split archive's volumes keep their names: they belong together.
    let mut g = grabber();
    let volumes = ["rar", "r00", "r01"].map(|e| {
        let at = format!("https://files.example/get/1459196862990387.{e}");
        with_text(&at, &format!("The album, {e}"))
    });
    g.add(volumes.to_vec(), String::new(), |_| false);
    assert_eq!(names(&g)[0], "1459196862990387.rar");
    assert_eq!(names(&g)[1], "1459196862990387.r00");
}

fn file(at: &str, folders: &[&str], name: &str, size: Option<u64>) -> File {
    File {
        url: url(at),
        folders: folders.iter().map(|f| (*f).to_owned()).collect(),
        name: name.into(),
        named: true,
        size,
        hash: None,
        ask: size.is_none(),
    }
}

/// A folder given is read at once, its files stand for it, and what is ticked keeps its folders:
/// two files of one name and size in two of them are two files.
#[test]
fn a_folder_given_lists_its_files_in_their_folders() {
    let at = "ftp://files.example/pub/";
    let mut g = grabber();
    // Looked up or not, a folder is read.
    g.look_up = false;
    g.add(vec![link(at, None)], String::new(), |_| false);
    g.may_read(0);
    let asked = g.next_pages();
    assert_eq!((asked.len(), g.pages_to_read()), (1, 1));
    let files = vec![
        file("ftp://files.example/pub/a.iso", &[], "a.iso", Some(9)),
        file(
            "ftp://files.example/pub/1/read.txt",
            &["1"],
            "read.txt",
            Some(5),
        ),
        file(
            "ftp://files.example/pub/2/read.txt",
            &["2"],
            "read.txt",
            Some(5),
        ),
        file(
            "ftp://files.example/pub/2/..%2Fx.html",
            &["2"],
            "../x.html",
            None,
        ),
    ];
    let folder = Folder {
        name: "pub".into(),
        files,
        cut: true,
    };
    let read = files_of(folder, &url(at), None, &link(at, None));
    g.page_answers().send((0, Some(read))).unwrap();
    for (found, from) in g.take_pages() {
        assert_eq!(from, "pub (a part of it)");
        g.add(found, from, |_| false);
    }
    assert_eq!(
        shown_names(&mut g),
        ["a.iso", "read.txt", "read.txt", ".._x.html"]
    );
    // All but the one whose size its folder doesn't say is known.
    assert_eq!(g.look_ups().1, 1);
    assert_eq!(g.summary().0, 4);
    let picked = g.picked();
    assert!(picked.folder.is_none());
    let goes: Vec<_> = (picked.links.iter())
        .map(|l| l.found.under(Path::new("D")).join(&l.name))
        .collect();
    let want = [
        "pub/a.iso",
        "pub/1/read.txt",
        "pub/2/read.txt",
        "pub/2/.._x.html",
    ];
    assert_eq!(goes, want.map(|p| Path::new("D").join(p)));
    g.set_grouped(true);
    assert_eq!(shown_names(&mut g)[0], "<pub>");
}

fn failed(why: &str) -> LinkState {
    LinkState::Failed {
        why: why.into(),
        short: None,
    }
}

/// A folder that is shut, or none after all, is looked up as any link: the row says why.
#[test]
fn a_folder_that_cant_be_read_is_looked_up() {
    let mut g = grabber();
    let drive = "https://drive.google.com/drive/folders/1aBcDeFgHiJkLmNoPqRsTuVwXyZ012345";
    g.add(vec![link(drive, None)], String::new(), |_| false);
    g.may_read(0);
    assert!(g.next_checks().is_empty(), "read, not looked up");
    assert_eq!(g.next_pages().len(), 1);
    g.page_answers().send((0, None)).unwrap();
    assert!(g.take_pages().is_empty());
    assert_eq!(g.next_checks().len(), 1);
    answer(&mut g, 0, Err(failed("a folder")));
    assert!(g.next_pages().is_empty() && g.pages_to_read() == 0);
    // An FTP folder written without its slash: the server has no such file.
    let mut g = grabber();
    g.add(
        vec![link("ftp://files.example/pub", None)],
        String::new(),
        |_| false,
    );
    g.may_read(0);
    assert!(g.next_pages().is_empty());
    answer(&mut g, 0, Err(failed("No such file")));
    assert_eq!(g.next_pages().len(), 1);
}

#[test]
fn a_titles_file_is_named_by_its_server() {
    let at = "https://drive.google.com/drive/folders/1aBcDeFgHiJkLmNoPqRsTuVwXyZ012345";
    let plan = File {
        named: false,
        ask: false,
        ..file(
            "https://docs.google.com/document/d/x/edit",
            &[],
            "The plan",
            None,
        )
    };
    let folder = Folder {
        name: "Trip: all".into(),
        files: vec![plan],
        cut: false,
    };
    let given = Imported {
        cookies: Some("sid=1".into()),
        ..link(at, None)
    };
    let read = files_of(folder, &url(at), None, &given);
    assert_eq!(read.links[0].cookies, None, "another host's");
    let mut g = grabber();
    g.add(read.links, String::new(), |_| false);
    assert_eq!(shown_names(&mut g), ["The plan"]);
    assert!(g.next_checks().is_empty());
    let picked = g.picked();
    assert!(!picked.links[0].named);
    assert_eq!(
        picked.links[0].found.under(Path::new("D")),
        Path::new("D").join("Trip_ all")
    );
}
