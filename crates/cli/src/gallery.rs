//! `gallery-get`: an image gallery's files, listed by DDM's gallery helper, downloaded by DDM's engine
//! (#769).

use super::*;

// `GalleryGet`'s arguments; its help is the doc comment on its variant of `Cmd`.
#[derive(Args)]
pub(super) struct GalleryGet {
    /// The gallery's address (a Wikimedia Commons category, a Flickr album, ...).
    url: String,
    /// Folder to save into: a folder named after the gallery is made there.
    #[arg(short, long, default_value = ".")]
    output: PathBuf,
    /// At most this many files (the first the site lists).
    #[arg(long)]
    pub(super) limit: Option<u64>,
    /// Connections (1 to 128), as `get`'s: DDM's engine downloads the files gallery-dl
    /// lists (#769), this many at once (fewer files sharing them as the last ones come).
    #[arg(short, long, default_value_t = Options::default().max_connections,
          value_parser = clap::value_parser!(u32).range(1..=MAX_CONNECTIONS_UNLOCKED as i64))]
    pub(super) connections: u32,
    /// The network adapter the gallery helper and the files go through (#35), as `get
    /// --adapter`. Without it, the one chosen in the app's Options → Proxy / Socks, if any.
    #[arg(long)]
    adapter: Option<String>,
}

impl GalleryGet {
    pub(super) async fn run(self, json: bool, app: Option<&dyn FromApp>) -> anyhow::Result<()> {
        use mdm_tools::video::State;
        let GalleryGet {
            url,
            output,
            limit,
            connections,
            adapter,
        } = self;
        let way = hold(app, adapter.as_deref()).await?;
        let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
        // A gallery-dl of the person's too old for DDM is passed over (#236), said plainly.
        let old = mdm_tools::gallery::chosen_too_old(&dir).map(|old| {
            format!(
                "your own gallery program {} ({}) is too old: DDM needs {} or newer",
                old.version,
                old.exe.display(),
                mdm_tools::gallery::OLDEST
            )
        });
        let tool = mdm_tools::gallery::installed(&dir).ok_or_else(|| match &old {
            Some(why) => anyhow::anyhow!("{why}; run install-gallery-helper for DDM's own copy"),
            None => anyhow::anyhow!("DDM can't download galleries yet: run install-gallery-helper"),
        })?;
        if let Some(why) = &old {
            if tool.is_system() {
                eprintln!("{why}: using the system's, {}", tool.exe.display());
            } else {
                eprintln!("{why}: using DDM's own copy, {}", tool.version);
            }
        }
        if !mdm_tools::gallery::handles(&tool, &url)? {
            anyhow::bail!("DDM can't read a gallery at this address");
        }
        let name = mdm_tools::gallery::name_of(&url::Url::parse(&url)?);
        // (Whole: the helper, which runs in a folder of DDM's, names the files by it.)
        let folder = mdm_tools::proc::absolute(&output.join(name));
        let ask = mdm_tools::gallery::Ask { limit, rate: None };
        // DDM's engine downloads the files gallery-dl lists (#769), as `get` downloads one.
        let job = mdm_tools::gallery::GalleryJob::start(
            &tool,
            &url,
            &folder,
            &ask,
            &Default::default(),
            Some(video_engine(connections, &way)),
        )?;
        let p = loop {
            let p = job.progress();
            if p.state != State::Running {
                break p;
            }
            if !json {
                let files = job.files();
                match files.listed {
                    Some(n) => eprint!(
                        "\r{} of {n} files, {} bytes so far",
                        files.done, p.downloaded
                    ),
                    None => eprint!("\r{} files, {} bytes so far", files.done, p.downloaded),
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        };
        if !json {
            eprintln!();
        }
        for (_, e) in &p.events {
            eprintln!("{}", mdm_tools::words::own(e));
        }
        match p.state {
            State::Done(f) => {
                if json {
                    emit(json!({ "folder": f, "bytes": p.downloaded }));
                } else {
                    println!("saved into {}", f.display());
                }
                Ok(())
            }
            State::Failed(e) => anyhow::bail!(e),
            _ => anyhow::bail!("stopped"),
        }
    }
}
