//! Links of the browser's open tabs: a row for each tab, the page a tab was opened for before the
//! suggestions beside it, what is asked of the sites, and the tabs that can be closed.

use std::sync::Arc;

use mdm_ipc::TabLinks;

use super::super::link::signs_out;
use super::*;

fn tab(id: i64, title: &str, chosen: bool) -> Arc<Tab> {
    Arc::new(Tab {
        batch: "b".into(),
        id,
        title: title.into(),
        site: "site.test".into(),
        chosen,
    })
}

fn of(tab: &Arc<Tab>, url: &str) -> Imported {
    Imported {
        tab: Some(tab.clone()),
        ..link(url, Some("https://site.test/page"))
    }
}

/// The page tab `t` was opened for.
fn own(t: &Arc<Tab>, url: &str, title: &str) -> Imported {
    Imported {
        own: true,
        text: title.into(),
        ..of(t, url)
    }
}

fn read(id: i64, done: u32, of: u32) -> TabLinks {
    TabLinks {
        batch: "b".into(),
        id,
        done,
        of,
        closes: true,
        ..Default::default()
    }
}

#[test]
fn each_tab_has_its_row_and_says_how_far_the_reading_is() {
    let mut g = grabber();
    // Two tabs of one title are two rows.
    let (a, b) = (tab(1, "Files", true), tab(2, "Files", true));
    g.add(
        vec![of(&a, "https://site.test/a.zip")],
        String::new(),
        |_| false,
    );
    g.tab_read(&read(1, 1, 3));
    assert!(g.grouped && g.reading_tabs());
    assert_eq!(g.source(), "open tabs, 1 of 3 read");
    g.add(
        vec![of(&b, "https://site.test/b.zip")],
        String::new(),
        |_| false,
    );
    g.tab_read(&read(2, 2, 3));
    // The third has no link.
    g.tab_read(&read(3, 3, 3));
    assert_eq!(
        shown_names(&mut g),
        ["<Files>", "a.zip", "<Files>", "b.zip"]
    );
    assert!(!g.reading_tabs());
    assert_eq!(g.source(), "3 open tabs");
    // Links added by hand stay under their site.
    g.add(
        vec![link("https://other.test/c.zip", None)],
        "Pasted".into(),
        |_| false,
    );
    assert_eq!(shown_names(&mut g)[4..], ["<other.test>", "c.zip"]);
    assert_eq!(g.source(), "Pasted, 3 open tabs");
}

/// A video's page open in a tab is taken; those it suggests are listed, not ticked. A video both
/// suggested in one tab and open in another is the open one's.
#[test]
fn a_tabs_own_video_is_ticked_and_its_suggestions_are_not() {
    let watch = |id: &str| format!("https://www.youtube.com/watch?v={id}");
    let mut g = grabber();
    let (a, b) = (tab(1, "First", true), tab(2, "Second", true));
    g.add(
        vec![
            own(&a, &watch("aaaaaaaaaaa"), "First"),
            of(&a, &watch("bbbbbbbbbbb")),
            of(&a, &watch("ccccccccccc")),
        ],
        String::new(),
        |_| false,
    );
    let on = |g: &Grabber| g.links.iter().map(|l| l.on).collect::<Vec<_>>();
    g.shown();
    assert_eq!(on(&g), [true, false, false]);
    g.add(
        vec![own(&b, &watch("bbbbbbbbbbb"), "Second")],
        String::new(),
        |_| false,
    );
    assert_eq!(g.links.len(), 3);
    g.shown();
    assert_eq!(on(&g), [true, true, false]);
    assert_eq!(g.links[1].name, "Second");
    assert_eq!(g.links[1].tab().map(|t| t.id), Some(2));
    let p = g.picked();
    assert_eq!(p.videos.len(), 1);
    assert_eq!(p.videos[0].videos.len(), 2);
}

/// Videos of several sites go to Download video a site at a time: what the browser sent with one
/// site's page never goes with another's.
#[test]
fn each_sites_videos_keep_their_own_sign_in() {
    let mut g = grabber();
    let page = |t: &Arc<Tab>, url: &str, cookies: &str| Imported {
        cookies: Some(cookies.into()),
        ..own(t, url, "A video")
    };
    let (a, b) = (tab(1, "One", true), tab(2, "Two", true));
    g.add(
        vec![
            page(&a, "https://www.youtube.com/watch?v=aaaaaaaaaaa", "one=1"),
            page(&b, "https://vimeo.com/123456789", "two=2"),
        ],
        String::new(),
        |_| false,
    );
    let p = g.picked();
    let lots: Vec<_> = (p.videos.iter())
        .map(|v| (v.videos.len(), v.found.cookies.as_deref()))
        .collect();
    assert_eq!(lots, [(1, Some("one=1")), (1, Some("two=2"))]);
}

/// Without sites chosen, the tabs are whatever is open: a link there that isn't named as a file
/// is not asked about. With sites chosen it is, as a page's links are.
#[test]
fn only_files_are_asked_about_in_tabs_nobody_chose() {
    let asked = |chosen: bool| {
        let mut g = grabber();
        let t = tab(1, "Shop", chosen);
        let links = ["https://site.test/buy?id=7", "https://site.test/file.zip"];
        g.add(links.map(|u| of(&t, u)).into(), String::new(), |_| false);
        g.next_checks().len()
    };
    assert_eq!((asked(false), asked(true)), (1, 2));
}

#[test]
fn a_link_that_signs_out_is_never_opened() {
    let out = |u: &str| signs_out(&u.parse().unwrap());
    for u in [
        "https://site.test/logout",
        "https://site.test/user/log-out?next=/",
        "https://site.test/index.php?action=signout",
        "https://site.test/account/SignOff",
        "https://site.test/UserLogout.aspx",
    ] {
        assert!(out(u), "{u}");
    }
    for u in [
        "https://site.test/blog/office",
        "https://site.test/signs/outdoor",
        "https://site.test/files/logout-icon.zip",
        "https://site.test/get?file=setup",
    ] {
        assert!(!out(u), "{u}");
    }
    let mut g = grabber();
    let links = [
        "https://site.test/logout",
        "https://site.test/get?file=setup",
    ];
    g.add(links.map(|u| link(u, None)).into(), String::new(), |_| {
        false
    });
    assert_eq!(g.links[0].state, LinkState::Page);
    let asked: Vec<usize> = g.next_checks().into_iter().map(|(i, ..)| i).collect();
    assert_eq!(asked, [1]);
}

/// Only the tabs something ticked was found in, and only when asked to.
#[test]
fn the_tabs_taken_from_can_be_closed() {
    let mut g = grabber();
    let (a, b) = (tab(1, "A", true), tab(2, "B", true));
    g.add(
        vec![
            of(&a, "https://site.test/1.zip"),
            of(&a, "https://site.test/2.zip"),
            of(&b, "https://site.test/3.zip"),
        ],
        String::new(),
        |_| false,
    );
    g.tab_read(&read(1, 1, 2));
    g.tab_read(&read(2, 2, 2));
    assert!(g.can_close_tabs());
    g.toggle_link(2);
    assert!(g.picked().close.is_empty());
    g.close_tabs = true;
    assert_eq!(g.picked().close, [("b".to_owned(), vec![1])]);
}

/// The browsers were asked from the window: it says so until one answers, though it has no tab.
#[test]
fn asking_the_browsers_ends_with_their_answer() {
    let mut g = grabber();
    assert!(!g.reading_tabs());
    g.tabs_asked();
    assert!(g.reading_tabs());
    g.tab_read(&read(-1, 0, 0));
    assert!(!g.reading_tabs() && g.has_tabs());
}
