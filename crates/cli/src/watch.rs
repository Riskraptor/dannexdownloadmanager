//! A download followed in the terminal: its progress (or `--json` lines), Ctrl+C to pause it, how it
//! ended.

use super::*;

/// How often `watch` looks at the download: it ends this soon after the download does (looking
/// once a progress tick, it ended up to half a second late: a 256 KiB file took 0.6 s).
const POLL: Duration = Duration::from_millis(25);
/// How often `watch` shows the progress (a `progress` line).
const SHOW: Duration = Duration::from_millis(500);

/// Print progress until the download ends; Ctrl+C pauses it (state is saved). `json`: one
/// `progress` line per tick (`SHOW`) and one at the end, then `done` or `paused`.
pub(super) async fn watch(dl: Download, json: bool) -> anyhow::Result<()> {
    let started = Instant::now();
    let mut last = (Instant::now(), 0u64);
    let mut speed = 0.0;
    let mut tick = tokio::time::interval(POLL);
    let mut shown: Option<Instant> = None;
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            _ = tokio::signal::ctrl_c() => {
                dl.cancel();
                if !json {
                    println!("\npausing…");
                }
            }
        }
        let s = dl.snapshot();
        let running = matches!(
            s.state,
            State::Probing | State::Downloading | State::Completing
        );
        if running && shown.is_some_and(|t| t.elapsed() < SHOW) {
            continue;
        }
        shown = Some(Instant::now());
        let dt = last.0.elapsed().as_secs_f64().max(1e-3);
        let inst = s.downloaded.saturating_sub(last.1) as f64 / dt;
        speed = if speed == 0.0 {
            inst
        } else {
            0.7 * speed + 0.3 * inst
        };
        last = (Instant::now(), s.downloaded);
        let active = s
            .connections
            .iter()
            .filter(|c| matches!(c.status, ConnStatus::Receiving))
            .count();
        // Over several internet connections: what each brings.
        let over = dl.networks().map(|n| n.list).unwrap_or_default();
        if json {
            let mut line = json!({
                "event": "progress",
                "downloaded": s.downloaded,
                "size": s.size,
                "speed": speed as u64,
                "connections": active,
                "segments": s.segments.len(),
            });
            if !over.is_empty() {
                line["networks"] = over.iter().map(network).collect();
            }
            emit(line);
        } else {
            let pct = s.size.map_or(String::new(), |t| {
                format!("{:5.1}% ", 100.0 * s.downloaded as f64 / t.max(1) as f64)
            });
            print!(
                "\r{pct}{} / {}  {}/s  conns {active}  segs {}   ",
                mb(s.downloaded),
                s.size.map_or("?".into(), mb),
                mb(speed as u64),
                s.segments.len()
            );
            for n in over.iter().filter(|n| n.downloaded > 0) {
                print!(" {} {}/s  ", n.name, mb(n.speed));
            }
            std::io::stdout().flush().ok();
        }
        if !running {
            break;
        }
    }
    if !json {
        println!();
    }
    let file = dl.snapshot().file;
    let doubt = dl.doubt();
    let brought: Vec<String> = dl
        .networks()
        .map(|n| n.list)
        .unwrap_or_default()
        .iter()
        .filter(|n| n.downloaded > 0)
        .map(|n| format!("{} {}", n.name, mb(n.downloaded)))
        .collect();
    match dl.wait().await {
        Ok(out) => {
            let secs = started.elapsed().as_secs_f64();
            if json {
                emit(
                    json!({ "event": "done", "path": out.path, "size": out.size, "seconds": secs,
                            "doubt": doubt }),
                );
            } else {
                println!(
                    "saved {} ({}) in {secs:.1}s",
                    out.path.display(),
                    mb(out.size)
                );
                if !brought.is_empty() {
                    println!("over {}", brought.join(", "));
                }
                match doubt {
                    Some(mdm_engine::Doubt::Size) => println!(
                        "the server never said how long the file is: whether all of it came can't be told"
                    ),
                    Some(mdm_engine::Doubt::Checksum) => {
                        println!("the checksum the server sent isn't the file's")
                    }
                    None => {}
                }
            }
            Ok(())
        }
        Err(mdm_engine::Error::Cancelled) => {
            let state = file.map(|f| mdm_engine::state::state_path(&f));
            if json {
                emit(json!({ "event": "paused", "state": state }));
            } else if let Some(state) = state {
                println!(
                    "paused. continue with:\n  {NAME} resume \"{}\"",
                    state.display()
                );
            }
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
}

/// One network of a download, in a `progress` line.
fn network(n: &mdm_engine::NetworkView) -> serde_json::Value {
    use mdm_engine::NetworkState as S;
    let state = match &n.state {
        S::Active => "active",
        S::Unreachable => "unreachable",
        S::Refused(_) => "refused",
        S::Offline => "offline",
        S::LimitReached => "limit reached",
        S::Off => "off",
    };
    json!({
        "name": n.name,
        "state": state,
        "downloaded": n.downloaded,
        "speed": n.speed,
        "connections": n.receiving,
    })
}

fn mb(b: u64) -> String {
    format!("{:.2} MB", b as f64 / (1 << 20) as f64)
}
