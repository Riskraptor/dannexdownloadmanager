//! A post looked up beside the window (mdm_tools::post::look): both helpers at once, gallery-dl
//! got first when it is missing (the helpers come with DDM, never asked for: autohelpers.rs), the
//! look-up stopped when no longer wanted (the window closed).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use mdm_tools::post::{Helpers, Post};

/// What a look-up found.
pub struct Looked {
    pub post: Post,
    /// Neither helper is there yet (DDM gets yt-dlp by itself, gallery-dl when a post needs it):
    /// nothing could be looked for.
    pub no_helpers: bool,
}

/// A look-up under way, on a thread of its own; stopped when dropped.
pub struct Looking {
    slot: Arc<Mutex<Option<Looked>>>,
    /// What is sure of the post before the look-up ended (`mdm_tools::post::look_streaming`):
    /// one helper's photos or videos, while the other still looks.
    sure: Arc<Mutex<Vec<Post>>>,
    stop: Arc<AtomicBool>,
    getting_ready: Arc<AtomicBool>,
}

impl Looking {
    /// Look the post at `page` up, with what the browser's request carried (`browser`) and the
    /// videos the page named in its own data (`named`, the post's when no helper finds one); the
    /// window `repaint` is drawn again once it is found.
    pub fn start(
        rt: &tokio::runtime::Handle,
        page: &str,
        browser: mdm_tools::proc::FromBrowser,
        named: Vec<mdm_tools::post::Item>,
        repaint: Option<egui::Context>,
    ) -> Looking {
        let slot = Arc::new(Mutex::new(None));
        let sure = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let getting_ready = Arc::new(AtomicBool::new(false));
        let (out, halt, ready) = (slot.clone(), stop.clone(), getting_ready.clone());
        let early = sure.clone();
        let (rt, page, net) = (rt.clone(), page.to_owned(), crate::settings::own_net());
        let run = move || {
            let dir = mdm_tools::tools_dir();
            let mut helpers = dir.as_deref().map(Helpers::in_dir).unwrap_or_default();
            // gallery-dl reads a post's photos: got now when missing (checked against its
            // signature), as yt-dlp is got for videos.
            if helpers.gallery_dl.is_none()
                && mdm_tools::gallery::asset().is_some()
                && let Some(dir) = &dir
            {
                ready.store(true, Ordering::Relaxed);
                if let Some(c) = &repaint {
                    c.request_repaint();
                }
                match rt.block_on(mdm_tools::gallery::install_latest(dir, &net, None)) {
                    Ok(i) => helpers.gallery_dl = Some(i),
                    Err(e) => tracing::warn!("post: gallery-dl could not be installed: {e}"),
                }
                ready.store(false, Ordering::Relaxed);
            }
            let no_helpers = helpers.ytdlp.is_none() && helpers.gallery_dl.is_none();
            let post = if no_helpers {
                Post {
                    page: page.clone(),
                    // What the page named downloads without a helper.
                    items: named,
                    ..Default::default()
                }
            } else {
                let told = |part: &Post| {
                    tracing::info!(
                        "post {page}: {} items sure before the look-up ended",
                        part.items.len()
                    ); // not translated: a log line
                    early.lock().unwrap().push(part.clone());
                    if let Some(c) = &repaint {
                        c.request_repaint();
                    }
                };
                mdm_tools::post::look_streaming(&helpers, &page, &browser, &halt, named, &told)
            };
            for note in &post.notes {
                tracing::info!("post {page}: {note}"); // not translated: a log line
            }
            *out.lock().unwrap() = Some(Looked { post, no_helpers });
            if let Some(c) = &repaint {
                c.request_repaint();
            }
        };
        if let Err(e) = std::thread::Builder::new()
            .name("ddm-post-look".into())
            .spawn(run)
        {
            tracing::warn!("post: no thread for the look-up: {e}");
        }
        Looking {
            slot,
            sure,
            stop,
            getting_ready,
        }
    }

    /// What became sure of the post since last asked, before its look-up ended.
    pub fn take_sure(&self) -> Vec<Post> {
        std::mem::take(&mut *self.sure.lock().unwrap())
    }

    /// What was found, once (None while looking).
    pub fn take(&self) -> Option<Looked> {
        self.slot.lock().unwrap().take()
    }

    /// gallery-dl is being got before the look-up.
    pub fn getting_ready(&self) -> bool {
        self.getting_ready.load(Ordering::Relaxed)
    }

    /// A look-up already found (`/show post`: the window's screenshots without the network).
    pub fn found(looked: Looked) -> Looking {
        Looking {
            slot: Arc::new(Mutex::new(Some(looked))),
            sure: Arc::default(),
            stop: Arc::new(AtomicBool::new(false)),
            getting_ready: Arc::new(AtomicBool::new(false)),
        }
    }

    /// A look-up that never ends (`/show post:looking`).
    pub fn never() -> Looking {
        Looking {
            slot: Arc::new(Mutex::new(None)),
            sure: Arc::default(),
            stop: Arc::new(AtomicBool::new(false)),
            getting_ready: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Drop for Looking {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
