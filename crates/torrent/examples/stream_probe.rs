//! How soon a torrent's video plays, as a player reads it while it downloads: a swarm on this
//! computer (seeders of different speeds, everything on loopback, so no firewall question), then,
//! each run from a fresh session, the times a player waits: for the file's first bytes, for its
//! end (where an MP4 or MKV keeps the index a player reads as it opens the file), for the first
//! 8 MiB (its start buffer), and for 2 MiB after a jump to the middle. For comparing the engine
//! before and after a change to how it streams: build and run it with each.
//!
//!   cargo run -p mdm-torrent --example stream_probe -- [options]
//!
//! Options: `--runs N` (3 by default), `--size MB` (the file, 200 by default), `--piece KB`
//! (1024 by default), `--seeders 700,450,300,200,150,100` (each seeder's upload limit, KB/s),
//! `--out DIR` (the swarm's files; a temporary folder by default), `--label TEXT`. Prints a line a
//! run, then a Markdown row of each time's middle run.

use std::io::{SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mdm_torrent::{Config, Phase, PieceOrder, Torrents, librqbit};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

const MIB: u64 = 1 << 20;

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut value = |name: &str| {
        let i = args.iter().position(|a| a == name)?;
        args.remove(i);
        Some(args.remove(i))
    };
    let runs: usize = value("--runs").map_or(3, |s| s.parse().expect("a number of runs"));
    let size: u64 = value("--size").map_or(200, |s| s.parse().expect("MB")) * MIB;
    let piece: u32 = value("--piece").map_or(1024, |s| s.parse::<u32>().expect("KB")) << 10;
    let rates: Vec<u64> = value("--seeders")
        .unwrap_or_else(|| "700,450,300,200,150,100".to_owned())
        .split(',')
        .map(|r| r.trim().parse::<u64>().expect("KB/s") << 10)
        .collect();
    let label = value("--label").unwrap_or_else(|| "this build".to_owned());
    let temp = tempfile::tempdir().expect("a temporary folder");
    let out = value("--out").map_or_else(|| temp.path().to_path_buf(), PathBuf::from);

    let data = out.join("data").join("Probe");
    write_file(&data.join("film.mkv"), size);
    let spawner = librqbit::spawn_utils::BlockingSpawner::new(4);
    let torrent = librqbit::create_torrent(
        &data,
        librqbit::CreateTorrentOptions {
            name: Some("Probe"),
            trackers: Vec::new(),
            piece_length: Some(piece),
        },
        &spawner,
    )
    .await
    .expect("torrent made")
    .as_bytes()
    .expect("torrent written")
    .to_vec();

    let mut seeders = Vec::new();
    let mut peers = Vec::new();
    for (n, rate) in rates.iter().enumerate() {
        let t = Torrents::start(Config {
            dht: false,
            upnp: false,
            lsd: false,
            offline: true,
            ..Config::new(out.join(format!("seeder{n}")))
        })
        .await
        .expect("seeder started");
        t.set_upload_limit(Some(*rate));
        let hash = t
            .add(&torrent, &data, None, Vec::new(), false)
            .await
            .expect("seeding");
        while t.stats(&hash).expect("listed").phase != Phase::Finished {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        peers.push(t.listen_addr().expect("listening"));
        seeders.push(t);
    }
    println!(
        "{} seeders ({} KB/s), a {} MiB file in {} KiB pieces",
        rates.len(),
        rates
            .iter()
            .map(|r| (r >> 10).to_string())
            .collect::<Vec<_>>()
            .join(", "),
        size / MIB,
        piece >> 10
    );

    let mut all = Vec::new();
    for run in 0..runs {
        let dir = out.join(format!("run{run}"));
        let t = Torrents::start(Config {
            dht: false,
            upnp: false,
            lsd: false,
            offline: true,
            ..Config::new(dir.join("state"))
        })
        .await
        .expect("player's session started");
        let started = Instant::now();
        let hash = t
            .add(&torrent, &dir.join("got"), None, peers.clone(), false)
            .await
            .expect("added");
        // As the player sets it (player_cmds.rs).
        t.set_order(
            &hash,
            PieceOrder::InOrder {
                first_and_last_first: true,
            },
        )
        .expect("ordered");
        let mut s = t.stream(&hash, 0).await.expect("a stream");
        let mut buf = vec![0u8; 64 << 10];
        s.read_exact(&mut buf).await.expect("the first bytes");
        let first = started.elapsed();
        s.seek(SeekFrom::Start(size - MIB)).await.expect("seek");
        read(&mut s, MIB).await;
        let index = started.elapsed();
        s.seek(SeekFrom::Start(64 << 10)).await.expect("seek");
        read(&mut s, 8 * MIB - (64 << 10)).await;
        let buffer = started.elapsed();
        let jump_at = Instant::now();
        s.seek(SeekFrom::Start(size / 2)).await.expect("seek");
        read(&mut s, 2 * MIB).await;
        let jump = jump_at.elapsed();
        drop(s);
        t.stop().await;
        let _ = std::fs::remove_dir_all(&dir);
        println!(
            "run {run}: first bytes {:.1} s, end read {:.1} s, 8 MiB in {:.1} s, middle {:.1} s",
            first.as_secs_f64(),
            index.as_secs_f64(),
            buffer.as_secs_f64(),
            jump.as_secs_f64()
        );
        std::io::stdout().flush().ok();
        all.push([first, index, buffer, jump]);
    }
    let middle = |i: usize| {
        let mut v: Vec<f64> = all.iter().map(|r| r[i].as_secs_f64()).collect();
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    println!("| build | first bytes | end read | 8 MiB read | middle, 2 MiB |");
    println!("|---|---|---|---|---|");
    println!(
        "| {label} | {:.1} s | {:.1} s | {:.1} s | {:.1} s |",
        middle(0),
        middle(1),
        middle(2),
        middle(3)
    );
    for t in seeders {
        t.stop().await;
    }
}

async fn read(s: &mut (impl tokio::io::AsyncRead + Unpin), mut left: u64) {
    let mut buf = vec![0u8; 256 << 10];
    while left > 0 {
        let n = s
            .read(&mut buf[..left.min(256 << 10) as usize])
            .await
            .expect("read");
        assert!(n > 0, "the stream ended early");
        left -= n as u64;
    }
}

/// Pseudo-random bytes (xorshift), so no two pieces are alike; kept when already there.
fn write_file(path: &Path, size: u64) {
    if path.metadata().is_ok_and(|m| m.len() == size) {
        return;
    }
    std::fs::create_dir_all(path.parent().expect("in a folder")).expect("folder");
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).expect("file"));
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut buf = vec![0u8; MIB as usize];
    let mut left = size;
    while left > 0 {
        for c in buf.as_chunks_mut::<8>().0 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            c.copy_from_slice(&x.to_le_bytes());
        }
        let n = left.min(MIB) as usize;
        f.write_all(&buf[..n]).expect("written");
        left -= n as u64;
    }
}
