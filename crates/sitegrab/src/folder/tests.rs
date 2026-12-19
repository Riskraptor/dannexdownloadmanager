//! What each place's list is read as, and a folder of a web server walked whole.

use super::*;

fn url(s: &str) -> Url {
    s.parse().unwrap()
}

fn listed(files: &[File]) -> Vec<(String, &str)> {
    (files.iter())
        .map(|f| (f.folders.join("/"), f.name.as_str()))
        .collect()
}

#[test]
fn the_addresses_that_name_a_folder() {
    let id = "1aBcDeFgHiJkLmNoPqRsTuVwXyZ012345";
    let folder = |s: &str| Place::of(&url(s)).is_some();
    for s in [
        "ftp://files.example/pub/",
        "https://drive.google.com/drive/folders/ID?usp=sharing",
        "https://drive.google.com/drive/u/1/folders/ID",
        "https://github.com/someone/tool/releases",
        "https://github.com/someone/tool/releases/latest",
        "https://github.com/someone/tool/releases/tag/v1.0%2B2",
        "https://huggingface.co/someone/a-model",
        "https://huggingface.co/someone/a-model/tree/main/onnx",
        "https://huggingface.co/datasets/someone/numbers",
    ] {
        assert!(folder(&s.replace("ID", id)), "{s}");
    }
    for s in [
        "ftp://files.example/pub/a.iso",
        "https://files.example/pub/",
        "https://drive.google.com/file/d/ID/view",
        "https://github.com/someone/tool",
        "https://github.com/someone/tool/releases?page=2",
        "https://github.com/someone/tool/releases/download/v1/tool.zip",
        "https://huggingface.co/someone",
        "https://huggingface.co/docs/hub",
        "https://huggingface.co/someone/a-model/resolve/main/model.bin",
        "https://huggingface.co/someone/a-model/discussions",
        "https://github.com.example/someone/tool/releases",
        "http://github.com:8080/someone/tool/releases",
    ] {
        assert!(!folder(&s.replace("ID", id)), "{s}");
    }
    assert!(Place::ftp(&url("ftp://files.example/pub")).is_some());
    assert!(Place::ftp(&url("https://files.example/pub")).is_none());
}

#[test]
fn an_index_page_is_told_from_others() {
    let at = url("https://files.example/pub/");
    let apache = r#"<html><head><title>Index of /pub</title></head><body><h1>Index of /pub</h1>
        <a href="?C=N;O=D">Name</a> <a href="/">Parent Directory</a>
        <a href="old%20ones/">old ones/</a> <a href="one.iso">one.iso</a>
        <a href="/pub/two&amp;three.iso">two&amp;three.iso</a>
        <a href="https://elsewhere.example/pub/x.iso">x</a>
        <a href="old%20ones/deep.iso">deep</a></body></html>"#;
    let held = index::read(apache, &at).unwrap();
    let names: Vec<_> = held.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["one.iso", "two&three.iso"]);
    assert_eq!(
        held.folders,
        [(
            "old ones".to_owned(),
            url("https://files.example/pub/old%20ones/")
        )]
    );
    // Other servers' titles.
    for title in [
        "Directory listing for /pub/",
        "/pub/",
        "files.example - /pub/",
    ] {
        let page = format!("<title>{title}</title><a href=one.iso>one</a>");
        assert_eq!(index::read(&page, &at).unwrap().files.len(), 1, "{title}");
    }
    let page = "<title>Our files</title><a href=one.iso>one</a>";
    assert!(index::read(page, &at).is_none());
    assert!(index::read(apache, &url("https://files.example/pub")).is_none());
}

#[test]
fn a_drive_folders_plain_view_is_read() {
    let entry = |href: &str, title: &str| {
        format!(
            r#"<div class="flip-entry" id="entry-x" tabindex="0"><div class="flip-entry-info"><a
            href="{href}" target="_blank"><div class="flip-entry-title">{title}</div></a></div></div>"#
        )
    };
    let id = "1aBcDeFgHiJkLmNoPqRsTuVwXyZ012345";
    let page = [
        "<title>Holiday &amp; more</title>".to_owned(),
        entry(
            &format!("https://drive.google.com/drive/folders/{id}"),
            "Day 1",
        ),
        entry(
            &format!("https://drive.google.com/file/d/{id}/view?usp=drive_web"),
            "a &quot;b&quot;.jpg",
        ),
        entry(
            &format!("https://docs.google.com/document/d/{id}/edit?usp=drive_web"),
            "The plan",
        ),
        entry("https://elsewhere.example/x", "no file of Drive's"),
    ]
    .concat();
    let (name, held) = drive::listed(&page).unwrap();
    assert_eq!(name, "Holiday & more");
    assert_eq!(held.folders.len(), 1);
    assert_eq!(held.folders[0].0, "Day 1");
    let files: Vec<_> = (held.files.iter())
        .map(|f| (f.name.as_str(), f.named, f.ask))
        .collect();
    assert_eq!(
        files,
        [("a \"b\".jpg", true, false), ("The plan", false, false)]
    );
}

#[test]
fn a_releases_files_have_their_checksums() {
    let sum = "ab".repeat(32);
    let page = format!(
        r#"<li><a href="/someone/tool/releases/download/v1%2B2/tool%20one.zip"><span>tool one.zip</span></a>
        <clipboard-copy aria-label="Copy" value="sha256:{sum}"></clipboard-copy><span>540 KB</span></li>
        <li><a href="/someone/tool/releases/download/v1%2B2/tool.exe">tool.exe</a></li>
        <li><a href="/someone/tool/archive/refs/tags/v1.zip">Source code</a></li>"#
    );
    let at = url("https://github.com/someone/tool/releases/expanded_assets/v1%2B2");
    let files = github::files(&page, &at);
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].name, "tool one.zip");
    assert_eq!(files[0].hash, Hash::parse(&format!("sha256:{sum}")));
    assert!(files[0].hash.is_some());
    assert_eq!(
        (files[1].name.as_str(), &files[1].hash),
        ("tool.exe", &None)
    );
    assert_eq!(
        files[1].url.as_str(),
        "https://github.com/someone/tool/releases/download/v1%2B2/tool.exe"
    );
}

#[test]
fn a_repositorys_files_keep_their_folders() {
    let sum = "cd".repeat(32);
    let json = format!(
        r#"[{{"type":"directory","oid":"1","size":0,"path":"onnx"}},
        {{"type":"file","oid":"2","size":445,"path":"onnx/read me.txt"}},
        {{"type":"file","oid":"3","size":125,"lfs":{{"oid":"{sum}","size":125,"pointerSize":9}},
          "path":"onnx/small/model.bin"}}]"#
    );
    let at = |s: &str| hub::At::of(&url(s)).unwrap();
    let whole = at("https://huggingface.co/someone/a-model");
    assert_eq!(
        whole.page().as_str(),
        "https://huggingface.co/api/models/someone/a-model/tree/main?recursive=true"
    );
    let files = whole.files(&json).unwrap();
    assert_eq!(
        listed(&files),
        [
            ("onnx".to_owned(), "read me.txt"),
            ("onnx/small".to_owned(), "model.bin")
        ]
    );
    assert_eq!((files[0].size, files[0].hash.as_ref()), (Some(445), None));
    assert_eq!(files[1].hash, Hash::parse(&sum));
    assert_eq!(
        files[0].url.as_str(),
        "https://huggingface.co/someone/a-model/resolve/main/onnx/read%20me.txt"
    );
    let inside = at("https://huggingface.co/datasets/someone/numbers/tree/refs%2Fpr%2F1/onnx");
    assert_eq!(
        inside.page().as_str(),
        "https://huggingface.co/api/datasets/someone/numbers/tree/refs%2Fpr%2F1/onnx?recursive=true"
    );
    let files = inside.files(&json).unwrap();
    assert_eq!(
        listed(&files),
        [
            (String::new(), "read me.txt"),
            ("small".to_owned(), "model.bin")
        ]
    );
    assert!(whole.files("<html>").is_none());
}

/// A web server of folders, one of which can't be opened: the files of the others are listed in
/// their folders, the login goes along, and the list says it isn't all.
#[tokio::test]
async fn a_web_servers_folders_are_walked() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let top = format!("http://{}/pub/", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut to, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut asked = vec![0; 8192];
                let n = to.read(&mut asked).await.unwrap_or(0);
                let asked = String::from_utf8_lossy(&asked[..n]).into_owned();
                let links = match asked.split(' ').nth(1).unwrap_or_default() {
                    "/pub/" => {
                        "<a href=../>up</a><a href=a/>a</a><a href=shut/>shut</a><a href=1.iso>1</a>"
                    }
                    "/pub/a/" => "<a href=/pub/>up</a><a href=b/>b</a><a href=2.iso>2</a>",
                    "/pub/a/b/" => "<a href=3.iso>3</a>",
                    _ => "",
                };
                let known = asked
                    .to_lowercase()
                    .contains("authorization: basic eA==".to_lowercase().as_str());
                let (status, body) = match links {
                    "" => ("403 Forbidden", String::new()),
                    _ if !known => ("401 Unauthorized", String::new()),
                    links => ("200 OK", format!("<title>Index of /</title>{links}")),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = to.write_all((head + &body).as_bytes()).await;
            });
        }
    });
    let top = url(&top);
    let mut headers = HeaderMap::new();
    headers.insert("authorization", HeaderValue::from_static("Basic eA=="));
    let web = Web::new(top.clone(), headers.clone(), Options::default()).unwrap();
    let page = web.get(&top, "text/html").await.unwrap();
    let found = indexed(&page.text, &page.at, headers, Options::default()).await;
    let found = found.unwrap();
    assert_eq!((found.name.as_str(), found.cut), ("pub", true));
    assert_eq!(
        listed(&found.files),
        [
            (String::new(), "1.iso"),
            ("a".to_owned(), "2.iso"),
            ("a/b".to_owned(), "3.iso")
        ]
    );
    assert_eq!(found.files[2].url, top.join("a/b/3.iso").unwrap());
    // Without the login nothing is got.
    let web = Web::new(top.clone(), HeaderMap::new(), Options::default()).unwrap();
    assert_eq!(
        web.get(&top, "text/html").await.err(),
        Some(Fault::Status(401))
    );
}

/// The real places, with the network: `cargo test -p mdm-sitegrab -- --ignored real_places`.
#[tokio::test]
#[ignore = "asks real sites"]
async fn real_places_are_read() {
    for (address, some) in [
        ("https://github.com/lz4/lz4/releases/tag/v1.11.1", ".tar.gz"),
        ("https://github.com/lz4/lz4/releases", ".zip"),
        (
            "https://huggingface.co/openai-community/gpt2",
            "config.json",
        ),
        (
            "https://drive.google.com/drive/folders/15uNXeRBIhVvZJIhL4yTw4IsStMhUaaxl",
            "",
        ),
    ] {
        let place = Place::of(&url(address)).unwrap();
        let found = read(place, HeaderMap::new(), Options::default()).await;
        let found = found.unwrap_or_else(|| panic!("{address}"));
        assert!(
            found.files.iter().any(|f| f.name.ends_with(some)),
            "{address}"
        );
        println!(
            "{address}: {} with {} files, {} checksums, {} in folders, cut {}",
            found.name,
            found.files.len(),
            found.files.iter().filter(|f| f.hash.is_some()).count(),
            found.files.iter().filter(|f| !f.folders.is_empty()).count(),
            found.cut
        );
    }
}
