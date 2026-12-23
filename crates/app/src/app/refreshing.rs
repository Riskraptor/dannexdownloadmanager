//! Refresh download address in the window (crate::refresh): a download begins waiting (looking
//! on its page first), the new downloads that come meanwhile are looked at before anything else
//! (`refresh_takes`) and either take a waiting download's place or go on as they would have, and
//! the waits run out by themselves. The notice and its windows: refresh_card.rs.

use std::sync::{Arc, Mutex};

use super::*;
use crate::refresh::{self, Known, Phase, Probed, Verdict, Wait};

/// A look's answer, filled on the runtime and taken at a frame.
type Slot<T> = Arc<Mutex<Option<T>>>;

/// What a new download goes on as when it isn't a waiting download's.
pub(super) enum Then {
    /// The browser's, a copied link's, a second launch's: `command_goes_on`.
    Command(Box<ipc::Command>),
    /// Add URL's: its duplicate check, then Download File Info.
    AddUrl(dialogs::NewUrl),
    /// A paired device's, or one handed over to DDM without a window: added as `remote_add`
    /// adds it.
    Remote(Box<ipc::Command>),
    /// Pasted for one download in its notice: it was for that one only.
    Pasted,
}

/// A new download looked at before it goes on (`refresh::probe`).
pub(super) struct Candidate {
    then: Then,
    url: url::Url,
    /// Its own request (the browser's referrer and cookies), when it came with one.
    context: Option<ipc::Command>,
    /// Given for that download only ("Paste a link instead...").
    only: Option<u64>,
    /// Where it came from, for the log.
    from: &'static str,
    look: Slot<Result<Probed, String>>,
}

/// A refresh's own look as it begins: its resume state's version and size (read beside the
/// window), and a new link found on its page, or its own again with the browser's cookies for
/// it now (`cookies`, which it takes then).
struct Looked {
    validators: Option<mdm_engine::state::Validators>,
    size: Option<u64>,
    link: Option<(url::Url, Probed)>,
    cookies: Option<ipc::session::BrowserCookies>,
}

/// How long a refresh waits for a browser's cookies for its address (asked on the browser's open
/// line, mdm_ipc::session) before it looks without them.
const BROWSER_COOKIES_WAIT: Duration = Duration::from_secs(3);

/// A new link of another size, asked about (`refresh::SizeQuestion`).
pub(super) struct SizeAsk {
    id: u64,
    cand: Candidate,
    dialog: refresh::SizeQuestion,
}

/// Everything Refresh download address has under way.
#[derive(Default)]
pub(super) struct Refreshing {
    pub(super) waits: refresh::Waits,
    looks: Vec<(u64, Slot<Looked>)>,
    candidates: Vec<Candidate>,
    asks: std::collections::VecDeque<SizeAsk>,
    pub(super) paste: Option<refresh::PasteLink>,
    /// A new download going on its way after its look: not looked at again.
    replaying: bool,
    /// The downloads DDM looked for a new address for by itself, and the bytes each had then: not
    /// again before the address found brought more.
    by_itself: HashMap<u64, u64>,
}

impl Refreshing {
    fn busy(&self) -> bool {
        !self.waits.all().is_empty()
            || !self.looks.is_empty()
            || !self.candidates.is_empty()
            || !self.asks.is_empty()
            || self.paste.is_some()
    }

    /// The person starts download `id`: should its link have run out, DDM may look by itself
    /// again.
    pub(super) fn by_hand(&mut self, id: u64) {
        self.by_itself.remove(&id);
    }
}

/// The page a download came from, for its refresh: its own page, else its referrer.
fn page_of(item: &Item) -> Option<String> {
    item.page
        .clone()
        .or_else(|| item.context.referer.clone())
        .filter(|p| crate::model::web_address(p))
}

impl App {
    /// Refresh download address for download `id` (the right-click menu, its progress window,
    /// the automation API): DDM looks on the page it came from by itself; when nothing is found
    /// there, the page opens in its browser and the download waits for a new address. A video's
    /// or a gallery's address is its page: it starts again, which looks the page up again.
    pub(super) fn refresh_address(&mut self, id: u64) {
        self.refresh_begins(id, false);
    }

    /// Download `id` just failed: when its link ran out, DDM looks for a new one by itself, as
    /// Refresh download address does first, but opens no page and asks for nothing. With none
    /// found the failure stands, Refresh download address offered on it.
    pub(super) fn refresh_by_itself(&mut self, id: u64) {
        let again = self.settings.retry_failed != Some(0) && !self.stopped_by_hand.contains(&id);
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        let somewhere = page_of(item).is_some() || item.context.from_browser.is_some();
        let before = self.refreshing.by_itself.get(&id);
        if again
            && somewhere
            && refresh::offered(item)
            && before.is_none_or(|had| item.downloaded > *had)
        {
            let had = item.downloaded;
            self.refreshing.by_itself.insert(id, had);
            self.refresh_begins(id, true);
        }
    }

    /// [`Self::refresh_address`], or the look DDM takes `by_itself`.
    fn refresh_begins(&mut self, id: u64, by_itself: bool) {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        if item.live.is_some() || item.status == Status::Complete || !item.listed() {
            return;
        }
        if item.video.is_some() || item.gallery.is_some() {
            if let Some(item) = self.item(id) {
                // i18n: event log entry: Refresh download address on a video or gallery: its page is looked up again by DDM's helpers for today's addresses as it starts
                item.note(crate::i18n::t(
                    "Looking the page up again for a new address",
                ));
            }
            self.start(id, true);
            return;
        }
        if item.torrent.is_some() || item.remote.is_some() {
            return;
        }
        let page = page_of(item);
        let browser = item
            .bot_check
            .as_ref()
            .and_then(|b| b.browser.clone())
            .or_else(|| item.context.from_browser.clone())
            .filter(|b| !b.trim().is_empty());
        let (name, size) = item.on_server();
        let wait = Wait {
            id,
            file: name,
            size,
            validators: None,
            page: page.clone(),
            browser,
            by_itself,
            phase: Phase::Looking,
            since: Instant::now(),
        };
        let dest = item.dest.clone();
        let download = item.url.clone();
        let parts = self.request_parts(&item.url, item.login.as_ref(), &item.context, true);
        // A browser's download: that browser is asked for its cookies for it now (a session
        // that ran out mid-download is the browser's again), on its open line.
        let from_browser = (item.context.cookies.is_some() || item.context.from_browser.is_some())
            .then(|| (item.context.private, wait.browser.clone()));
        let known = wait.known();
        tracing::info!(
            "refresh: {:?}: looking for a new address ({})",
            wait.file,
            page.as_deref()
                .and_then(|p| url::Url::parse(p).ok())
                .and_then(|u| u.host_str().map(str::to_owned))
                .map_or("no page to look on".to_owned(), |h| format!(
                    "its page on {h}"
                ))
        );
        // Held as one stopped by hand while it waits: a queue's retries leave it (a look by itself
        // is over soon, and leaves them as they are).
        if !by_itself {
            self.stopped_by_hand.insert(id);
            self.auto_resume.forget(id);
        }
        if let Some(item) = self.item(id) {
            if !by_itself {
                item.retry = None;
            }
            item.note(if by_itself {
                // i18n: event log entry: the download's link ran out; DDM looks by itself for a new link to the file on the web page it came from
                crate::i18n::t("The link ran out: looking for a new one by itself")
            } else {
                // i18n: event log entry: Refresh download address began: DDM looks for a new link to the file (on the page it came from first)
                crate::i18n::t("Refresh download address: looking for a new address")
            });
        }
        self.refreshing.waits.begin(wait, Instant::now());
        // Begun again: an earlier look's answer is no longer this one's.
        self.refreshing.looks.retain(|(l, _)| *l != id);
        self.dirty = true;
        let slot: Slot<Looked> = Default::default();
        let out = slot.clone();
        let page = page.and_then(|p| url::Url::parse(&p).ok());
        self.rt.spawn(async move {
            // Its resume state says which version of the file it has, and its size.
            let state = crate::launch::blocking_here(move || {
                let at = mdm_engine::state::state_path(&dest);
                mdm_engine::state::ResumeState::load(&at).ok()
            })
            .await
            .ok()
            .flatten();
            let mut known = known;
            if let Some(s) = &state {
                known.validators = s.validators.clone();
                known.size = known.size.or(Some(s.size).filter(|n| *n > 0));
            }
            let mut headers = parts.headers;
            let cookies = match from_browser {
                Some((private, browser)) if ipc::session::Hub::global().lines() > 0 => {
                    let url = download.to_string();
                    crate::launch::blocking_here(move || {
                        let b = browser.as_deref();
                        ipc::session::browser_cookies(&url, private, b, BROWSER_COOKIES_WAIT)
                    })
                    .await
                    .ok()
                    .flatten()
                    .filter(|c| !c.header.is_empty())
                }
                _ => None,
            };
            let fresh = cookies
                .as_ref()
                .and_then(|c| reqwest::header::HeaderValue::from_str(&c.header).ok());
            // Its own address first, with them: only its session may have run out.
            let mut link = None;
            if let Some(v) = fresh {
                headers.insert(reqwest::header::COOKIE, v);
                let (again, h) = (download.clone(), headers.clone());
                link = refresh::same_link(again.clone(), known.clone(), h, parts.opts.clone())
                    .await
                    .map(|found| (again, found));
            }
            if link.is_none()
                && let Some(page) = page
            {
                link =
                    refresh::look_on_page(page, download, known.clone(), headers, parts.opts).await;
            }
            *out.lock().unwrap() = Some(Looked {
                validators: Some(known.validators),
                size: known.size,
                link,
                cookies,
            });
        });
        self.refreshing.looks.push((id, slot));
    }

    /// Whether a new download (of `url`, with its own request `context` when it came with one)
    /// is looked at first because downloads wait for a new address: it is then taken by one of
    /// them, or goes on as `then` says once looked at. From `from` (the log's words).
    pub(super) fn refresh_takes(
        &mut self,
        url: &url::Url,
        context: Option<&ipc::Command>,
        then: impl FnOnce() -> Then,
        from: &'static str,
    ) -> bool {
        if self.refreshing.replaying
            || !self.refreshing.waits.any_open()
            || !matches!(url.scheme(), "http" | "https")
        {
            return false;
        }
        self.refresh_look_at(url.clone(), context.cloned(), then(), None, from);
        true
    }

    /// Look at `url` (`refresh::probe`) with its own request, else with the request of the
    /// waiting download it may be for (`only`, else the one on its site): a link copied or typed
    /// has no cookies of its own.
    fn refresh_look_at(
        &mut self,
        url: url::Url,
        context: Option<ipc::Command>,
        then: Then,
        only: Option<u64>,
        from: &'static str,
    ) {
        let own = context.filter(|c| c.referer.is_some() || c.cookies.is_some());
        let host = url.host_str().map(str::to_ascii_lowercase);
        let borrowed = only
            .or_else(|| {
                self.refreshing.waits.open().map(|w| w.id).find(|id| {
                    self.items.iter().any(|i| {
                        i.id == *id && i.url.host_str().map(str::to_ascii_lowercase) == host
                    })
                })
            })
            .and_then(|id| self.items.iter().find(|i| i.id == id))
            .map(|i| {
                // Its referrer and User-Agent; its cookies and login only on its own site.
                let mut c = i.context.clone();
                let own_site = refresh::same_site(&url, &i.url);
                if !own_site {
                    c.cookies = None;
                }
                (c, i.login.clone().filter(|_| own_site))
            });
        let (asked, login) = match (&own, borrowed) {
            (Some(c), _) => (c.clone(), None),
            (None, Some((c, login))) => (c, login),
            (None, None) => (ipc::Command::default(), None),
        };
        let parts = self.request_parts(&url, login.as_ref(), &asked, true);
        tracing::info!(
            "refresh: a new download from {from} is looked at first ({})",
            host.as_deref().unwrap_or("?")
        );
        let look: Slot<Result<Probed, String>> = Default::default();
        let out = look.clone();
        let target = url.clone();
        self.rt.spawn(async move {
            let got = refresh::probe(target, parts.headers, parts.opts).await;
            *out.lock().unwrap() = Some(got);
        });
        self.refreshing.candidates.push(Candidate {
            then,
            url,
            context: own,
            only,
            from,
            look,
        });
    }

    /// At every frame, window or not: the looks answered, the waits that ran out, and the waits
    /// whose download left the list, started again by hand or finished.
    pub(super) fn refresh_tick(&mut self, ctx: &egui::Context) {
        if !self.refreshing.busy() {
            return;
        }
        let now = Instant::now();
        // A download that runs (started again by hand), finished or left the list waits no
        // more, and a notice that it gave up goes with it; one just taken stays said.
        let gone: Vec<(u64, bool)> = self
            .refreshing
            .waits
            .all()
            .iter()
            .filter(|w| !matches!(w.phase, Phase::Taken { .. }))
            .map(|w| (w.id, w.open()))
            .filter(|(id, _)| {
                !self.items.iter().any(|i| {
                    i.id == *id && i.live.is_none() && i.status != Status::Complete && i.listed()
                })
            })
            .collect();
        for (id, open) in gone {
            if open {
                tracing::info!(
                    "refresh: download {id} runs, finished or left the list: no longer waiting"
                );
            }
            self.refreshing.waits.end(id);
        }
        // Each refresh's own look, answered.
        let mut looked = Vec::new();
        self.refreshing
            .looks
            .retain(|(id, slot)| match slot.lock().unwrap().take() {
                Some(l) => {
                    looked.push((*id, l));
                    false
                }
                None => true,
            });
        for (id, l) in looked {
            self.refresh_looked(id, l);
        }
        // The new downloads looked at.
        let mut ready = Vec::new();
        let mut waiting = Vec::new();
        for c in self.refreshing.candidates.drain(..) {
            let got = c.look.lock().unwrap().take();
            match got {
                Some(got) => ready.push((c, got)),
                None => waiting.push(c),
            }
        }
        self.refreshing.candidates = waiting;
        for (c, got) in ready {
            self.refresh_judge(c, got, ctx);
        }
        let limit = refresh::wait_limit();
        for id in self.refreshing.waits.due(now, limit) {
            let minutes = limit.as_secs().div_ceil(60).max(1);
            tracing::info!("refresh: download {id}: no new address came: no longer waiting");
            if let Some(item) = self.item(id) {
                item.note(crate::i18n::fmt(
                    // i18n: event log entry: Refresh download address waited {minutes} minutes for a new link and stopped waiting
                    &crate::i18n::tn(
                        minutes,
                        "No new address came within {minutes} minute: no longer waiting",
                        "No new address came within {minutes} minutes: no longer waiting",
                    ),
                    &[("minutes", &crate::i18n::integer(minutes))],
                ));
                self.dirty = true;
            }
            // In a window the notice says so until closed; without one there is none.
            if self.headless {
                self.refreshing.waits.end(id);
            }
        }
        if !self.refreshing.looks.is_empty() || !self.refreshing.candidates.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if let Some(due) = self.refreshing.waits.next_due(now, limit) {
            ctx.request_repaint_after(due + Duration::from_millis(20));
        }
    }

    /// A refresh's own look answered: a new link found on its page is taken; else its page
    /// opens in its browser and it waits.
    fn refresh_looked(&mut self, id: u64, looked: Looked) {
        let Some(wait) = self.refreshing.waits.get_mut(id) else {
            return;
        };
        wait.validators = looked.validators;
        wait.size = wait.size.or(looked.size);
        if !matches!(wait.phase, Phase::Looking) {
            return;
        }
        if let Some((url, found)) = looked.link {
            let item = self.items.iter().find(|i| i.id == id);
            let again = item.is_some_and(|i| i.url == url);
            tracing::info!(
                "refresh: {:?}: {} ({} bytes)",
                wait.file,
                if again {
                    "its own link again, with the browser's cookies for it now"
                } else {
                    "a new link on its page"
                },
                found.size.map_or("?".into(), |s| s.to_string())
            );
            // The browser's cookies for its site now go with it (never to another site).
            let context = looked
                .cookies
                .filter(|_| item.is_some_and(|i| refresh::same_site(&url, &i.url)))
                .and_then(|c| {
                    let mut context = item?.context.clone();
                    context.cookies = Some(c.header);
                    context.cookie_jar = c.jar;
                    context.final_url = None;
                    Some(context)
                });
            let from = if again {
                "the browser's cookies"
            } else {
                "its page"
            };
            self.take_address(id, url, context, false, from);
            return;
        }
        if wait.by_itself {
            tracing::info!("refresh: {:?}: no new link found by itself", wait.file);
            self.refreshing.waits.end(id);
            if let Some(item) = self.item(id) {
                // i18n: event log entry: the download's link ran out and DDM found no new one by itself; Refresh download address (the right-click menu's item, same words) opens the download's page
                item.note(crate::i18n::t(
                    "No new link found by itself; Refresh download address opens its page",
                ));
            }
            self.dirty = true;
            return;
        }
        let (page, browser) = (wait.page.clone(), wait.browser.clone());
        let opened = page.is_some() && !self.headless;
        if let Some(page) = page.filter(|_| opened) {
            crate::handback::open_page(page, browser, "Refresh download address");
        }
        let now = Instant::now();
        self.refreshing
            .waits
            .set(id, Phase::Waiting { opened }, now);
        if let Some(item) = self.item(id) {
            item.note(if opened {
                // i18n: event log entry: Refresh download address found no new link by itself, opened the page the download came from in the browser, and waits for the person to click the download link there
                crate::i18n::t("Waiting for a new address: its page opened in the browser")
            } else {
                // i18n: event log entry: Refresh download address waits for a new link to the file (clicked in the browser, copied, or pasted)
                crate::i18n::t("Waiting for a new address")
            });
            let file = item.file_name.clone();
            tracing::info!(
                "refresh: {file:?}: nothing found by itself; waiting for a new address{}",
                if opened { " (its page opened)" } else { "" }
            );
        }
        self.dirty = true;
    }

    /// A new download looked at: a waiting download's (taken), the same name of another size
    /// (asked about), or none of theirs (it goes on).
    fn refresh_judge(&mut self, cand: Candidate, got: Result<Probed, String>, ctx: &egui::Context) {
        let waiting: Vec<Known> = self.refreshing.waits.open().map(Wait::known).collect();
        let browser_name = cand.context.as_ref().and_then(|c| c.name.clone());
        let seen = match &got {
            Ok(found) => found.seen(browser_name.as_deref()),
            // Not looked at: what the browser said of it, if anything.
            Err(e) => {
                tracing::info!("refresh: the new download's look: {e}");
                refresh::Seen {
                    name: browser_name
                        .or_else(|| Some(mdm_engine::naming::file_name(None, &cand.url))),
                    size: cand.context.as_ref().and_then(|c| c.size),
                    ..Default::default()
                }
            }
        };
        let verdict = if got.is_err() && cand.only.is_some() {
            Verdict::No
        } else {
            refresh::verdict(&waiting, &seen, cand.only)
        };
        tracing::info!(
            "refresh: the new download from {} ({:?}, {:?} bytes): {verdict:?}",
            cand.from,
            seen.name,
            seen.size
        );
        match verdict {
            Verdict::Take(id) => {
                let (url, context, from) = (cand.url, cand.context, cand.from);
                self.take_address(id, url, context, false, from);
            }
            Verdict::Differs { id, theirs, ours } if !self.headless => {
                let file = self
                    .items
                    .iter()
                    .find(|i| i.id == id)
                    .map(|i| i.file_name.clone())
                    .unwrap_or_default();
                self.refreshing.asks.push_back(SizeAsk {
                    id,
                    cand,
                    dialog: refresh::SizeQuestion { file, theirs, ours },
                });
            }
            _ => {
                if let (Some(id), Err(e)) = (cand.only, &got) {
                    let file = self
                        .items
                        .iter()
                        .find(|i| i.id == id)
                        .map(|i| i.file_name.clone());
                    self.notice = Some((
                        crate::i18n::mark("Refresh download address"),
                        crate::i18n::fmt(
                            // i18n: Refresh download address: the link pasted for {file} doesn't work ({error} says why, in English from the server)
                            crate::i18n::t("This link can't be used for {file}: {error}"),
                            &[
                                ("file", &crate::i18n::isolate(&file.unwrap_or_default())),
                                ("error", e),
                            ],
                        ),
                    ));
                }
                self.refresh_goes_on(cand.then, ctx);
            }
        }
    }

    /// A new download that is none of the waiting downloads', on its way as it would have gone.
    fn refresh_goes_on(&mut self, then: Then, ctx: &egui::Context) {
        self.refreshing.replaying = true;
        match then {
            Then::Command(cmd) => self.command_goes_on(*cmd, None, ctx),
            Then::AddUrl(new) => self.add_url_goes_on(new, ctx),
            Then::Remote(cmd) => {
                let answer = self.remote_add(*cmd);
                tracing::info!("refresh: not a waiting download's: added: {answer}");
            }
            Then::Pasted => {}
        }
        self.refreshing.replaying = false;
    }

    /// Download `id` takes the new address `url` (with its own request `context` when it came
    /// with one: the browser's referrer and cookies; else its own stay): its resume state follows
    /// (rewritten beside the window, its start waiting for it), or goes (`again`: another size,
    /// downloaded from its start); it goes on, said once.
    fn take_address(
        &mut self,
        id: u64,
        url: url::Url,
        context: Option<ipc::Command>,
        again: bool,
        from: &'static str,
    ) {
        let Some(item) = self.items.iter().find(|i| i.id == id) else {
            return;
        };
        if item.live.is_some() {
            return;
        }
        let dest = item.dest.clone();
        let number_at_start = item.number_at_start;
        let before = self.clearing.remove(&id);
        let (done, clearing) = std::sync::mpsc::channel();
        let address = url.clone();
        crate::launch::blocking(&self.rt, move || {
            if let Some(before) = before {
                let _ = before.recv();
            }
            if again {
                if !number_at_start {
                    let mut files = vec![
                        mdm_engine::state::state_path(&dest),
                        mdm_engine::naming::part_path(&dest),
                    ];
                    files.extend(mdm_engine::state::legacy_files(&dest));
                    for f in files {
                        let _ = std::fs::remove_file(f);
                    }
                }
            } else {
                let state = mdm_engine::state::state_path(&dest);
                super::windows::follow_state(&state, false, Some(&address));
            }
            let _ = done.send(());
        });
        self.clearing.insert(id, clearing);
        let Some(item) = self.item(id) else { return };
        match context {
            // The browser's request for the new link: its referrer, cookies and User-Agent.
            Some(mut c) => {
                c.url = Some(url.to_string());
                item.context = c;
            }
            // Its own request stays; where the browser's download of the old link ended isn't
            // the new one's (#630). On another site its cookies and login stay behind (that
            // site's own come from Options → Sites Logins).
            None => {
                if !refresh::same_site(&url, &item.url) {
                    item.context.cookies = None;
                    item.login = None;
                }
                item.context.url = Some(url.to_string());
                item.context.final_url = None;
            }
        }
        let host = url.host_str().unwrap_or("?").to_owned();
        item.url = url;
        item.error = None;
        item.link_expired = false;
        item.bot_check = None;
        if item.status == Status::Error {
            item.status = Status::Stopped;
        }
        if again {
            item.downloaded = 0;
        }
        let file = crate::i18n::isolate(&item.file_name);
        item.note(if again {
            crate::i18n::fmt(
                // i18n: event log entry and notice: Refresh download address took a new link whose file has another size, and the download starts again from the beginning ({file}: its name)
                crate::i18n::t("New address taken: downloading {file} again from the start"),
                &[("file", &file)],
            )
        } else {
            crate::i18n::fmt(
                // i18n: event log entry and notice: Refresh download address took a new link for the download, which goes on from where it was ({file}: its name)
                crate::i18n::t("New address taken: resuming {file}"),
                &[("file", &file)],
            )
        });
        tracing::info!(
            "refresh: {:?}: new address taken from {from} ({host}){}",
            item.file_name,
            if again { ", from the start" } else { "" }
        );
        let now = Instant::now();
        let by_itself = self.refreshing.waits.get(id).is_some_and(|w| w.by_itself);
        self.refreshing
            .waits
            .set(id, Phase::Taken { at: now, again }, now);
        if self.headless {
            self.refreshing.waits.end(id);
        }
        self.dirty = true;
        let queued = self
            .queues
            .iter()
            .any(|q| q.running && q.items.contains(&id));
        if by_itself && queued {
            // Its queue starts it in its turn.
            if let Some(item) = self.item(id) {
                item.status = Status::Queued;
            }
        } else {
            self.start(id, !by_itself);
        }
    }

    /// Download `id` waits no more, as its notice's Cancel says.
    pub(super) fn refresh_cancel(&mut self, id: u64) {
        let Some(w) = self.refreshing.waits.end(id) else {
            return;
        };
        if w.open() {
            tracing::info!("refresh: {:?}: no longer waiting (cancelled)", w.file);
            if let Some(item) = self.item(id) {
                // i18n: event log entry: the person cancelled Refresh download address's wait for a new link
                item.note(crate::i18n::t("No longer waiting for a new address"));
                self.dirty = true;
            }
        }
        self.refreshing.looks.retain(|(l, _)| *l != id);
        if self.refreshing.paste.as_ref().is_some_and(|p| p.id == id) {
            self.refreshing.paste = None;
        }
    }

    /// "Paste a link instead..." for download `id`.
    pub(super) fn refresh_paste(&mut self, id: u64) {
        if let Some(w) = self.refreshing.waits.get(id) {
            self.refreshing.paste = Some(refresh::PasteLink::new(id, w.file.clone()));
        }
    }

    /// Refresh download address's windows: the size question, one at a time, and "Paste a link
    /// instead...".
    pub(super) fn refresh_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(ask) = self.refreshing.asks.front_mut() {
            match ask.dialog.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => {
                    if let Some(ask) = self.refreshing.asks.pop_front() {
                        self.refresh_goes_on(ask.cand.then, ctx);
                    }
                }
                Outcome::Done(answer) => {
                    if let Some(ask) = self.refreshing.asks.pop_front() {
                        let open = self.refreshing.waits.get(ask.id).is_some_and(Wait::open);
                        tracing::info!("refresh: another size: {answer:?}");
                        if answer == refresh::SizeAnswer::UseIt && open {
                            if let Some(item) = self.item(ask.id).filter(|i| !i.fills_folder()) {
                                item.size = Some(ask.dialog.theirs);
                            }
                            let (url, context, from) =
                                (ask.cand.url, ask.cand.context, ask.cand.from);
                            self.take_address(ask.id, url, context, true, from);
                        } else {
                            self.refresh_goes_on(ask.cand.then, ctx);
                        }
                    }
                }
            }
        }
        if let Some(p) = &mut self.refreshing.paste {
            match p.show(ctx) {
                Outcome::Open => {}
                Outcome::Closed => self.refreshing.paste = None,
                Outcome::Done(url) => {
                    let id = p.id;
                    self.refreshing.paste = None;
                    if self.refreshing.waits.get(id).is_some_and(Wait::open) {
                        self.refresh_look_at(url, None, Then::Pasted, Some(id), "a pasted link");
                    }
                }
            }
        }
    }
}
