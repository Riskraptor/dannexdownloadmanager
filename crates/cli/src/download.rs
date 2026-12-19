//! `get` and `resume`: one file's download as the app's own go (its proxy, DNS, network adapter
//! and User-Agent; through its debrid accounts unless `--direct`), with the options the command
//! line gives it over those.

use super::*;

// `Get`'s arguments; its help is the doc comment on its variant of `Cmd`.
#[derive(Args)]
pub(super) struct Get {
    /// The address to download (http, https or ftp), or an eD2k file's link
    /// ("ed2k://|file|<name>|<size>|<hash>|/").
    pub(super) url: String,
    /// Folder to save into (name from the server), or a file path ending in a name.
    #[arg(short, long, default_value = ".")]
    output: PathBuf,
    /// Maximum connections (1 to 128).
    #[arg(short, long, default_value_t = Options::default().max_connections,
          value_parser = clap::value_parser!(u32).range(1..=MAX_CONNECTIONS_UNLOCKED as i64))]
    connections: u32,
    /// Extra request header, e.g. "Referer: https://example.com/" (repeatable).
    #[arg(short = 'H', long = "header")]
    headers: Vec<String>,
    /// The finished file must have this hash: hex MD5 / SHA-1 / SHA-256 / SHA-512 / CRC32,
    /// optionally named ("sha256:…").
    #[arg(long, value_parser = parse_checksum)]
    checksum: Option<mdm_engine::verify::Hash>,
    /// The DNS that looks the names up: "system"; a service and how to ask it,
    /// "cloudflare-https", "quad9-tls", "google-plain", "adguard-https", "nextdns-tls"; DNS
    /// servers' addresses, "9.9.9.9,149.112.112.112"; or a DNS-over-HTTPS address,
    /// "https://dns.example/dns-query". No falling back to the system's DNS. Without it, the
    /// DNS chosen in the app's Options → Connection (the system's when none is).
    #[arg(long, value_parser = parse_dns)]
    pub(super) dns: Option<mdm_engine::DnsChoice>,
    /// The network adapter every connection goes through (#35): its name ("Ethernet",
    /// "wg0") or one of its addresses. When it isn't there or has no address, nothing is
    /// sent and the download fails. Without it, the one chosen in the app's Options →
    /// Proxy / Socks, if any.
    #[arg(long)]
    pub(super) adapter: Option<String>,
    /// Over several internet connections at once: their names ("Wi-Fi,Ethernet"), kinds
    /// ("phone") or addresses, separated by commas; without any, those ticked in the app's
    /// Options → Connection → Internet connections. Without it, as set there.
    #[arg(long, value_name = "NAMES", num_args = 0..=1, default_missing_value = "",
          value_delimiter = ',', conflicts_with = "adapter")]
    pub(super) networks: Option<Vec<String>>,
    /// Download the address itself, never through a debrid account. Without it, a link
    /// from a file host that an account in the app's Options → Accounts takes goes through
    /// that account, as in the app.
    #[arg(long)]
    direct: bool,
    /// Only this address's server: no other servers with the same file (on in the app's
    /// Options → Connection, "Use other servers with the same file", and here unless said).
    #[arg(long)]
    one_server: bool,
    /// For an eD2k link: an eD2k server to ask for the file's sources, host:port (repeatable;
    /// tried in order).
    #[arg(long = "ed2k-server", value_name = "HOST:PORT")]
    ed2k_servers: Vec<String>,
    /// For an eD2k link: the address of a server list (server.met) whose servers are asked.
    #[arg(long, value_name = "URL")]
    ed2k_server_met: Option<String>,
    /// For an eD2k link: stop after this many seconds (a test run); the same command later
    /// goes on from what is there.
    #[arg(long)]
    seconds: Option<u64>,
}

impl Get {
    pub(super) async fn run(self, json: bool, app: Option<&dyn FromApp>) -> anyhow::Result<()> {
        let Get {
            url,
            output,
            connections,
            headers,
            checksum,
            dns,
            adapter,
            networks,
            direct,
            one_server,
            ed2k_servers,
            ed2k_server_met,
            seconds,
        } = self;
        if mdm_ed2k::link::is_ed2k(&url) {
            let args = Ed2kArgs {
                route: hold(app, adapter.as_deref()).await?.route,
                dns,
                link: url,
                output,
                servers: ed2k_servers,
                server_met: ed2k_server_met,
                seconds,
            };
            return crate::ed2k::get(args, json, app).await;
        }
        let url = url::Url::parse(url.trim())
            .with_context(|| format!("`{url}`: not an address (http, https or ftp)"))?;
        let dest = if output.is_dir() {
            Destination::Dir(output)
        } else {
            Destination::File(output)
        };
        let headers = parse_headers(&headers)?;
        let mut opts = app_options(app, &url, connections).await;
        opts.checksum = checksum;
        opts.multi_source = !one_server;
        if let Some(dns) = dns {
            opts.dns = dns;
        }
        if let Some(a) = adapter {
            // Worked out once, as the app does each second (a missing adapter: Down).
            opts.route = mdm_engine::net::route_for(&a, &mdm_engine::net::adapters());
            opts.networks = None;
        }
        if let Some(names) = networks {
            opts.networks = match app {
                Some(app) => app.networks(&names).map_err(anyhow::Error::msg)?,
                None => anyhow::bail!("--networks needs Dannex Download Manager's own program"),
            };
        }
        let opts = through_account(app, &url, direct, opts, json).await?;
        let req = Request { url, headers, dest };
        watch(Download::start(req, opts), json).await
    }
}

// `Resume`'s arguments; its help is the doc comment on its variant of `Cmd`.
#[derive(Args)]
pub(super) struct Resume {
    /// The `<file>.ddm.json` next to the unfinished download.
    state: PathBuf,
    /// Maximum connections (1 to 128).
    #[arg(short, long, default_value_t = Options::default().max_connections,
          value_parser = clap::value_parser!(u32).range(1..=MAX_CONNECTIONS_UNLOCKED as i64))]
    connections: u32,
    /// Extra request header, e.g. "Cookie: id=1" (repeatable).
    #[arg(short = 'H', long = "header")]
    headers: Vec<String>,
    /// Continue from the address itself, never through a debrid account (see `get`).
    #[arg(long)]
    direct: bool,
    /// Only this address's server: no other servers with the same file (on in the app's
    /// Options → Connection, "Use other servers with the same file", and here unless said).
    #[arg(long)]
    one_server: bool,
}

impl Resume {
    pub(super) async fn run(self, json: bool, app: Option<&dyn FromApp>) -> anyhow::Result<()> {
        let Resume {
            state,
            connections,
            headers,
            direct,
            one_server,
        } = self;
        let opts = match mdm_engine::state::ResumeState::load(&state) {
            Ok(saved) => {
                let mut own = app_options(app, &saved.url, connections).await;
                own.multi_source = !one_server;
                // Through the account its address goes through (#44): the link a service gave
                // expires, and the service gives a new one.
                through_account(app, &saved.url, direct, own, json).await?
            }
            // Download::resume says what is wrong with it.
            Err(_) => opts(connections),
        };
        let dl = Download::resume(state, parse_headers(&headers)?, opts)?;
        watch(dl, json).await
    }
}

/// The options a download of `url` starts with: the app's own downloads' (its proxy, its DNS,
/// its network adapter and its User-Agent, from its settings), else the engine's defaults
/// through the system's proxy ([`opts`]); `connections` as the command line says.
pub(super) async fn app_options(
    app: Option<&dyn FromApp>,
    url: &url::Url,
    connections: u32,
) -> Options {
    let own = match app {
        Some(app) => app.options(url).await,
        None => None,
    };
    Options {
        max_connections: connections,
        ..own.unwrap_or_else(|| opts(connections))
    }
}

/// `opts` with the unlocker for `url` (#44), unless `direct` or there are no accounts; says
/// which service the download goes through.
pub(super) async fn through_account(
    accounts: Option<&dyn FromApp>,
    url: &url::Url,
    direct: bool,
    mut opts: Options,
    json: bool,
) -> anyhow::Result<Options> {
    let Some(accounts) = accounts.filter(|_| !direct) else {
        return Ok(opts);
    };
    // As the app: a service that can't say which hosts it takes isn't asked; the address is
    // downloaded itself (said on stderr, not in the JSON output).
    let unlocker = accounts.unlocker(url, &opts).await.unwrap_or_else(|e| {
        eprintln!("warning: {e}; downloading the address itself");
        None
    });
    if let Some(u) = &unlocker {
        if json {
            emit(json!({ "event": "through", "service": u.name() }));
        } else {
            println!("through {}", u.name());
        }
    }
    opts.unlocker = unlocker;
    Ok(opts)
}

/// A download's options: the app's defaults (the system's proxy; the default browser's
/// User-Agent, #668, and DDM's former one once if a site refuses it, #372).
pub(super) fn opts(connections: u32) -> Options {
    Options {
        max_connections: connections,
        proxy: Proxy::System,
        agent_fallback: Some(mdm_engine::agent::IE11_USER_AGENT.to_owned()),
        ..Options::default()
    }
}

/// `--dns`: see [`Cmd::Get`].
fn parse_dns(s: &str) -> Result<mdm_engine::DnsChoice, String> {
    use mdm_engine::DnsChoice;
    use mdm_engine::dns::{Dns, Mode, Preset, parse_servers};
    let s = s.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("system") {
        return Ok(DnsChoice::default());
    }
    if s.starts_with("https://") {
        return Ok(DnsChoice {
            dns: Dns::Https {
                url: s.to_owned(),
                bootstrap: Vec::new(),
            },
            fallback: false,
            label: s.to_owned(),
        });
    }
    if let Some((id, how)) = s.rsplit_once('-')
        && let Some(p) = Preset::by_id(&id.to_ascii_lowercase())
    {
        let mode = match how.to_ascii_lowercase().as_str() {
            "plain" => Mode::Plain,
            "tls" => Mode::Tls,
            "https" => Mode::Https,
            _ => return Err(format!("`{how}`: plain, tls or https")),
        };
        if !p.offers(mode) {
            return Err(format!("{} isn't offered as {how}", p.name));
        }
        return Ok(p.choice(mode, "", false, format!("{} ({how})", p.name)));
    }
    let servers = parse_servers(s, 53).map_err(|bad| {
        format!("`{bad}`: not a DNS server's address, a service or an https:// address")
    })?;
    Ok(DnsChoice {
        dns: Dns::Plain(servers),
        fallback: false,
        label: s.to_owned(),
    })
}

fn parse_checksum(s: &str) -> Result<mdm_engine::verify::Hash, String> {
    mdm_engine::verify::Hash::parse(s)
        .ok_or_else(|| "not a checksum (hex MD5, SHA-1, SHA-256, SHA-512 or CRC32)".into())
}

fn parse_headers(raw: &[String]) -> anyhow::Result<HeaderMap> {
    let mut headers = HeaderMap::new();
    for h in raw {
        let (k, v) = h
            .split_once(':')
            .with_context(|| format!("header `{h}` needs `Name: value`"))?;
        headers.insert(
            HeaderName::try_from(k.trim())?,
            HeaderValue::try_from(v.trim())?,
        );
    }
    Ok(headers)
}
