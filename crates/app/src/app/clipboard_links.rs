//! Tasks → Add batch download from clipboard, and Import → From the clipboard: the links in the
//! text on the clipboard, read off the window's thread (#661), in Link grabber to tick first.

use super::*;

/// What was asked of the clipboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ClipAsk {
    /// Add batch download from clipboard: one address alone goes to Batch download (a pattern
    /// to fill in, as IDM's).
    Batch,
    Import,
}

/// Another program can hold the clipboard shut: the window opens without its text then.
const WAIT: Duration = Duration::from_secs(2);

/// Where the clipboard's text goes.
#[derive(Debug, PartialEq)]
enum Goes {
    /// Batch download, its box as the window itself fills it.
    Pattern,
    Grabber(Vec<crate::transfer::Imported>),
    Nothing,
}

fn goes(ask: ClipAsk, text: &str) -> Goes {
    let found = crate::transfer::import(text);
    match (ask, found.len()) {
        (ClipAsk::Batch, 0 | 1) => Goes::Pattern,
        (ClipAsk::Import, 0) => Goes::Nothing,
        _ => Goes::Grabber(found),
    }
}

impl App {
    pub(super) fn ask_clipboard_links(&mut self, ask: ClipAsk) {
        self.desk.clip = Some((ask, crate::clipboard::Prefill::ask(), Instant::now()));
    }

    /// The clipboard's answer, acted on once it comes.
    pub(super) fn poll_clipboard_links(&mut self) {
        let Some((ask, clip, since)) = &mut self.desk.clip else {
            return;
        };
        let ask = *ask;
        let text = clip.take();
        if text.is_none() && clip.pending() && since.elapsed() < WAIT {
            self.ui_ctx.request_repaint_after(WAIT / 4);
            return;
        }
        self.desk.clip = None;
        match goes(ask, text.as_deref().unwrap_or_default()) {
            Goes::Pattern => {
                if self.batch.is_none() {
                    self.batch = Some(crate::batch::Batch::new(true));
                }
            }
            Goes::Grabber(found) => {
                // i18n: Link grabber: where its links came from: the text on the clipboard
                let source = crate::i18n::t("Clipboard").to_owned();
                self.show_import(found, source, true);
            }
            Goes::Nothing => {
                self.notice = Some((
                    crate::i18n::mark("Import"),
                    // i18n: Tasks → Import → From the clipboard: the text there has no links (or there is no text)
                    crate::i18n::t("There are no links on the clipboard.").to_owned(),
                ));
            }
        }
    }

    /// Tasks → Export → To the clipboard: the addresses of the downloads chosen when there are
    /// several, else the whole list's, one per line.
    pub(super) fn export_to_clipboard(&self, ctx: &egui::Context) {
        let chosen: Vec<u64> = self.selection.ids().iter().copied().collect();
        let only = |i: &&Item| chosen.len() < 2 || chosen.contains(&i.id);
        let text = crate::transfer::export_text(self.items.iter().filter(only));
        crate::copy_text(ctx, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_goes_to_the_window_that_takes_it() {
        let one = "http://example.org/img*.jpg";
        assert_eq!(goes(ClipAsk::Batch, one), Goes::Pattern);
        assert_eq!(goes(ClipAsk::Batch, "nothing here"), Goes::Pattern);
        assert_eq!(goes(ClipAsk::Import, "nothing here"), Goes::Nothing);
        for (ask, text, n) in [
            (ClipAsk::Import, one, 1),
            (
                ClipAsk::Batch,
                "See https://a.org/1.zip and (https://a.org/2.zip), or magnet:?xt=urn:btih:abc",
                3,
            ),
        ] {
            match goes(ask, text) {
                Goes::Grabber(found) => assert_eq!(found.len(), n),
                other => panic!("{other:?}"),
            }
        }
    }
}
