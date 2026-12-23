//! Archives tested when their download completes (Options → Archives), and damaged ZIPs mended:
//! only the damaged files' bytes are downloaded again (`mdm_extract::check` says where they are,
//! `mdm_engine::remote` fetches them). One that can't be mended is said: in the list, in the
//! download's log, and in its Download complete window or a message.

use super::*;
use mdm_engine::limiter::Limiter;
use mdm_engine::remote::RemoteFile;
use mdm_extract::Mended;

/// The most that is tested: a larger archive would keep the disk and a processor busy for
/// minutes (one that is extracted is checked by that).
pub(super) const MOST: u64 = 4 << 30;

/// How a ZIP's server is asked for parts of it: as its download was.
#[derive(Clone)]
pub struct Source {
    pub rt: tokio::runtime::Handle,
    pub url: url::Url,
    pub headers: reqwest::header::HeaderMap,
    pub opts: mdm_engine::Options,
}

/// The damaged parts of a ZIP, and where they are had again; no source: nowhere.
#[derive(Clone)]
pub(super) struct Mend {
    pub source: Option<Source>,
    pub parts: Vec<Part>,
}

/// What the app is told of an archive tested: its download, and what to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Said {
    /// It is damaged, and stays so: said with this text.
    Damaged(u64, String),
    /// Parts of its file were downloaded again: what was known of its contents is old.
    Mended(u64),
}

/// An archive of this name is tested when its download completes: one with checksums of its own.
pub(super) fn tested_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    archive_name(&lower)
        && ![".tar", ".tgz", ".txz", ".gz", ".xz"]
            .iter()
            .any(|e| lower.ends_with(e))
}

impl Mend {
    /// Fetch them into `archive`. False: it is as damaged as before (the log says why).
    pub(super) fn run(
        &self,
        archive: &Path,
        stop: &AtomicBool,
        halted: tokio_util::sync::CancellationToken,
    ) -> bool {
        let Some(s) = self.source.clone() else {
            return false;
        };
        let limiter = Arc::new(Limiter::new(s.opts.speed_limit));
        let mut file = match RemoteFile::open(s.rt, s.url, s.headers, s.opts, limiter, halted) {
            Ok(f) => f,
            Err(e) => {
                tracing::info!("archive: its damaged parts aren't had again: {e}");
                return false;
            }
        };
        let reading = file.reading();
        match mdm_extract::mend(archive, &mut file, &self.parts, Some(stop)) {
            Ok(Mended::Changed) => true,
            Ok(Mended::Same) => {
                tracing::info!("archive: the server's copy has the same damage");
                false
            }
            Ok(Mended::Another) => {
                tracing::info!("archive: its address has another file now");
                false
            }
            Err(e) => {
                let why = reading.take_failure();
                tracing::info!("archive: its damaged parts aren't had again: {e:?} ({why:?})");
                false
            }
        }
    }
}

impl Extracts {
    /// `job`'s archive is damaged in `parts` (none: nobody knows where, or they were had again
    /// already). True: they can be fetched again, and the app is asked how its server is asked.
    pub(super) fn mends(&mut self, job: &Job, parts: Vec<Part>, items: &mut [Item]) -> bool {
        let web = matches!(job.url.scheme(), "http" | "https");
        if parts.is_empty() || job.mend.is_some() || job.files.len() != 1 || !web {
            return false;
        }
        if let Some(i) = items.iter_mut().find(|i| i.id == job.ids[0]) {
            // i18n: in a download's log: the archive downloaded is damaged, and the damaged part of it is downloaded again
            i.note(crate::i18n::t(
                "Part of the archive is damaged: downloading that part again",
            ));
        }
        self.wanting = Some((job.clone(), parts));
        true
    }

    /// The download whose ZIP's damaged parts could be fetched again: answered with
    /// [`Extracts::mend`].
    pub fn wanting(&self) -> Option<u64> {
        self.wanting.as_ref().map(|(job, _)| job.ids[0])
    }

    /// Fetch them from there, into the file where it is now; None: it stays as it is.
    pub fn mend(&mut self, source: Option<(Source, PathBuf)>) {
        let Some((mut job, parts)) = self.wanting.take() else {
            return;
        };
        let source = source.map(|(source, archive)| {
            job.files = vec![archive.clone()];
            job.archive = archive;
            source
        });
        job.mend = Some(Mend { source, parts });
        self.queue.push_front(job);
    }

    /// What became of the archives tested since this was last asked.
    pub fn take_said(&mut self) -> Vec<Said> {
        std::mem::take(&mut self.said)
    }

    /// Download `id`'s archive was read through: whole or damaged, its row says it.
    pub(super) fn judge(&mut self, id: u64, ended: &Ended, mended: bool, items: &mut [Item]) {
        let damaged = match ended {
            Ended::Tested(Ok(Checked::Damaged(_))) | Ended::Extracted(Err(Error::Damaged(_))) => {
                true
            }
            Ended::Tested(Ok(Checked::Whole)) | Ended::Extracted(Ok(_)) => false,
            Ended::Tested(Err(e)) => {
                tracing::info!("archive: not tested: {e:?}");
                return;
            }
            _ => return,
        };
        let Some(item) = items.iter_mut().find(|i| i.id == id) else {
            return;
        };
        item.damaged = damaged;
        if damaged {
            let text = crate::i18n::t(
                // i18n: after an archive's download: a test found damaged files in it; Redownload is a command of the right-click menu
                "The archive is damaged: some of its files can't be opened. Right-click it and choose Redownload to get it again.",
            );
            // One not extracted has its own line there.
            if matches!(ended, Ended::Tested(_)) {
                item.note(text);
            }
            self.said.push(Said::Damaged(id, text.to_owned()));
        } else if mended {
            // i18n: in a download's log: the archive had been damaged; its damaged part was downloaded again and it opens now
            item.note(crate::i18n::t("The archive is whole again"));
            self.said.push(Said::Mended(id));
        } else if matches!(ended, Ended::Tested(_)) {
            // i18n: in a download's log: the archive was read through and nothing in it is damaged
            item.note(crate::i18n::t(
                "The archive was tested: nothing in it is damaged",
            ));
        }
    }
}
