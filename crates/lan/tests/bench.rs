//! LAN Boost's measurements (docs/bench/lan-boost-*.md): the end-to-end cases at a larger size,
//! with and without LAN Boost, printed as a table. Two computers on 127.0.0.1 (each its own data
//! folder and listener), the lab server as the internet at 1 MB/s per connection (8 MB/s for a
//! download's 8 connections). `cargo test --release -p mdm-lan --test bench -- --ignored
//! --nocapture`.

mod common;

use std::time::Duration;

use common::*;

const MB: u64 = 1 << 20;
const SIZE: u64 = 64 * MB;
const INTERNET: &str = "rate=1M";

fn mib(b: u64) -> String {
    format!("{:.1}", b as f64 / MB as f64)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[ignore = "a benchmark: a minute or two"]
async fn lan_boost_bench() {
    let mut rows: Vec<[String; 5]> = Vec::new();
    let net = lab(INTERNET).await;

    // (a) The second computer after the first finished.
    let (a, b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    let url = file(&net, "64M", "a.iso", 71, "");
    let a_dest = a.downloads().join("a.iso");
    net.clear_log();
    let alone = finish(start(&a, &url, &a_dest), |_| {}).await;
    alone.result.unwrap();
    net.settled().await;
    let alone_bytes = sent(&net.log());
    a.lan
        .set_catalog(vec![finished(&a_dest, &url, SIZE, Some(sha256(&a_dest)))]);
    net.clear_log();
    let b_dest = b.downloads().join("a.iso");
    let boosted = finish(start(&b, &url, &b_dest), |_| {}).await;
    boosted.result.unwrap();
    assert_content(&b_dest, 71, SIZE);
    net.settled().await;
    let boosted_bytes = sent(&net.log());
    rows.push([
        "(a) second computer, after the first finished".into(),
        format!("{:.1} s", alone.took.as_secs_f64()),
        format!("{:.1} s", boosted.took.as_secs_f64()),
        format!("{} → {}", mib(alone_bytes), mib(boosted_bytes)),
        "file right".into(),
    ]);
    drop((a, b));

    // (b) Both at once (the second 0.5 s later), without and with LAN Boost.
    let url = file(&net, "64M", "b.iso", 72, "");
    let (a, b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    a.off();
    b.off();
    net.clear_log();
    let (a0, b0) = (a.downloads().join("b0.iso"), b.downloads().join("b0.iso"));
    let dl_a = start(&a, &url, &a0);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let dl_b = start(&b, &url, &b0);
    let (x, y) = tokio::join!(finish(dl_a, |_| {}), finish(dl_b, |_| {}));
    x.result.unwrap();
    y.result.unwrap();
    net.settled().await;
    let apart = sent(&net.log());
    let apart_time = x.took.max(y.took + Duration::from_millis(500));
    drop((a, b));
    let (a, b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    let (a1, b1) = (a.downloads().join("b1.iso"), b.downloads().join("b1.iso"));
    a.lan.set_catalog(vec![running(&a1, &url, SIZE)]);
    b.lan.set_catalog(vec![running(&b1, &url, SIZE)]);
    net.clear_log();
    let dl_a = start(&a, &url, &a1);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let dl_b = start(&b, &url, &b1);
    let (x2, y2) = tokio::join!(finish(dl_a, |_| {}), finish(dl_b, |_| {}));
    x2.result.unwrap();
    y2.result.unwrap();
    assert_content(&a1, 72, SIZE);
    assert_content(&b1, 72, SIZE);
    net.settled().await;
    let together = sent(&net.log());
    let together_time = x2.took.max(y2.took + Duration::from_millis(500));
    rows.push([
        "(b) both at once (second 0.5 s later); both done".into(),
        format!("{:.1} s", apart_time.as_secs_f64()),
        format!("{:.1} s", together_time.as_secs_f64()),
        format!("{} → {}", mib(apart), mib(together)),
        format!(
            "A {:.1} → {:.1} s, B {:.1} → {:.1} s",
            x.took.as_secs_f64(),
            x2.took.as_secs_f64(),
            y.took.as_secs_f64(),
            y2.took.as_secs_f64()
        ),
    ]);
    drop((a, b));

    // (c) A lying computer: its copy damaged (4 MiB in the middle) after its hash was read.
    let (a, b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    let url = file(&net, "64M", "c.iso", 73, "");
    let a_dest = a.downloads().join("c.iso");
    finish(start(&a, &url, &a_dest), |_| {})
        .await
        .result
        .unwrap();
    let honest = sha256(&a_dest);
    let mut data = std::fs::read(&a_dest).unwrap();
    for x in &mut data[(30 * MB) as usize..(34 * MB) as usize] {
        *x ^= 0x5a;
    }
    std::fs::write(&a_dest, &data).unwrap();
    a.lan
        .set_catalog(vec![finished(&a_dest, &url, SIZE, Some(honest))]);
    net.clear_log();
    let b_dest = b.downloads().join("c.iso");
    let lied = finish(start(&b, &url, &b_dest), |_| {}).await;
    lied.result.unwrap();
    assert_content(&b_dest, 73, SIZE);
    net.settled().await;
    let how = [
        ("it has another file", "the comparison"),
        (
            "its bytes differ from the main server's",
            "the end's spot checks",
        ),
        ("differs from the other computer's copy", "its own SHA-256"),
    ]
    .iter()
    .find(|(t, _)| has(&lied.events, t))
    .map_or("?", |(_, h)| h);
    rows.push([
        "(c) lying computer (4 MiB of its copy damaged)".into(),
        format!("{:.1} s", alone.took.as_secs_f64()),
        format!("{:.1} s", lied.took.as_secs_f64()),
        format!("{} → {}", mib(alone_bytes), mib(sent(&net.log()))),
        format!("caught by {how}; file right"),
    ]);
    drop((a, b));

    // (d) The computer goes away midway (its download stopped, LAN Boost off).
    let (a, b) = paired("LIVING-ROOM-PC", "WORK-PC").await;
    let url = file(&net, "64M", "d.iso", 74, "");
    let (a_dest, b_dest) = (a.downloads().join("d.iso"), b.downloads().join("d.iso"));
    a.lan.set_catalog(vec![running(&a_dest, &url, SIZE)]);
    let dl_a = start(&a, &url, &a_dest);
    tokio::time::sleep(Duration::from_secs(3)).await;
    net.clear_log();
    let dl_b = start(&b, &url, &b_dest);
    tokio::time::sleep(Duration::from_secs(2)).await;
    dl_a.cancel();
    a.off();
    let gone = finish(dl_b, |_| {}).await;
    gone.result.unwrap();
    assert_content(&b_dest, 74, SIZE);
    net.settled().await;
    rows.push([
        "(d) the first computer goes away 2 s in".into(),
        format!("{:.1} s", alone.took.as_secs_f64()),
        format!("{:.1} s", gone.took.as_secs_f64()),
        format!("{} → {}", mib(alone_bytes), mib(sent(&net.log()))),
        if has(&gone.events, "it went away") {
            "left out when it stopped answering; file right".into()
        } else {
            "left out at its first failed request; file right".into()
        },
    ]);

    println!("\n| Case | Without LAN Boost | With LAN Boost | From the internet (MiB) | Notes |");
    println!("|---|---|---|---|---|");
    for r in rows {
        println!("| {} | {} | {} | {} | {} |", r[0], r[1], r[2], r[3], r[4]);
    }
}
