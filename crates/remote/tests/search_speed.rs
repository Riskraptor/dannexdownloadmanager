//! How long a paired phone's torrent search takes, hop by hop, against a real index of made-up
//! torrents (the shapes `mdm_search`'s own measurement uses): the index's query, the app's
//! answer turned into JSON, the HTTPS request on a kept connection and on a new one, the app's
//! command channel at the pace of a window's frames, and a search typed a letter at a time.
//! Slow (it may write a million torrents), so ignored by default:
//!
//! `MDM_BENCH_ROWS=1000000 cargo test -p mdm-remote --release --test search_speed -- --ignored --nocapture`
//!
//! `MDM_BENCH_DB=<file>` keeps the index there for the next run (the one `mdm_search`'s bench
//! writes with the same variable is read as it is).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mdm_ipc::api::{self, SearchAnswer, SearchQuery, SearchResult};
use mdm_remote::{Config, Remote, Status};
use mdm_search::{File, Filters, Hit, Id, Index, Order, Torrent};

mod common;
use common::paired;

/// The made-up words of `mdm_search`'s measurements (index/synth.rs), in the same order, so the
/// queries find the same share of matches in its index as in this one.
fn vocabulary(n: usize) -> Vec<String> {
    const SYL: &[&str] = &[
        "ka", "lo", "mi", "ra", "ten", "sor", "vel", "dan", "ix", "or", "bel", "nu", "sha", "tri",
        "gon", "pe", "lar", "zu", "fen", "dro", "mar", "kel", "vo", "sin", "tal", "ber", "qui",
        "ro", "nex", "ul",
    ];
    let mut out = Vec::with_capacity(n);
    let mut i = 0usize;
    while out.len() < n {
        let a = SYL[i % SYL.len()];
        let b = SYL[(i / SYL.len()) % SYL.len()];
        let c = SYL[(i / (SYL.len() * SYL.len())) % SYL.len()];
        let w = match i % 3 {
            0 => format!("{a}{b}"),
            1 => format!("{a}{b}{c}"),
            _ => format!("{b}{a}n"),
        };
        if !out.contains(&w) {
            out.push(w);
        }
        i += 1;
    }
    out
}

/// A small generator (xorshift), so the index needs no other crate.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

/// Films and episodes named as the DHT names them, words drawn Zipf-like.
fn torrent(rng: &mut Rng, words: &[String]) -> (Id, Torrent) {
    let mut h = [0u8; 20];
    for b in &mut h {
        *b = rng.next() as u8;
    }
    let mut word = || {
        let i = ((words.len() as f64).powf(rng.unit()) as usize).saturating_sub(1);
        words[i.min(words.len() - 1)].clone()
    };
    let title: Vec<String> = (0..1 + (h[0] % 4)).map(|_| word()).collect();
    let tags = ["1080p", "720p", "2160p", "480p"];
    let sources = ["WEB-DL", "BluRay", "WEBRip", "HDTV"];
    let name = format!(
        "{}.{}.{}.{}.x264-NTb",
        title.join("."),
        1950 + rng.below(77),
        tags[rng.below(4) as usize],
        sources[rng.below(4) as usize]
    );
    let size = (300 << 20) + rng.below(8 << 30);
    let t = Torrent {
        files: vec![File {
            path: format!("{name}.mkv"),
            size,
        }],
        name,
        size,
        file_count: 1,
    };
    (Id(h), t)
}

fn index(rows: u64, dir: &std::path::Path) -> Arc<Index> {
    let path = std::env::var_os("MDM_BENCH_DB")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| dir.join("index.sqlite"));
    let ix = Index::open(&path).unwrap();
    let have = ix.totals().torrents;
    if have < rows {
        let words = vocabulary(6_000);
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        let t = Instant::now();
        let mut batch = Vec::with_capacity(1_000);
        for n in have..rows {
            let (id, t) = torrent(&mut rng, &words);
            batch.push((id, t, 1_700_000_000 + n as i64));
            if batch.len() == 1_000 {
                ix.add_batch(&batch).unwrap();
                batch.clear();
            }
        }
        ix.add_batch(&batch).unwrap();
        ix.tidy();
        println!(
            "index: {rows} torrents written in {:.1} s",
            t.elapsed().as_secs_f64()
        );
    }
    Arc::new(ix)
}

/// What the app answers a remote search with (crates/app/src/search/remote.rs's `search`): the
/// index searched, the page cut from its first 500, as one JSON line.
fn answer(ix: &Index, q: &SearchQuery, indexed: u64) -> (String, Duration, Duration) {
    let t = Instant::now();
    let r = ix
        .search(
            &q.q,
            &Filters {
                max_size: u64::MAX,
                ..Filters::default()
            },
            Order::Relevance,
            false,
        )
        .unwrap_or_default();
    let searched = t.elapsed();
    let t = Instant::now();
    let per = api::search::PAGE;
    let a = SearchAnswer {
        page: q.page,
        pages: (r.hits.len() as u32).div_ceil(per),
        total: r.total as u64,
        indexed,
        crawling: true,
        state: "crawling".into(),
        per_hour: 600,
        results: r
            .hits
            .iter()
            .skip(((q.page - 1) * per) as usize)
            .take(per as usize)
            .map(result_of)
            .collect(),
    };
    let line = api::line(&a);
    (line, searched, t.elapsed())
}

fn result_of(h: &Hit) -> SearchResult {
    SearchResult {
        hash: h.hash.hex(),
        name: h.name.clone(),
        size: h.size,
        files: h.files,
        kind: "video".into(),
        seeds: h.seeds,
        peers: h.leechers,
        added: h.added,
        checked: h.checked,
        magnet: format!("magnet:?xt=urn:btih:{}&dn={}", h.hash.hex(), h.name),
    }
}

/// Per search the app answered: how long it waited in the channel for a frame, the index's
/// time, the JSON's.
#[derive(Clone, Copy, Default)]
struct Hops {
    queued: Duration,
    searched: Duration,
    json: Duration,
}

struct Lab {
    remote: Remote,
    base: String,
    hops: Arc<Mutex<Vec<Hops>>>,
    searches: Arc<AtomicUsize>,
    _dir: tempfile::TempDir,
}

/// A remote control whose stand-in app takes its commands once a frame (`frame`: a shown
/// window's ~16 ms; zero: at once) and answers searches from `ix` off its thread, as DDM does.
fn lab(rt: &tokio::runtime::Runtime, ix: Arc<Index>, frame: Duration) -> Lab {
    let dir = tempfile::tempdir().unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<mdm_ipc::Incoming>();
    let hops = Arc::new(Mutex::new(Vec::new()));
    let searches = Arc::new(AtomicUsize::new(0));
    let indexed = ix.totals().torrents;
    {
        let (hops, searches) = (hops.clone(), searches.clone());
        std::thread::spawn(move || {
            loop {
                let first = match rx.recv() {
                    Ok(i) => i,
                    Err(_) => return,
                };
                // The next frame takes what came meanwhile.
                if !frame.is_zero() {
                    std::thread::sleep(frame);
                }
                let mut all = vec![first];
                all.extend(rx.try_iter());
                for inc in all {
                    let queued = inc.at.elapsed();
                    let Some(reply) = inc.reply else { continue };
                    let Some(q) = inc.cmd.search.clone() else {
                        let _ = reply.send("{}".into());
                        continue;
                    };
                    let (ix, hops, searches) = (ix.clone(), hops.clone(), searches.clone());
                    std::thread::spawn(move || {
                        searches.fetch_add(1, Ordering::Relaxed);
                        let (line, searched, json) = answer(&ix, &q, indexed);
                        hops.lock().unwrap().push(Hops {
                            queued,
                            searched,
                            json,
                        });
                        let _ = reply.send(line);
                    });
                }
            }
        });
    }
    let sink = mdm_ipc::Sink::new(tx, Arc::new(|| {}));
    let texts: mdm_remote::Texts = Arc::new(|_: &str| mdm_remote::PageTexts {
        lang: "en".into(),
        rtl: false,
        texts: Default::default(),
    });
    let remote = Remote::new(rt.handle().clone(), dir.path().join("remote"), sink, texts);
    remote.apply(Config {
        on: true,
        port: 0,
        listen: "127.0.0.1".into(),
        hosts: vec![],
    });
    let Status::Listening(addrs) = remote.status() else {
        panic!("not listening: {:?}", remote.status());
    };
    let base = format!("https://127.0.0.1:{}/", addrs[0].port());
    Lab {
        remote,
        base,
        hops,
        searches,
        _dir: dir,
    }
}

fn kept_client() -> reqwest::Client {
    reqwest::Client::builder()
        .danger_accept_invalid_certs(true)
        .timeout(Duration::from_secs(20))
        .build()
        .unwrap()
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

async fn get(c: &reqwest::Client, url: &str, token: &str) -> (u16, usize, Duration) {
    let t = Instant::now();
    let r = c.get(url).bearer_auth(token).send().await.unwrap();
    let status = r.status().as_u16();
    let body = r.bytes().await.unwrap();
    (status, body.len(), t.elapsed())
}

#[test]
#[ignore = "slow: writes and searches an index of up to a million torrents"]
fn bench_a_phones_search_hop_by_hop() {
    let rows: u64 = std::env::var("MDM_BENCH_ROWS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(200_000);
    let dir = tempfile::tempdir().unwrap();
    let ix = index(rows, dir.path());
    let indexed = ix.totals().torrents;
    let words = vocabulary(6_000);
    let queries: Vec<(&str, String)> = vec![
        ("the most frequent word", words[0].clone()),
        ("a frequent word", words[60].clone()),
        ("a rare word", words[4_000].clone()),
        ("two words", format!("{} {}", words[3], words[200])),
        ("a word being typed", words[500][..3].to_owned()),
        ("a release tag (1080p)", "1080p".into()),
        ("tag and source", "2160p bluray".into()),
    ];
    println!("\n== index of {indexed} torrents ==");

    // 1. The index alone (the app's search, crates/search), and its count (the service's
    //    refresh every 5 s holds the same reader).
    println!("\n-- the index's query (median of 7) --");
    for (what, q) in &queries {
        let t: Vec<Duration> = (0..7)
            .map(|_| {
                let t = Instant::now();
                let _ = ix.search(
                    q,
                    &Filters {
                        max_size: u64::MAX,
                        ..Filters::default()
                    },
                    Order::Relevance,
                    false,
                );
                t.elapsed()
            })
            .collect();
        println!("{what:28} {q:22} {:>8.2} ms", ms(median(t)));
    }
    let t: Vec<Duration> = (0..5)
        .map(|_| {
            let t = Instant::now();
            let _ = ix.totals();
            t.elapsed()
        })
        .collect();
    println!(
        "{:28} {:22} {:>8.2} ms",
        "the index's totals",
        "(every 5 s)",
        ms(median(t))
    );

    // 2. Each page asks the index again: page 1 and page 5 cost the same.
    println!("\n-- pages and JSON (\"{}\") --", queries[1].1);
    for page in [1, 2, 5] {
        let q = SearchQuery {
            q: queries[1].1.clone(),
            page,
            ..Default::default()
        };
        let mut s = Vec::new();
        let mut j = Vec::new();
        let mut len = 0;
        for _ in 0..5 {
            let (line, searched, json) = answer(&ix, &q, indexed);
            s.push(searched);
            j.push(json);
            len = line.len();
        }
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let line = answer(&ix, &q, indexed).0;
        std::io::Write::write_all(&mut gz, line.as_bytes()).unwrap();
        let gz = gz.finish().unwrap().len();
        println!(
            "page {page}: index {:>7.2} ms, JSON {:>5.2} ms, {len} bytes ({gz} gzipped)",
            ms(median(s)),
            ms(median(j))
        );
    }

    let rt = tokio::runtime::Runtime::new().unwrap();
    for (label, frame) in [
        ("answered at once", Duration::ZERO),
        ("a shown window's frames (16 ms)", Duration::from_millis(16)),
        (
            "a hidden window without a nudge (100 ms)",
            Duration::from_millis(100),
        ),
    ] {
        let l = lab(&rt, ix.clone(), frame);
        rt.block_on(async {
            let c = kept_client();
            let token = paired(&l.remote, &l.base, &c).await;
            let q = &queries[1].1;
            let url = format!("{}api/search?q={q}&page=1", l.base);
            let _ = get(&c, &url, &token).await;
            l.hops.lock().unwrap().clear();
            // 3. Kept connection: what each hop takes.
            let mut total = Vec::new();
            for _ in 0..9 {
                total.push(get(&c, &url, &token).await.2);
            }
            let hops = l.hops.lock().unwrap().clone();
            let queued = median(hops.iter().map(|h| h.queued).collect());
            let searched = median(hops.iter().map(|h| h.searched).collect());
            let json = median(hops.iter().map(|h| h.json).collect());
            let total = median(total);
            println!("\n-- the whole way, {label} --");
            println!(
                "kept connection: {:>7.2} ms = channel {:>6.2} + index {:>6.2} + JSON {:>5.2} + HTTPS and the rest {:>6.2}",
                ms(total),
                ms(queued),
                ms(searched),
                ms(json),
                ms(total.saturating_sub(queued + searched + json))
            );
            // 4. A new connection each time (a phone whose connection was closed): TLS again.
            let mut fresh = Vec::new();
            for _ in 0..5 {
                fresh.push(get(&kept_client(), &url, &token).await.2);
            }
            println!("new connection:  {:>7.2} ms", ms(median(fresh)));
        });
        l.remote.stop();
    }

    // 5. Typed a letter at a time, 120 ms apart, each letter's search sent at once (a phone
    //    that waits for none and cancels none) or the one before dropped (cancelled).
    let typed: Vec<String> = {
        let w = format!("{} {}", words[3], words[200]);
        (2..=w.len())
            .map(|n| w[..n].trim_end().to_owned())
            .collect()
    };
    for cancel in [false, true] {
        let l = lab(&rt, ix.clone(), Duration::from_millis(16));
        rt.block_on(async {
            let c = kept_client();
            let token = paired(&l.remote, &l.base, &c).await;
            l.searches.store(0, Ordering::Relaxed);
            l.hops.lock().unwrap().clear();
            let mut sent = Vec::new();
            let mut last: Option<tokio::task::JoinHandle<(u16, usize, Duration)>> = None;
            let mut started = Instant::now();
            for (i, q) in typed.iter().enumerate() {
                // The phone's number for each newer search (a newer DDM puts it first).
                let url = format!("{}api/search?q={q}&page=1&n={}", l.base, i + 1);
                if cancel && let Some(h) = last.take() {
                    h.abort();
                }
                started = Instant::now();
                let (c, token) = (c.clone(), token.clone());
                let h = tokio::spawn(async move { get(&c, &url, &token).await });
                if cancel {
                    last = Some(h);
                } else {
                    sent.push(h);
                }
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
            let last = last.or_else(|| sent.pop()).unwrap();
            let (status, _, _) = last.await.unwrap();
            let after = started.elapsed();
            let mut others = Vec::new();
            for h in sent {
                let (st, _, t) = h.await.unwrap();
                others.push(format!("{st} {:.0}", ms(t)));
            }
            // What the app still had to do once the last answer came.
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let hops = l.hops.lock().unwrap().clone();
            let index: Vec<String> = hops.iter().map(|h| format!("{:.0}", ms(h.searched))).collect();
            println!(
                "\n-- typed \"{}\" ({} letters, 120 ms apart), {} --\nthe last letter's answer {:.0} ms after it (status {status}); the app searched {} times (index ms each: {})",
                typed.last().unwrap(),
                typed.len(),
                if cancel { "each earlier search dropped" } else { "every search waited for" },
                ms(after),
                l.searches.load(Ordering::Relaxed),
                index.join(" ")
            );
            if !others.is_empty() {
                println!("the earlier letters' answers (status, ms): {}", others.join(", "));
            }
        });
        l.remote.stop();
    }
}
