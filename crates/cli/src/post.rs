//! `post-info` and `post-get`: a post's photos and videos (a Facebook, Instagram, X, TikTok,
//! Reddit, Pinterest, Threads or Tumblr post), looked up with yt-dlp and gallery-dl together as
//! the app does (`mdm_tools::post`), and downloaded each as its own file.

use super::*;

/// The helpers in DDM's tools folder, at least one of them there.
fn helpers() -> anyhow::Result<mdm_tools::post::Helpers> {
    let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
    let h = mdm_tools::post::Helpers::in_dir(&dir);
    if h.ytdlp.is_none() && h.gallery_dl.is_none() {
        anyhow::bail!(
            "DDM can't read posts yet: run install-video-helper and install-gallery-helper"
        );
    }
    Ok(h)
}

/// The post at `url`, looked up on a thread of its own (the helpers run to their end).
async fn look(url: &str) -> anyhow::Result<mdm_tools::post::Post> {
    let h = helpers()?;
    let url = url.to_owned();
    let post = tokio::task::spawn_blocking(move || {
        let stop = std::sync::atomic::AtomicBool::new(false);
        mdm_tools::post::look(&h, &url, &Default::default(), &stop)
    })
    .await?;
    for n in &post.notes {
        // A helper's words in DDM's name (mdm_tools::words), never its own.
        eprintln!("{}", mdm_tools::words::own(n));
    }
    if post.items.is_empty() {
        if post.sign_in {
            anyhow::bail!(
                "nothing found: this post needs signing in (the app reads your browser's cookies: \
                 Options → Sites Logins), or it isn't public"
            );
        }
        anyhow::bail!("no photo or video found in this post");
    }
    Ok(post)
}

fn kind_word(k: mdm_tools::post::Kind) -> &'static str {
    match k {
        mdm_tools::post::Kind::Photo => "photo",
        mdm_tools::post::Kind::Video => "video",
        mdm_tools::post::Kind::Audio => "sound",
    }
}

// `PostInfo`'s arguments; its help is the doc comment on its variant of `Cmd`.
#[derive(Args)]
pub(super) struct PostInfo {
    /// The post's address (a share link works too).
    url: String,
}

impl PostInfo {
    pub(super) async fn run(self, json: bool) -> anyhow::Result<()> {
        let post = look(&self.url).await?;
        for (i, it) in post.items.iter().enumerate() {
            let name = post.file_name(i);
            if json {
                emit(json!({
                    "index": i + 1, "kind": kind_word(it.kind), "name": name, "url": it.url,
                    "size": it.size, "approx": it.approx, "duration": it.duration,
                    "thumbnail": it.thumbnail,
                    "by": match it.how { mdm_tools::post::How::File => "file", mdm_tools::post::How::Video => "video" },
                }));
            } else {
                let size = it.size.map_or("?".into(), |s| s.to_string());
                println!(
                    "{:>3}  {:<5}  {size:>10}  {name}  {}",
                    i + 1,
                    kind_word(it.kind),
                    it.url
                );
            }
        }
        let (photos, videos) = post.counts();
        let sounds = post.items.len() - photos - videos;
        if json {
            emit(
                json!({ "name": post.name(), "photos": photos, "videos": videos, "sounds": sounds }),
            );
        } else {
            let count = |n: usize, one: &str| match n {
                1 => format!("1 {one}"),
                n => format!("{n} {one}s"),
            };
            let what: Vec<String> = [(photos, "photo"), (videos, "video"), (sounds, "sound")]
                .into_iter()
                .filter(|(n, _)| *n > 0)
                .map(|(n, w)| count(n, w))
                .collect();
            eprintln!("{}: {}", post.name(), what.join(", "));
        }
        Ok(())
    }
}

// `PostGet`'s arguments; its help is the doc comment on its variant of `Cmd`.
#[derive(Args)]
pub(super) struct PostGet {
    /// The post's address (a share link works too).
    url: String,
    /// Folder to save into: a post of several gets a folder named after it there.
    #[arg(short, long, default_value = ".")]
    output: PathBuf,
    /// The videos' quality: a selector as for `video-get` (by default each video's best up to
    /// 1080p).
    #[arg(short, long, default_value = "bv*[height<=1080]+ba/b[height<=1080]")]
    format: String,
    /// Connections per file (1 to 128), as for `get`.
    #[arg(short, long, default_value_t = Options::default().max_connections,
          value_parser = clap::value_parser!(u32).range(1..=MAX_CONNECTIONS_UNLOCKED as i64))]
    connections: u32,
}

impl PostGet {
    pub(super) async fn run(self, json: bool, route: mdm_engine::Route) -> anyhow::Result<()> {
        let PostGet {
            url,
            output,
            format,
            connections,
        } = self;
        let post = look(&url).await?;
        let engine = video_engine(connections, route);
        let dir = mdm_tools::tools_dir().ok_or_else(|| anyhow::anyhow!("no data folder"))?;
        let ffmpeg = mdm_tools::ffmpeg::installed(&dir).map(|f| f.exe);
        let ytdlp = mdm_tools::installed(&dir).map(|t| t.exe);
        let n = post.items.len();
        // Several: a folder of the post's own, as the window makes it.
        // (Whole: the helpers run in a folder of DDM's.)
        let output = mdm_tools::proc::absolute(&output);
        let folder = if n > 1 {
            output.join(post.name())
        } else {
            output
        };
        std::fs::create_dir_all(&folder)?;
        let mut failed = 0;
        for (i, it) in post.items.iter().enumerate() {
            let name = post.file_name(i);
            let free = mdm_engine::naming::stem_destination(&folder, &name, |_| false);
            let saved = match it.how {
                mdm_tools::post::How::File => file(it, &post.page, free, &engine.opts).await,
                mdm_tools::post::How::Video => {
                    let exe = ytdlp.as_deref().ok_or_else(|| {
                        anyhow::anyhow!("DDM can't download videos yet (install-video-helper)")
                    })?;
                    video(
                        exe,
                        it,
                        &format,
                        &folder,
                        &free,
                        ffmpeg.as_deref(),
                        engine.clone(),
                    )
                    .await
                }
            };
            match saved {
                Ok(f) => {
                    if json {
                        emit(json!({ "event": "done", "index": i + 1, "path": f }));
                    } else {
                        println!("[{}/{n}] saved {}", i + 1, f.display());
                    }
                }
                Err(e) => {
                    failed += 1;
                    if json {
                        emit(
                            json!({ "event": "failed", "index": i + 1, "error": format!("{e:#}") }),
                        );
                    } else {
                        println!("[{}/{n}] failed: {name} ({e:#})", i + 1);
                    }
                }
            }
        }
        if failed > 0 {
            anyhow::bail!("{failed} of {n} items failed");
        }
        Ok(())
    }
}

/// A photo (or a video gallery-dl read as a file) downloaded into `dest`, with the headers the
/// site wants for it, the post as the page it comes from.
async fn file(
    it: &mdm_tools::post::Item,
    page: &str,
    dest: PathBuf,
    opts: &Options,
) -> anyhow::Result<PathBuf> {
    let url = url::Url::parse(&it.url)?;
    let mut headers = HeaderMap::new();
    for (k, v) in &it.headers {
        if let (Ok(k), Ok(v)) = (HeaderName::try_from(k.as_str()), HeaderValue::from_str(v)) {
            headers.insert(k, v);
        }
    }
    if !headers.contains_key(reqwest::header::REFERER)
        && let Ok(v) = HeaderValue::from_str(page)
    {
        headers.insert(reqwest::header::REFERER, v);
    }
    let dl = Download::start(
        Request {
            url,
            headers,
            dest: Destination::File(dest),
        },
        opts.clone(),
    );
    let out = dl.wait().await?;
    Ok(out.path)
}

/// A video looked up by yt-dlp from its page (the post's, with its place in it when the post has
/// several), into `dest`'s name in `folder`.
async fn video(
    exe: &std::path::Path,
    it: &mdm_tools::post::Item,
    format: &str,
    folder: &std::path::Path,
    dest: &std::path::Path,
    ffmpeg: Option<&std::path::Path>,
    engine: mdm_tools::streams::Engine,
) -> anyhow::Result<PathBuf> {
    let stem = dest
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "video".into());
    let job = mdm_tools::video::VideoJob::start(
        exe,
        &it.url,
        format,
        folder,
        &stem,
        None,
        ffmpeg,
        None,
        &Default::default(),
        &Default::default(),
        Some(engine),
    )?;
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        match job.progress().state {
            mdm_tools::video::State::Running => {}
            mdm_tools::video::State::Done(f) => return Ok(f),
            mdm_tools::video::State::Failed(e) => anyhow::bail!(e),
            mdm_tools::video::State::Stopped => anyhow::bail!("stopped"),
        }
    }
}
