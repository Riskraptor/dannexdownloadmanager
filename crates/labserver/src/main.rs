use std::io::Write;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use anyhow::Context;
use clap::Parser;
use mdm_labserver::{Config, Faults, LabServer};

/// HTTP Range test server with a request log and fault injection.
#[derive(Parser)]
struct Args {
    /// Address to listen on.
    #[arg(long, default_value = "127.0.0.1:8090")]
    bind: SocketAddr,
    /// Default faults, query-string syntax, e.g. "rate=1M&max_conns=2".
    /// Per-URL query parameters override these.
    #[arg(long, default_value = "")]
    faults: String,
    /// Another treatment for one client address (several times for several), e.g.
    /// "127.0.0.2:line=2M&gone_after=5M": a line its responses share, dead after that many
    /// bytes (cut=1: its connections break instead of going silent), and any fault.
    #[arg(long)]
    client: Vec<String>,
    /// Also append every log entry as a JSON line to this file.
    #[arg(long)]
    log_file: Option<std::path::PathBuf>,
    /// Serve the real files of this folder at /files/NAME (archives for the link grabber's tests).
    #[arg(long)]
    files: Option<std::path::PathBuf>,
    /// Also serve the same generated files over FTP on this address (ftp://ADDR/gen/8M/a.bin).
    #[arg(long)]
    ftp: Option<SocketAddr>,
    /// The FTP server's TLS: "explicit" (ftpes://, AUTH TLS) or "implicit" (ftps://). Its
    /// certificate comes from a test CA made at start, so clients must be told to trust it.
    #[arg(long, requires = "ftp")]
    ftp_tls: Option<String>,
    /// The login FTP sessions must give, "user:password" (else any).
    #[arg(long, requires = "ftp")]
    ftp_login: Option<String>,
    /// Bytes per second per FTP transfer, e.g. 2M.
    #[arg(long, requires = "ftp")]
    ftp_rate: Option<String>,
    /// A folder of .torrent files for /rss/dir.xml (the RSS tests' downloads).
    #[arg(long)]
    rss_dir: Option<std::path::PathBuf>,
    /// Serve HTTPS (as localhost, from a test CA made at start, written next to the log or
    /// printed) instead of HTTP: `browser_only` then looks at the TLS handshake too.
    #[arg(long)]
    tls: bool,
    /// Over HTTPS, offer HTTP/2 too (ALPN h2, then http/1.1).
    #[arg(long, requires = "tls")]
    h2: bool,
    /// Over HTTPS, cap each TCP connection at this many bytes/s, e.g. 2M (all of an HTTP/2
    /// connection's streams together; per response: the `rate` fault).
    #[arg(long, requires = "tls")]
    conn_rate: Option<String>,
    /// Also run a fake eD2k network: a server on this address naming two clients with one
    /// generated file (one sends it, one keeps DDM in its queue); its link is printed.
    #[arg(long)]
    ed2k: Option<std::net::SocketAddrV4>,
    /// The fake eD2k file's size, e.g. 200M (held in memory).
    #[arg(long, default_value = "64M")]
    ed2k_size: String,
    /// The fake eD2k file's name in its link.
    #[arg(long, default_value = "lab-file.iso")]
    ed2k_name: String,
    /// About how fast the fake eD2k client sends, per second, e.g. 1M.
    #[arg(long, default_value = "1M")]
    ed2k_rate: String,
    /// Also write the fake eD2k file's link to this file.
    #[arg(long, requires = "ed2k")]
    ed2k_link_file: Option<std::path::PathBuf>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let faults = Faults::parse(&args.faults).context("--faults")?;
    let conn_rate = match args.conn_rate.as_deref() {
        Some(r) => Some(mdm_labserver::content::parse_size(r).context("--conn-rate")?),
        None => None,
    };
    let file = match &args.log_file {
        Some(p) => Some(Mutex::new(
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)?,
        )),
        None => None,
    };
    let on_log = Arc::new(move |e: &mdm_labserver::LogEntry| {
        let line = serde_json::to_string(e).expect("log entry serializes");
        println!("{line}");
        if let Some(f) = &file {
            let _ = writeln!(f.lock().unwrap(), "{line}");
        }
    });
    let mut server = LabServer::start(Config {
        bind: args.bind,
        faults,
        on_log: Some(on_log),
        files: args.files.clone(),
        rss_dir: args.rss_dir,
        tls: args.tls,
        h2: args.h2,
        conn_rate,
    })
    .await?;
    for c in &args.client {
        let (ip, how) = c.split_once(':').context("--client ADDRESS:FAULTS")?;
        let how = mdm_labserver::Client::parse(how).map_err(anyhow::Error::msg)?;
        server.set_client(ip.parse().context("--client's address")?, Some(how));
    }
    eprintln!(
        "labserver listening on {}  (GET / for help)",
        server.url("")
    );
    if let Some(ca) = server.ca_der() {
        let path =
            std::env::temp_dir().join(format!("mdm-labserver-ca-{}.der", server.addr().port()));
        std::fs::write(&path, ca)?;
        eprintln!("its test CA's certificate (DER): {}", path.display());
    }
    let _ftp = match args.ftp {
        Some(bind) => {
            use mdm_labserver::ftp::{FtpConfig, FtpServer, FtpTls};
            let tls = match args.ftp_tls.as_deref() {
                None => FtpTls::None,
                Some("explicit") => FtpTls::Explicit,
                Some("implicit") => FtpTls::Implicit,
                Some(other) => anyhow::bail!("--ftp-tls: {other:?} (explicit or implicit)"),
            };
            let login = match args.ftp_login.as_deref() {
                Some(l) => Some(
                    l.split_once(':')
                        .map(|(u, p)| (u.to_owned(), p.to_owned()))
                        .context("--ftp-login: user:password")?,
                ),
                None => None,
            };
            let rate = match args.ftp_rate.as_deref() {
                Some(r) => Some(mdm_labserver::content::parse_size(r).context("--ftp-rate")?),
                None => None,
            };
            let ftp = FtpServer::start(
                bind,
                FtpConfig {
                    login,
                    tls,
                    rate,
                    ..FtpConfig::default()
                },
            )
            .await?;
            eprintln!("labserver FTP on {}", ftp.url("/gen/8M/a.bin"));
            Some(ftp)
        }
        None => None,
    };
    if let Some(bind) = args.ed2k {
        let size = mdm_labserver::content::parse_size(&args.ed2k_size).context("--ed2k-size")?;
        let rate = mdm_labserver::content::parse_size(&args.ed2k_rate).context("--ed2k-rate")?;
        let lab = mdm_labserver::ed2k::start(bind, &args.ed2k_name, size, rate).await?;
        eprintln!(
            "labserver eD2k server on {} (ed2k://|server|{}|{}|/), its file: {}",
            lab.server,
            lab.server.ip(),
            lab.server.port(),
            lab.link
        );
        if let Some(path) = &args.ed2k_link_file {
            std::fs::write(path, &lab.link)?;
        }
    }
    server.wait().await;
    Ok(())
}
