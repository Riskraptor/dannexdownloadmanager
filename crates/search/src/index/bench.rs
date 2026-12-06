//! The index measured with made-up torrents (`synth`): bytes on the disk per torrent, what a
//! million take, and how long searches take at that many rows. Slow (it writes hundreds of
//! thousands of torrents), so ignored by default:
//!
//! `MDM_BENCH_ROWS=1000000 cargo test -p mdm-search --release bench -- --ignored --nocapture`

use std::time::{Duration, Instant};

use super::synth::Synth;
use super::*;

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

#[test]
#[ignore = "slow: writes hundreds of thousands of torrents"]
fn bench_bytes_per_torrent_and_query_times() {
    let rows: u64 = std::env::var("MDM_BENCH_ROWS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(200_000);
    let dir = tempfile::tempdir().unwrap();
    // `MDM_BENCH_DB=<file>`: the index kept there and used again by the next run (the
    // searches measured without writing a million torrents each time).
    let path = std::env::var_os("MDM_BENCH_DB")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| dir.path().join("index.sqlite"));
    let ix = Index::open(&path).unwrap();
    let mut synth = Synth::new(7);
    let t0 = Instant::now();
    let mut batch = Vec::with_capacity(1_000);
    let mut text_bytes = 0u64;
    let have = ix.totals().torrents;
    for n in 0..rows {
        if have >= rows {
            break;
        }
        let (id, t) = synth.next_torrent();
        text_bytes +=
            t.name.len() as u64 + t.files.iter().map(|f| f.path.len() as u64).sum::<u64>();
        batch.push((id, t, 1_700_000_000 + n as i64));
        if batch.len() == 1_000 {
            ix.add_batch(&batch).unwrap();
            batch.clear();
        }
    }
    ix.add_batch(&batch).unwrap();
    let insert = t0.elapsed();
    ix.tidy();
    let totals = ix.totals();
    let per = totals.bytes as f64 / totals.torrents.max(1) as f64;
    println!(
        "rows {} | disk {} bytes | {:.0} bytes a torrent | a million: {:.0} MB | names+paths given: {:.0} bytes a torrent | written in {:.1} s",
        totals.torrents,
        totals.bytes,
        per,
        per * 1e6 / 1e6,
        text_bytes as f64 / rows as f64,
        insert.as_secs_f64()
    );
    let common = synth.word_at(0).to_owned();
    let mid = synth.word_at(60).to_owned();
    let rare = synth.word_at(4_000).to_owned();
    let two = format!("{} {}", synth.word_at(3), synth.word_at(200));
    let typing = synth.word_at(500)[..3].to_owned();
    let queries: Vec<(&str, String)> = vec![
        ("the most frequent word", common),
        ("a frequent word", mid),
        ("a rare word", rare),
        ("two words", two),
        ("a word being typed (prefix)", typing),
        ("a release tag (1080p)", "1080p".to_owned()),
        ("tag and source", "2160p bluray".to_owned()),
        ("a phrase", format!("\"{}\"", "web dl")),
        // As typed, letter by letter (the phone asks at each one).
        ("one letter being typed", synth.word_at(3)[..1].to_owned()),
        ("two letters being typed", synth.word_at(3)[..2].to_owned()),
        (
            "a word and a letter typed",
            format!("{} {}", synth.word_at(3), &synth.word_at(200)[..1]),
        ),
    ];
    // The same search asked twice in a row, as the next page asks it; and two searches at
    // once (the phone's and the window's), against one alone.
    let again = synth.word_at(60).to_owned();
    let any = Filters::default();
    ix.search_page(true, &again, &any, Order::Relevance, false)
        .unwrap();
    let mut times = Vec::new();
    for _ in 0..7 {
        let t = Instant::now();
        ix.search_page(false, &again, &any, Order::Relevance, false)
            .unwrap();
        times.push(t.elapsed());
    }
    println!(
        "{:57} {:>8.2} ms",
        "the same search again (a next page)",
        median(times).as_secs_f64() * 1e3
    );
    // A frequent word and a phrase (the window's and the phone's), both read once before so
    // neither waits for the disk: the medians of seven.
    let (a, b) = (synth.word_at(0).to_owned(), "\"web dl\"".to_owned());
    let one = |q: &str| ix.search(q, &any, Order::Relevance, false).unwrap();
    one(&a);
    one(&b);
    let (mut apart, mut together) = (Vec::new(), Vec::new());
    for _ in 0..7 {
        let t = Instant::now();
        one(&a);
        one(&b);
        apart.push(t.elapsed());
        let t = Instant::now();
        std::thread::scope(|s| {
            s.spawn(|| one(&a));
            s.spawn(|| one(&b));
        });
        together.push(t.elapsed());
    }
    println!(
        "{:57} {:>8.2} ms  (one after the other: {:.2} ms)",
        "two searches at once",
        median(together).as_secs_f64() * 1e3,
        median(apart).as_secs_f64() * 1e3
    );
    // A quick search asked while a slow one runs (the phone's beside the window's): how long
    // the quick one takes to answer.
    let rare = synth.word_at(4_000).to_owned();
    let tagged = "2160p bluray".to_owned();
    let letter = synth.word_at(3)[..1].to_owned();
    for slow in [&tagged, &letter] {
        one(slow);
        let mut waited = Vec::new();
        for _ in 0..7 {
            std::thread::scope(|s| {
                s.spawn(|| one(slow));
                std::thread::sleep(Duration::from_millis(3));
                let t = Instant::now();
                one(&rare);
                waited.push(t.elapsed());
            });
        }
        println!(
            "{:57} {:>8.2} ms",
            format!("a rare word asked while \"{slow}\" is searched"),
            median(waited).as_secs_f64() * 1e3
        );
    }
    for (what, q) in queries {
        let mut times = Vec::new();
        let mut found = (0usize, 0usize);
        for _ in 0..7 {
            let t = Instant::now();
            let r = ix
                .search(&q, &Filters::default(), Order::Relevance, false)
                .unwrap();
            times.push(t.elapsed());
            found = (r.hits.len(), r.total);
        }
        println!(
            "{what:32} {q:24} {:>8.2} ms  ({} shown of {} matches)",
            median(times).as_secs_f64() * 1e3,
            found.0,
            found.1
        );
    }
}
