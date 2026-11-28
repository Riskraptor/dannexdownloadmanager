use super::*;

#[test]
fn the_pages_check_what_they_are_given() {
    let mut d = SiteGrabDlg::new(Project::default(), String::new());
    assert!(matches!(d.next(), Outcome::Open));
    assert_eq!(d.page, Page::Start, "no address: it stays");
    assert_eq!(d.error, Some(bad_address()));
    d.project.spec.start = "example.com/photos".into();
    assert!(matches!(d.next(), Outcome::Open));
    assert_eq!(d.page, Page::Save);
    assert_eq!(d.project.name, "example.com", "named after its host");
    assert!(matches!(d.next(), Outcome::Open));
    assert_eq!(d.page, Page::Explore);
    d.project.spec.groups.clear();
    assert!(matches!(d.next(), Outcome::Open));
    assert_eq!(d.error, Some(no_types()));
    d.project.spec.custom = "psd".into();
    assert!(matches!(d.next(), Outcome::Done(Ask::Crawl)));
}

#[test]
fn number_boxes_are_read_into_their_ranges_and_templates_set_them() {
    let mut d = SiteGrabDlg::new(Project::default(), "C:\\Downloads".into());
    d.depth = "99".into();
    d.connections = "0".into();
    d.max_pages = String::new();
    let p = d.project();
    assert_eq!(p.spec.depth, mdm_sitegrab::MAX_DEPTH);
    assert_eq!(p.spec.connections, 1);
    assert_eq!(p.spec.max_pages, 1);
    d.set_template(Template::Offline);
    assert_eq!(d.depth, "3");
    let p = d.project();
    assert!(p.spec.groups.contains(&Group::Pages));
    assert_eq!(p.template, Template::Offline);
    // A site to read offline: its pages work offline, in one folder (General's when none
    // was typed), its sizes not asked first.
    assert!(p.offline && p.keep_folders && !p.spec.sizes);
    assert_eq!(p.folder, "C:\\Downloads");
    d.set_template(Template::Images);
    assert!(!d.project().offline);
    assert!(d.project().spec.sizes);
}

#[test]
fn the_filter_types_order_and_known_files() {
    let mut d = SiteGrabDlg::sample();
    assert_eq!(d.shown().len(), 6);
    d.filter = "HARBOUR".into();
    d.order = None;
    assert_eq!(d.shown(), [0, 1]);
    d.filter = "2025/".into();
    d.order = None;
    assert_eq!(d.shown(), [3, 4], "the address counts too");
    d.filter.clear();
    // Pictures only: the SVG is one too.
    d.kind = 1;
    d.order = None;
    assert_eq!(d.shown().len(), 6);
    d.kind = KINDS.len() + 1;
    d.order = None;
    assert!(d.shown().is_empty(), "no file of another type");
    d.kind = 0;
    // By size: one of no known size is shown whatever is typed.
    d.larger = "1000".into();
    d.order = None;
    assert_eq!(d.shown(), [0, 1, 3, 4]);
    d.smaller = "2048".into();
    d.order = None;
    assert_eq!(d.shown(), [0, 4]);
    d.larger.clear();
    d.smaller = "x".into();
    d.order = None;
    assert_eq!(d.shown().len(), 6, "not a number: no limit");
    d.smaller.clear();
    d.sort = Some((Col::Size, false));
    d.order = None;
    assert_eq!(d.shown()[0], 1, "the biggest first");
    assert_eq!(*d.shown().last().unwrap(), 4, "no size last");
    d.sort = Some((Col::Name, true));
    d.order = None;
    assert_eq!(d.shown()[0], 1, "harbour-wide.jpg");
    d.mark_known(|u| u.ends_with("harbour.jpg"));
    assert!(!d.checked[0] && d.checked[1]);
}

#[test]
fn a_grab_that_ended_lists_its_files_and_one_that_failed_says_why() {
    let mut d = SiteGrabDlg::new(Project::default(), String::new());
    d.run_started();
    assert!(d.running && d.page == Page::Run);
    let mut p = SiteGrabDlg::sample().project();
    p.ended = Some(End::MaxPages);
    p.frontier = Some(Default::default());
    d.crawl_ended(p.clone(), |u| u.ends_with("logo.svg"));
    assert_eq!(d.page, Page::Files);
    assert!(!d.running);
    assert_eq!(d.checked.iter().filter(|c| **c).count(), 5);
    assert!(d.project.can_continue());
    let mut d = SiteGrabDlg::new(Project::default(), String::new());
    d.run_started();
    p.ended = Some(End::Failed(Fault::Status(404)));
    d.crawl_ended(p, |_| false);
    assert_eq!(d.page, Page::Run, "the reason stays in sight");
}

#[test]
fn the_project_menu_offers_what_applies() {
    let menu = project_menu(
        |a| a,
        MenuState {
            running: false,
            can_continue: true,
            offline: true,
            copy_ready: false,
        },
    );
    let labels: Vec<(&str, bool)> = menu
        .iter()
        .filter_map(|e| match e {
            MenuEntry::Item(l, _, on, _) => Some((*l, *on)),
            _ => None,
        })
        .collect();
    assert_eq!(
        labels,
        [
            ("Open", true),
            ("Continue exploring", true),
            ("Run again", true),
            ("Edit...", true),
            ("Open offline copy", false),
            ("Delete", true)
        ]
    );
}
