//! `get` with an eD2k file's link: the file from the eD2k network, through the servers given
//! (`--ed2k-server`, `--ed2k-server-met`). Ctrl+C stops it where it is; the same command later
//! goes on from its part file.

use super::*;

/// The biggest server list (`server.met`) read (real ones are a few KB).
const SERVER_MET_MAX: usize = 4 << 20;
/// How often the progress is shown.
const SHOW: Duration = Duration::from_millis(1000);

/// What `get` takes for an eD2k link besides the link and the output.
pub(super) struct Ed2kArgs {
    pub route: mdm_engine::Route,
    /// The DNS `--dns` names; None: the app's.
    pub dns: Option<mdm_engine::DnsChoice>,
    pub link: String,
    pub output: PathBuf,
    pub servers: Vec<String>,
    pub server_met: Option<String>,
    pub seconds: Option<u64>,
}

/// Where the file goes: into `output` under the link's name when it is a folder, else `output`.
fn destination(output: &std::path::Path, link: &mdm_ed2k::FileLink) -> PathBuf {
    if output.is_dir() {
        output.join(mdm_engine::naming::sanitize(&link.name))
    } else {
        output.to_owned()
    }
}

/// The servers: those given, then a server list's (fetched as `get` fetches a file: `net`).
async fn servers(
    given: &[String],
    met: Option<&url::Url>,
    net: &Options,
) -> anyhow::Result<Vec<mdm_ed2k::ServerAddr>> {
    let mut out: Vec<mdm_ed2k::ServerAddr> = Vec::new();
    for s in given {
        let a = mdm_ed2k::ServerAddr::parse(s)
            .with_context(|| format!("`{s}`: an eD2k server is host:port"))?;
        if !out.contains(&a) {
            out.push(a);
        }
    }
    if let Some(url) = met {
        let mut resp = mdm_engine::http_client(net, url)?
            .get(url.clone())
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .with_context(|| format!("the server list at {url}"))?;
        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await? {
            body.extend_from_slice(&chunk);
            anyhow::ensure!(
                body.len() <= SERVER_MET_MAX,
                "the server list at {url} is too big"
            );
        }
        let list = mdm_ed2k::parse_server_met(&body)
            .map_err(|e| anyhow::anyhow!("the server list at {url}: {e}"))?;
        for s in list {
            let a = mdm_ed2k::ServerAddr::parse(&s.addr.to_string())
                .context("a server list's address")?;
            if !out.contains(&a) {
                out.push(a);
            }
        }
    }
    Ok(out)
}

/// Download an eD2k file's link (`get ed2k://|file|…|/`).
pub(super) async fn get(a: Ed2kArgs, json: bool, app: Option<&dyn FromApp>) -> anyhow::Result<()> {
    let link = match mdm_ed2k::Link::parse(&a.link) {
        Ok(mdm_ed2k::Link::File(f)) => f,
        Ok(_) => anyhow::bail!(
            "a server's or a server list's link: give it as --ed2k-server or --ed2k-server-met"
        ),
        Err(e) => anyhow::bail!("not an eD2k file's link: {e}"),
    };
    let met = a.server_met.as_deref().map(|m| {
        url::Url::parse(m).with_context(|| format!("`{m}`: not an address (http or https)"))
    });
    let met = met.transpose()?;
    // The app's proxy and DNS (a proxy can differ by address: the server list's, the only one
    // there is), the command line's choices over them.
    let any = url::Url::parse("http://ed2k.invalid/").expect("an address");
    let mut net = app_options(app, met.as_ref().unwrap_or(&any), 1).await;
    net.route = a.route.clone();
    if let Some(dns) = a.dns {
        net.dns = dns;
    }
    let servers = servers(&a.servers, met.as_ref(), &net).await?;
    if servers.is_empty() && link.sources.is_empty() {
        anyhow::bail!(
            "no eD2k server and no source in the link: give one with --ed2k-server host:port or \
             --ed2k-server-met <address of a server.met>"
        );
    }
    let dest = destination(&a.output, &link);
    let cfg = mdm_ed2k::Config {
        user_hash: mdm_ed2k::new_user_hash(),
        servers,
        route: a.route,
        dns: net.dns,
        ..mdm_ed2k::Config::default()
    };
    let client = mdm_ed2k::Client::new(cfg, tokio::runtime::Handle::current());
    let dl = client.download(link, dest, mdm_ed2k::Options::default());
    let started = Instant::now();
    let mut tick = tokio::time::interval(SHOW);
    let mut stopping = false;
    let phase = loop {
        tokio::select! {
            _ = tick.tick() => {}
            _ = tokio::signal::ctrl_c() => {
                stopping = true;
                dl.stop();
            }
        }
        if a.seconds.is_some_and(|n| started.elapsed().as_secs() >= n) && !stopping {
            stopping = true;
            dl.stop();
        }
        let v = dl.view();
        show(&v, json);
        if v.phase.ended() {
            break v;
        }
    };
    if !json {
        println!();
    }
    client.shutdown();
    let secs = started.elapsed().as_secs_f64();
    match phase.phase {
        mdm_ed2k::Phase::Done => {
            if json {
                emit(
                    json!({ "event": "done", "path": phase.file, "size": phase.size, "seconds": secs }),
                );
            } else {
                println!("saved {} in {secs:.1}s", phase.file.display());
            }
            Ok(())
        }
        mdm_ed2k::Phase::Stopped => {
            if json {
                emit(json!({ "event": "stopped", "downloaded": phase.done, "seconds": secs }));
            } else {
                println!(
                    "stopped; {} bytes there. The same command goes on from them.",
                    phase.done
                );
            }
            Ok(())
        }
        _ => Err(anyhow::anyhow!(
            phase.error.unwrap_or_else(|| "the download failed".into())
        )),
    }
}

/// One progress line (or `--json` object).
fn show(v: &mdm_ed2k::View, json: bool) {
    if json {
        emit(json!({
            "event": "progress",
            "phase": format!("{:?}", v.phase),
            "downloaded": v.done,
            "size": v.size,
            "speed": v.speed,
            "peers": v.peers.len(),
            "sources": v.sources,
            "queue_rank": v.queue_rank,
            "server": v.server.as_ref().map(|s| s.addr.to_string()),
            "server_name": v.server.as_ref().map(|s| s.name.clone()),
            "logged_in": v.server.as_ref().is_some_and(|s| s.connected),
            "low_id": v.server.as_ref().is_some_and(|s| s.low_id),
        }));
        return;
    }
    let pct = 100.0 * v.done as f64 / v.size.max(1) as f64;
    let queue = v
        .queue_rank
        .map_or(String::new(), |r| format!("  queued #{r}"));
    print!(
        "\r{:?} {pct:5.1}% {} / {}  {:.0} KB/s  sources {}  peers {}{queue}      ",
        v.phase,
        v.done,
        v.size,
        v.speed as f64 / 1024.0,
        v.sources,
        v.peers.len()
    );
    std::io::stdout().flush().ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder takes the link's name (made safe for the disk); a path is the file's own.
    #[test]
    fn the_file_goes_where_output_says() {
        let link = mdm_ed2k::FileLink::parse(
            "ed2k://|file|a%3Fb.iso|10|0123456789ABCDEF0123456789ABCDEF|/",
        )
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let d = destination(dir.path(), &link);
        assert_eq!(d.parent(), Some(dir.path()));
        assert!(!d.file_name().unwrap().to_string_lossy().contains('?'));
        let file = dir.path().join("mine.iso");
        assert_eq!(destination(&file, &link), file);
    }
}
