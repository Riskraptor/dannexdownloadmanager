//! Links of all the browser's open tabs in one Link grabber: the extension reads each tab and
//! sends its links as one command (`ipc::TabLinks`), from its own menus or asked from here
//! (`ipc::session::Tabs`); the tabs whose links were taken are closed when the person ticked that.

use std::sync::Arc;

use super::*;
use crate::grabber::{Grabber, Tab};

/// The gatherings whose list was closed: what their browser still sends is left out.
const DONE_KEPT: usize = 16;

/// `tabs` said to the browsers beside the window, in order (each one's line is written to).
fn tell(tabs: ipc::session::Tabs) {
    static TELL: crate::launch::Line = crate::launch::Line::new("browser tabs", 1);
    TELL.add(move || {
        ipc::session::push_tabs(&tabs);
    });
}

impl App {
    /// An open tab's links (`cmd`'s), into the one list; that tab's own page too, when it is a
    /// video's or a file's.
    pub(super) fn links_of_tab(&mut self, read: &ipc::TabLinks, cmd: &ipc::Command) {
        if self.tabs_done.contains(&read.batch) {
            return;
        }
        let page = (cmd.referer.as_deref()).and_then(|p| url::Url::parse(p).ok());
        let site = (page.as_ref().and_then(url::Url::host_str))
            .map(|h| h.strip_prefix("www.").unwrap_or(h).to_owned())
            .unwrap_or_default();
        let title = match read.title.trim() {
            "" => site.clone(),
            t => t.to_owned(),
        };
        let tab = Arc::new(Tab {
            batch: read.batch.clone(),
            id: read.id,
            title,
            site,
            chosen: !self.settings.tab_sites.trim().is_empty(),
        });
        let from_tab = |mut l: crate::transfer::Imported, own: bool| {
            l.tab = Some(tab.clone());
            l.own = own;
            l
        };
        let mut found = Vec::new();
        if let Some(page) = page.filter(|p| self.is_a_download(p)) {
            found.push(from_tab(
                crate::transfer::Imported {
                    url: page.to_string(),
                    referer: cmd.referer.clone(),
                    cookies: cmd.cookies.clone(),
                    user_agent: cmd.user_agent.clone(),
                    private: cmd.private,
                    // Without the site's own words ("… - YouTube").
                    text: after_cmds::shared_title(&read.title, &page)
                        .unwrap_or_else(|| read.title.trim().to_owned()),
                    ..Default::default()
                },
                true,
            ));
        }
        // A file the tab shows (a PDF, a picture) is its only link, at the tab's address.
        found.extend(links_sent(cmd).map(|l| {
            let shown = Some(l.url.as_str()) == cmd.referer.as_deref();
            from_tab(l, shown)
        }));
        // Tabs without a link open no window: they only count, until the last says there is none.
        if !found.is_empty() || (read.done >= read.of && self.grabber.is_none()) {
            self.show_import(found, String::new(), false);
        }
        if let Some(g) = &mut self.grabber {
            g.tab_read(read);
        }
    }

    /// The web page at `url` is itself something DDM downloads: a video's page, a site's page for
    /// one file, a page a debrid account's service takes.
    fn is_a_download(&self, url: &url::Url) -> bool {
        mdm_tools::lists::is_one_video(url)
            || mdm_engine::sites::is_files_page(url)
            || self.debrid_route().service(url).is_some()
    }

    /// What Link grabber's window asked for: the browsers' open tabs, or the window where the
    /// sites whose tabs are read are chosen.
    pub(super) fn grabber_asks(&mut self, ctx: &egui::Context) {
        let Some(g) = &mut self.grabber else { return };
        if std::mem::take(&mut g.ask_tabs) {
            g.tabs_asked();
            tell(ipc::session::Tabs::Gather);
        }
        if std::mem::take(&mut g.ask_sites) {
            self.run(Cmd::Options, None, ctx);
            self.options = self.options.take().map(|o| o.with_window("menu"));
            self.raise_options = true;
        }
    }

    /// Link grabber `g` closes: its tabs are read no further, and those in `close` are closed.
    pub(super) fn tabs_over(&mut self, g: &Grabber, close: Vec<(String, Vec<i64>)>) {
        for batch in g.gatherings() {
            tell(ipc::session::Tabs::Stop {
                batch: batch.to_owned(),
            });
            self.tabs_done.push_back(batch.to_owned());
        }
        while self.tabs_done.len() > DONE_KEPT {
            self.tabs_done.pop_front();
        }
        for (batch, tabs) in close {
            tell(ipc::session::Tabs::Close { batch, tabs });
        }
    }
}

/// The links a command of the browser's brings, each with the text the page shows for it and what
/// the browser sent with the page.
pub(super) fn links_sent(
    cmd: &ipc::Command,
) -> impl Iterator<Item = crate::transfer::Imported> + '_ {
    let texts = (cmd.link_texts.iter())
        .map(String::as_str)
        .chain(std::iter::repeat(""));
    (cmd.links.iter())
        .zip(texts)
        .map(|(url, text)| crate::transfer::Imported {
            url: url.clone(),
            referer: cmd.referer.clone(),
            cookies: page_data_for(url, cmd.referer.as_deref(), cmd.cookies.as_deref()),
            user_agent: cmd.user_agent.clone(),
            private: cmd.private,
            text: text.trim().to_owned(),
            ..Default::default()
        })
}
