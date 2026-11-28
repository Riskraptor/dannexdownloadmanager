use super::*;

fn found(url: &str, kind: FoundKind, name: &str) -> Found {
    Found {
        url: url.into(),
        page: String::new(),
        name: name.into(),
        size: None,
        kind,
        also: Vec::new(),
    }
}

fn local(url: &str, kind: FoundKind) -> String {
    let name = filter::last_segment(&Url::parse(url).unwrap());
    local_path(&found(url, kind, &name))
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

#[test]
fn files_go_where_the_address_says_and_pages_end_in_html() {
    use FoundKind::*;
    assert_eq!(
        local("https://Example.com/", Page),
        "example.com/index.html"
    );
    assert_eq!(
        local("https://example.com/docs/", Page),
        "example.com/docs/index.html"
    );
    assert_eq!(
        local("https://example.com/about", Page),
        "example.com/about.html"
    );
    assert_eq!(
        local("https://example.com/list.php", Page),
        "example.com/list.php.html"
    );
    assert_eq!(
        local("https://example.com/blog/post?id=2", Page),
        "example.com/blog/post@id=2.html"
    );
    assert_eq!(
        local("https://example.com/a.htm?x=1&y=2", Page),
        "example.com/a@x=1&y=2.htm"
    );
    assert_eq!(
        local("http://127.0.0.1:8080/img/photo.jpg?w=200", File),
        "127.0.0.1_8080/img/photo@w=200.jpg"
    );
    assert_eq!(
        local("https://example.com/css/site.css", Style),
        "example.com/css/site.css"
    );
    assert_eq!(
        local("https://example.com/caf%C3%A9/men%C3%BC.html", Page),
        "example.com/café/menü.html"
    );
    // What Windows refuses in a name: made `_`; a reserved device name kept apart.
    assert_eq!(
        local("https://example.com/a:b/con.txt?q=<x>|y", File),
        "example.com/a_b/_con@q=%3Cx%3E_y.txt"
    );
    // An address that names no file takes the name the server gave.
    let f = found("https://example.com/download?id=7", File, "bundle.zip");
    assert_eq!(
        local_path(&f),
        Path::new("example.com").join("bundle@id=7.zip")
    );
}

#[test]
fn long_names_and_queries_are_cut_and_kept_apart() {
    let long = "x".repeat(200);
    let a = local(&format!("https://h/{long}a.png"), FoundKind::File);
    let b = local(&format!("https://h/{long}b.png"), FoundKind::File);
    assert_ne!(a, b);
    let name = a.rsplit('/').next().unwrap();
    assert!(name.chars().count() <= MAX_PART + 4, "{name}");
    assert!(name.ends_with(".png"));
    let q = local(&format!("https://h/p?{long}"), FoundKind::Page);
    assert!(q.len() < 80, "{q}");
    // The same address gives the same name in every run.
    assert_eq!(a, local(&format!("https://h/{long}a.png"), FoundKind::File));
}

#[test]
fn a_place_too_long_or_taken_gets_another() {
    let f = found(
        "https://h.test/a/very/deep/page?x=1",
        FoundKind::Page,
        "page",
    );
    let short = short_path(&f);
    assert!(short.starts_with("h.test"));
    assert_eq!(short.extension().unwrap(), "html");
    assert_eq!(short, short_path(&f), "the same in every run");
    let mut taken = HashSet::new();
    let a = unique_in(PathBuf::from("h/A.html"), &mut taken);
    let b = unique_in(PathBuf::from("h/a.html"), &mut taken);
    let c = unique_in(PathBuf::from("h/a.html"), &mut taken);
    assert_eq!(a, PathBuf::from("h/A.html"));
    if cfg!(any(windows, target_os = "macos")) {
        assert_eq!(b, PathBuf::from("h/a~2.html"), "one file to this disk");
        assert_eq!(c, PathBuf::from("h/a~3.html"));
    } else {
        assert_eq!(b, PathBuf::from("h/a.html"));
        assert_eq!(c, PathBuf::from("h/a~2.html"));
    }
}

#[test]
fn relative_links_between_files() {
    let root = if cfg!(windows) {
        PathBuf::from(r"C:\sites")
    } else {
        PathBuf::from("/sites")
    };
    let from = root.join("h").join("docs");
    assert_eq!(
        relative(&from, &root.join("h").join("img").join("a.png")),
        "../img/a.png"
    );
    assert_eq!(relative(&from, &from.join("index.html")), "index.html");
    assert_eq!(
        relative(&from, &root.join("cdn").join("my pic (1).png")),
        "../../cdn/my%20pic%20%281%29.png"
    );
    assert_eq!(
        relative(&from, &from.join("menü #1.html")),
        "men%C3%BC%20%231.html"
    );
    #[cfg(windows)]
    assert_eq!(
        relative(&from, Path::new(r"D:\other\x.png")),
        "file:///D:/other/x.png"
    );
}

/// The copy of a small site under `root`: each address and its local path.
fn site(root: &Path, files: &[(&str, FoundKind)]) -> (Copy, Vec<(Found, PathBuf)>) {
    let saved: Vec<(Found, PathBuf)> = files
        .iter()
        .map(|(u, k)| {
            let name = filter::last_segment(&Url::parse(u).unwrap());
            let f = found(u, *k, &name);
            let p = root.join(local_path(&f));
            (f, p)
        })
        .collect();
    let copy = Copy::of(saved.iter().map(|(f, p)| (f, p.clone())));
    (copy, saved)
}

#[test]
fn a_pages_links_lead_to_the_copy_or_to_the_site() {
    use FoundKind::*;
    let root = std::env::temp_dir().join("ddm-offline-test");
    let (copy, saved) = site(
        &root,
        &[
            ("https://h.test/", Page),
            ("https://h.test/about", Page),
            ("https://h.test/docs/", Page),
            ("https://h.test/blog/post?id=1", Page),
            ("https://h.test/img/a.png", File),
            ("https://h.test/img/a@2x.png", File),
            ("https://h.test/img/lazy.png", File),
            ("https://h.test/img/bg.png", File),
            ("https://h.test/css/site.css", Style),
            ("https://cdn.test/lib.js", File),
        ],
    );
    let index = &saved[0].1;
    let page = br##"<!doctype html><html><head>
<link rel=stylesheet href="css/site.css" integrity="sha384-xyz" crossorigin="anonymous">
<script src="//cdn.test/lib.js" crossorigin></script>
<link rel=canonical href="/">
</head><body>
<a href="about">About</a> <a href='docs/#part'>Docs</a> <a href="/blog/post?id=1">Post</a>
<a href="blog/post?id=2">Not saved</a> <a href="https://elsewhere.test/x">Away</a>
<a href="mailto:me@h.test">Mail</a> <a href="#top">Top</a> <a href="javascript:void(0)">JS</a>
<img src="img/a.png" srcset="img/a.png 1x, img/a@2x.png 2x">
<img src="data:image/gif;base64,R0lG" data-src="/img/lazy.png" alt="">
<img data-src="img/lazy.png">
<div style="background: url(&quot;/img/bg.png&quot;)"></div>
<form action="search"><input name=q></form>
<style>.x { background: url(/img/bg.png) } .y { background: url(missing.png) }</style>
</body></html>"##;
    let url = Url::parse("https://h.test/").unwrap();
    let out = rewrite_html(page, &url, index, &copy).expect("changed");
    let out = String::from_utf8(out).unwrap();
    for want in [
        r#"<link rel=stylesheet href="css/site.css" integrity="" >"#,
        r#"<script src="../cdn.test/lib.js" ></script>"#,
        r#"<link rel=canonical href="index.html">"#,
        r#"<a href="about.html">About</a>"#,
        r##"<a href="docs/index.html#part">Docs</a>"##,
        r#"<a href="blog/post@id=1.html">Post</a>"#,
        r#"<a href="https://h.test/blog/post?id=2">Not saved</a>"#,
        r#"<a href="https://elsewhere.test/x">Away</a>"#,
        r#"<a href="mailto:me@h.test">Mail</a>"#,
        r##"<a href="#top">Top</a>"##,
        r#"<a href="javascript:void(0)">JS</a>"#,
        r#"<img src="img/a.png" srcset="img/a.png 1x, img/a@2x.png 2x">"#,
        r#"<img src="img/lazy.png" data-src="img/lazy.png" alt="">"#,
        r#"<img src="img/lazy.png" data-src="img/lazy.png">"#,
        r#"<div style="background: url('img/bg.png')"></div>"#,
        r#"<form action="https://h.test/search">"#,
        ".x { background: url('img/bg.png') } .y { background: url('https://h.test/missing.png') }",
    ] {
        assert!(out.contains(want), "{want}\nnot in\n{out}");
    }
    // Done again (a later run saved more): nothing more changes.
    assert_eq!(rewrite_html(out.as_bytes(), &url, index, &copy), None);
    // Nothing to change: None.
    assert_eq!(rewrite_html(b"<p>plain</p>", &url, index, &copy), None);
}

#[test]
fn a_deeper_page_and_its_base_and_refresh() {
    use FoundKind::*;
    let root = std::env::temp_dir().join("ddm-offline-test2");
    let (copy, saved) = site(
        &root,
        &[
            ("https://h.test/docs/guide.html", Page),
            ("https://h.test/", Page),
            ("https://h.test/files/r.pdf", File),
            ("https://h.test/next.html", Page),
        ],
    );
    let guide = &saved[0].1;
    let page = br#"<base href="https://h.test/files/"><meta http-equiv=refresh content="5; url='/next.html'">
<a href="r.pdf">PDF</a> <a href="../">Home</a>"#;
    let url = Url::parse("https://h.test/docs/guide.html").unwrap();
    let out = String::from_utf8(rewrite_html(page, &url, guide, &copy).unwrap()).unwrap();
    assert!(out.contains(r#"<base href="">"#), "{out}");
    assert!(out.contains(r#"content="5; url='../next.html'""#), "{out}");
    assert!(out.contains(r#"<a href="../files/r.pdf">PDF</a>"#), "{out}");
    // `../` from the base (`/files/`) is the site's top.
    assert!(out.contains(r#"<a href="../index.html">Home</a>"#), "{out}");
    assert_eq!(rewrite_html(out.as_bytes(), &url, guide, &copy), None);
}

#[test]
fn a_page_in_an_older_encoding_keeps_its_bytes() {
    use FoundKind::*;
    let root = std::env::temp_dir().join("ddm-offline-test3");
    let (copy, saved) = site(
        &root,
        &[("https://h.test/", Page), ("https://h.test/about", Page)],
    );
    // "Café" in ISO-8859-1 around a link.
    let page =
        b"<p>Caf\xe9</p><a href=\"about\" title=\"caf\xe9\">x</a><a href=\"caf\xe9.html\">y</a>";
    let url = Url::parse("https://h.test/").unwrap();
    let out = rewrite_html(page, &url, &saved[0].1, &copy).unwrap();
    let want = b"<p>Caf\xe9</p><a href=\"about.html\" title=\"caf\xe9\">x</a><a href=\"caf\xe9.html\">y</a>";
    assert_eq!(
        out, want,
        "only the link changed; the address written in Latin-1 is left"
    );
    // UTF-16 and compressed pages are left.
    assert_eq!(
        rewrite_html(&[0xff, 0xfe, b'<', 0], &url, &saved[0].1, &copy),
        None
    );
}

#[test]
fn style_sheets_lead_to_the_copy() {
    use FoundKind::*;
    let root = std::env::temp_dir().join("ddm-offline-test4");
    let (copy, saved) = site(
        &root,
        &[
            ("https://h.test/css/site.css", Style),
            ("https://h.test/css/fonts.css", Style),
            ("https://h.test/img/bg.png", File),
            ("https://h.test/fonts/f.woff2", File),
        ],
    );
    let css = br#"@import "fonts.css"; @import url(/css/fonts.css);
/* url(gone.png) */ body { background: url(../img/bg.png) }
@font-face { src: url("/fonts/f.woff2") format("woff2"), url(other.woff) }"#;
    let url = Url::parse("https://h.test/css/site.css").unwrap();
    let out = String::from_utf8(rewrite_css(css, &url, &saved[0].1, &copy).unwrap()).unwrap();
    // Links that already lead to the copy's files (`fonts.css`, `../img/bg.png`) stay.
    assert_eq!(
        out,
        "@import \"fonts.css\"; @import url('fonts.css');\n/* url(gone.png) */ body { background: url(../img/bg.png) }\n@font-face { src: url('../fonts/f.woff2') format(\"woff2\"), url('https://h.test/css/other.woff') }"
    );
    assert_eq!(rewrite_css(out.as_bytes(), &url, &saved[0].1, &copy), None);
}

#[test]
fn a_redirected_page_is_found_by_both_addresses() {
    let root = std::env::temp_dir().join("ddm-offline-test5");
    let mut moved = found("https://h.test/moved/", FoundKind::Page, "index.html");
    moved.also.push("https://h.test/old".into());
    let home = found("https://h.test/", FoundKind::Page, "index.html");
    let saved = [
        (moved.clone(), root.join(local_path(&moved))),
        (home.clone(), root.join(local_path(&home))),
    ];
    let copy = Copy::of(saved.iter().map(|(f, p)| (f, p.clone())));
    assert_eq!(copy.len(), 3);
    let url = Url::parse("https://h.test/").unwrap();
    let out = rewrite_html(br#"<a href="old">x</a>"#, &url, &saved[1].1, &copy).unwrap();
    assert_eq!(out, br#"<a href="moved/index.html">x</a>"#);
}

#[test]
fn the_start_page_opens_the_copy() {
    let p = start_page("Docs <1>", "https://h.test/?a=1&b=2", "h.test/index.html");
    assert!(p.contains(r#"content="0; url=h.test/index.html""#));
    assert!(p.contains("Docs &lt;1&gt;"));
    assert!(p.contains("a=1&amp;b=2"));
    assert!(is_start_page(&p));
    assert!(!is_start_page("<html>mine</html>"));
    assert_eq!(text_of(Path::new("a/b.HTM")), Some(Text::Html));
    assert_eq!(text_of(Path::new("a/b.css")), Some(Text::Css));
    assert_eq!(text_of(Path::new("a/b.png")), None);
}
