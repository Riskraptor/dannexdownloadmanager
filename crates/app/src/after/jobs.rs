//! The work after downloads, in the background: one conversion and one copy at a time, each on
//! a thread of its own, in the order asked; a download's conversion first, then its sending
//! (of the converted file). What the list shows of each ("Converting 45%", "Waiting to send",
//! "Conversion failed") and what each finished one changes ([`Event`], acted on by the app).
//!
//! A conversion waits while ffmpeg isn't there yet and DDM is getting it ("Getting ready...",
//! `autohelpers`); where DDM has no ffmpeg of its own to get (Linux, macOS), it says to install
//! the system's.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

use mdm_tools::convert::{ConvertError, Target};

use super::cloud::{self, Service};
use super::copy::{CopyError, put};
use super::rules::Dest;

/// One download's work.
#[derive(Clone, Debug)]
pub struct Work {
    pub id: u64,
    /// Its file now.
    pub file: PathBuf,
    pub convert: Option<Target>,
    pub send: Option<Dest>,
    /// After a conversion: the original kept (else to the Recycle Bin).
    pub keep_original: bool,
    /// To a cloud folder: moved (else copied).
    pub cloud_move: bool,
    /// The graphics card's encoder when one works.
    pub hardware: bool,
}

/// What a finished step changes, for the app to act on.
#[derive(Debug, PartialEq)]
pub enum Event {
    Converted {
        id: u64,
        from: PathBuf,
        to: PathBuf,
        target: Target,
        /// The original went to the Recycle Bin.
        trashed: bool,
        /// The new file's size.
        size: Option<u64>,
    },
    /// Put into a folder (`moved`: the file itself).
    Sent {
        id: u64,
        from: PathBuf,
        to: PathBuf,
        moved: bool,
    },
    /// To the paired devices: the app offers `file` through the remote control.
    Offer { id: u64, file: PathBuf },
    Failed {
        id: u64,
        converting: bool,
        why: String,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lane {
    Convert,
    Send,
}

struct Running {
    work: Work,
    /// 0.0 to 1.0, as f32 bits; above 1.0: not known.
    progress: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    done: Receiver<Result<Made, String>>,
}

/// What a finished step made, looked at on its own thread (the window's never asks the disk).
struct Made {
    file: PathBuf,
    /// A conversion's: the original is gone to the Recycle Bin, and the new file's size.
    trashed: bool,
    size: Option<u64>,
}

#[derive(Default)]
pub struct Jobs {
    converts: VecDeque<Work>,
    sends: VecDeque<Work>,
    converting: Option<Running>,
    sending: Option<Running>,
    /// A conversion waits for ffmpeg (DDM is getting it).
    getting_ready: bool,
    /// The last failure of each download's work this session (its status in the list).
    failed: HashMap<u64, bool>,
    events: Vec<Event>,
}

/// ffmpeg's arguments, by its tools folder: DDM's own, the person's or the system's.
fn ffmpeg() -> Option<PathBuf> {
    let dir = mdm_tools::tools_dir()?;
    mdm_tools::ffmpeg::installed(&dir).map(|i| i.exe)
}

impl Jobs {
    /// Add `work` after the work already asked for.
    pub fn add(&mut self, work: Work) {
        self.failed.remove(&work.id);
        self.forget_waiting(work.id);
        if work.convert.is_some() {
            self.converts.push_back(work);
        } else {
            self.queue_send(work);
        }
    }

    /// `work`'s sending (its conversion done or none): the phone at once, a folder in turn.
    fn queue_send(&mut self, work: Work) {
        match &work.send {
            None => {}
            Some(Dest::Phone) => self.events.push(Event::Offer {
                id: work.id,
                file: work.file.clone(),
            }),
            Some(_) => self.sends.push_back(work),
        }
    }

    fn forget_waiting(&mut self, id: u64) {
        self.converts.retain(|w| w.id != id);
        self.sends.retain(|w| w.id != id);
    }

    /// Is anything waiting or running (the window looks again soon)?
    pub fn busy(&self) -> bool {
        self.converting.is_some()
            || self.sending.is_some()
            || !self.converts.is_empty()
            || !self.sends.is_empty()
            || !self.events.is_empty()
    }

    /// Is download `id` being converted or sent, or waiting to be?
    pub fn has(&self, id: u64) -> bool {
        [&self.converting, &self.sending]
            .into_iter()
            .flatten()
            .any(|r| r.work.id == id)
            || self.converts.iter().chain(&self.sends).any(|w| w.id == id)
    }

    /// The downloads with work running, waiting or failed.
    pub fn ids(&self) -> Vec<u64> {
        let mut ids: Vec<u64> = [&self.converting, &self.sending]
            .into_iter()
            .flatten()
            .map(|r| r.work.id)
            .chain(self.converts.iter().chain(&self.sends).map(|w| w.id))
            .chain(self.failed.keys().copied())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// Stop download `id`'s work (what runs ends, what waits is dropped).
    pub fn stop(&mut self, id: u64) {
        self.forget_waiting(id);
        for r in [&self.converting, &self.sending].into_iter().flatten() {
            if r.work.id == id {
                r.stop.store(true, Ordering::Relaxed);
            }
        }
    }

    /// Download `id` left the list.
    pub fn forget(&mut self, id: u64) {
        self.stop(id);
        self.failed.remove(&id);
    }

    /// Stop everything (the app quits): what runs ends and removes its temporary file.
    pub fn stop_all(&mut self) {
        self.converts.clear();
        self.sends.clear();
        for r in [&self.converting, &self.sending].into_iter().flatten() {
            r.stop.store(true, Ordering::Relaxed);
        }
    }

    /// What the list's Status column shows for download `id`, while there is something to say.
    pub fn status(&self, id: u64) -> Option<String> {
        let pct = |r: &Running| {
            let f = f32::from_bits(r.progress.load(Ordering::Relaxed));
            (f <= 1.0).then(|| format!("{:.0}", f * 100.0))
        };
        if let Some(r) = self.converting.as_ref().filter(|r| r.work.id == id) {
            return Some(match pct(r) {
                Some(p) => crate::i18n::fmt(
                    // i18n: a download's status in the list: its file is being converted (to MP3, an MP4 for phones…); {percent} how far, a number
                    crate::i18n::t("Converting {percent}%"),
                    &[("percent", &p)],
                ),
                // i18n: a download's status in the list: its file is being converted, how far not known yet
                None => crate::i18n::t("Converting...").to_owned(),
            });
        }
        if let Some(r) = self.sending.as_ref().filter(|r| r.work.id == id) {
            return Some(crate::i18n::fmt(
                // i18n: a download's status in the list: its file is being copied into a cloud service's folder (OneDrive…) or another folder; {percent} how far, a number
                crate::i18n::t("Sending {percent}%"),
                &[("percent", &pct(r).unwrap_or_else(|| "0".into()))],
            ));
        }
        if self.converts.iter().any(|w| w.id == id) {
            if self.getting_ready && self.converts.front().is_some_and(|w| w.id == id) {
                return Some(crate::i18n::t("Getting ready...").to_owned());
            }
            // i18n: a download's status in the list: its conversion waits for the one before it
            return Some(crate::i18n::t("Waiting to convert").to_owned());
        }
        if self.sends.iter().any(|w| w.id == id) {
            // i18n: a download's status in the list: its sending to a folder waits for the one before it
            return Some(crate::i18n::t("Waiting to send").to_owned());
        }
        self.failed.get(&id).map(|converting| {
            if *converting {
                // i18n: a download's status in the list: its conversion failed (its log, in the tooltip, says why)
                crate::i18n::t("Conversion failed").to_owned()
            } else {
                // i18n: a download's status in the list: sending its file failed (its log says why)
                crate::i18n::t("Sending failed").to_owned()
            }
        })
    }

    /// Start what can start, take what ended: the events for the app.
    pub fn poll(&mut self) -> Vec<Event> {
        self.take_finished(Lane::Convert);
        self.take_finished(Lane::Send);
        if self.converting.is_none() {
            self.start_convert();
        }
        if self.sending.is_none()
            && let Some(work) = self.sends.pop_front()
        {
            self.sending = Some(start_send(work));
        }
        std::mem::take(&mut self.events)
    }

    fn take_finished(&mut self, lane: Lane) {
        let slot = match lane {
            Lane::Convert => &mut self.converting,
            Lane::Send => &mut self.sending,
        };
        let Some(r) = slot else { return };
        let result = match r.done.try_recv() {
            Ok(res) => res,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("stopped without an answer".into()),
        };
        let Some(r) = slot.take() else { return };
        let mut work = r.work;
        match (lane, result) {
            (Lane::Convert, Ok(made)) => {
                self.events.push(Event::Converted {
                    id: work.id,
                    from: work.file.clone(),
                    to: made.file.clone(),
                    target: work.convert.unwrap_or(Target::Phone),
                    trashed: made.trashed,
                    size: made.size,
                });
                work.file = made.file;
                work.convert = None;
                self.queue_send(work);
            }
            (Lane::Send, Ok(made)) => {
                let moved = matches!(work.send, Some(Dest::Cloud { .. })) && work.cloud_move;
                self.events.push(Event::Sent {
                    id: work.id,
                    from: work.file.clone(),
                    to: made.file,
                    moved,
                });
            }
            (lane, Err(why)) => {
                self.failed.insert(work.id, lane == Lane::Convert);
                self.events.push(Event::Failed {
                    id: work.id,
                    converting: lane == Lane::Convert,
                    why,
                });
            }
        }
    }

    fn start_convert(&mut self) {
        if self.converts.is_empty() {
            self.getting_ready = false;
            return;
        }
        let Some(exe) = ffmpeg() else {
            if mdm_tools::needed::installs_ffmpeg() {
                // DDM gets it in the background (autohelpers): this one waits for it.
                if !self.getting_ready {
                    crate::autohelpers::nudge();
                }
                self.getting_ready = true;
            } else {
                let work = self.converts.pop_front().expect("there");
                self.failed.insert(work.id, true);
                self.events.push(Event::Failed {
                    id: work.id,
                    converting: true,
                    // i18n: a conversion can't run on Linux and macOS without the system's converting package (keep its name as written)
                    why: crate::i18n::t(
                        "Converting needs ffmpeg: install it with your system's package manager",
                    )
                    .to_owned(),
                });
            }
            return;
        };
        self.getting_ready = false;
        let work = self.converts.pop_front().expect("there");
        let (tx, rx) = std::sync::mpsc::channel();
        let progress = Arc::new(AtomicU32::new(2.0f32.to_bits()));
        let stop = Arc::new(AtomicBool::new(false));
        let job = mdm_tools::convert::Job {
            ffmpeg: exe,
            input: work.file.clone(),
            target: work.convert.unwrap_or(Target::Phone),
            dir: work.file.parent().map(PathBuf::from).unwrap_or_default(),
            hardware: work.hardware,
        };
        let (p, s, keep) = (progress.clone(), stop.clone(), work.keep_original);
        // A thread the system never gives drops `tx`: the conversion ends failed.
        crate::launch::spawn("ddm-convert", move || {
            let res =
                mdm_tools::convert::convert(&job, &|f| p.store(f.to_bits(), Ordering::Relaxed), &s);
            if let Ok(d) = &res {
                tracing::info!(
                    "convert: {} ({}, {})",
                    d.path.display(),
                    if d.remuxed { "copied" } else { "encoded" },
                    d.encoder.map_or("no video encoder", |e| e.name())
                );
                // The original to the Recycle Bin here, not on the window's thread (the
                // Trash's program may ask first, #222).
                if !keep {
                    crate::trash::all_to_bin(std::slice::from_ref(&job.input));
                }
            }
            let made = res.map(|d| Made {
                trashed: !keep && !job.input.exists(),
                size: std::fs::metadata(&d.path).map(|m| m.len()).ok(),
                file: d.path,
            });
            let _ = tx.send(made.map_err(|e| convert_words(&e)));
        });
        self.converting = Some(Running {
            work,
            progress,
            stop,
            done: rx,
        });
    }
}

/// A folder's sending on a thread of its own.
fn start_send(work: Work) -> Running {
    let (tx, rx) = std::sync::mpsc::channel();
    let progress = Arc::new(AtomicU32::new(0f32.to_bits()));
    let stop = Arc::new(AtomicBool::new(false));
    let (p, s, w) = (progress.clone(), stop.clone(), work.clone());
    crate::launch::spawn("ddm-send", move || {
        let res = match folder_of(w.send.as_ref()) {
            Ok(dir) => {
                let moving = matches!(w.send, Some(Dest::Cloud { .. })) && w.cloud_move;
                put(
                    &w.file,
                    &dir,
                    moving,
                    &|f| p.store(f.to_bits(), Ordering::Relaxed),
                    &s,
                )
                .map_err(|e| e.words())
            }
            Err(e) => Err(e),
        };
        let _ = tx.send(res.map(|file| Made {
            file,
            trashed: false,
            size: None,
        }));
    });
    Running {
        work,
        progress,
        stop,
        done: rx,
    }
}

/// The folder `dest` names now: a cloud service's as found on this computer.
fn folder_of(dest: Option<&Dest>) -> Result<PathBuf, String> {
    match dest {
        Some(Dest::Folder { path }) => Ok(path.clone()),
        Some(Dest::Cloud { service }) => cloud::find(&cloud::Env::system())
            .into_iter()
            .find(|p| p.service == *service)
            .map(|p| p.dir)
            .ok_or_else(|| not_here(*service)),
        _ => Err("no folder".into()),
    }
}

fn not_here(service: Service) -> String {
    crate::i18n::fmt(
        // i18n: why a file couldn't be sent: the cloud service's app (OneDrive, Dropbox…) isn't set up on this computer; {service} its name
        crate::i18n::t("{service} isn't set up on this computer"),
        &[("service", crate::i18n::t(service.name()))],
    )
}

/// A conversion's failure in words, for the download's log.
pub fn convert_words(e: &ConvertError) -> String {
    let t = |s: &'static str| crate::i18n::t(s).to_owned();
    match e {
        // i18n: why a file couldn't be converted to MP3 or M4A: it holds no sound
        ConvertError::NoAudio => t("This file has no sound"),
        // i18n: why a file couldn't be converted to an MP4 video: it holds no picture (a sound file)
        ConvertError::NoVideo => t("This file has no picture"),
        ConvertError::NoSpace => CopyError::NoSpace.words(),
        // i18n: Smaller video made a file that wasn't smaller than the original (already small): nothing was kept
        ConvertError::NotSmaller => t("This video is as small as it gets: the original is kept"),
        ConvertError::Stopped => CopyError::Stopped.words(),
        // i18n: why a file couldn't be converted: it isn't a video or sound file DDM reads (damaged, or another kind)
        ConvertError::Unreadable(_) => t("This file isn't a video or sound file DDM can read"),
        ConvertError::Failed(why) | ConvertError::Io(why) => why.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(id: u64, file: PathBuf, send: Option<Dest>) -> Work {
        Work {
            id,
            file,
            convert: None,
            send,
            keep_original: true,
            cloud_move: false,
            hardware: true,
        }
    }

    fn until_idle(jobs: &mut Jobs) -> Vec<Event> {
        let mut all = Vec::new();
        for _ in 0..500 {
            all.extend(jobs.poll());
            if !jobs.busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        all
    }

    #[test]
    fn sends_in_turn_and_says_how_it_went() {
        let t = tempfile::tempdir().unwrap();
        let a = t.path().join("a.mp3");
        std::fs::write(&a, b"aaaa").unwrap();
        let to = t.path().join("Shared");
        let mut jobs = Jobs::default();
        jobs.add(work(1, a.clone(), Some(Dest::Phone)));
        jobs.add(work(2, a.clone(), Some(Dest::Folder { path: to.clone() })));
        jobs.add(work(
            3,
            t.path().join("gone.mp3"),
            Some(Dest::Folder { path: to.clone() }),
        ));
        assert!(jobs.has(2) && jobs.has(3));
        assert!(jobs.status(3).is_some(), "waiting");
        let events = until_idle(&mut jobs);
        assert!(events.contains(&Event::Offer {
            id: 1,
            file: a.clone()
        }));
        assert!(events.contains(&Event::Sent {
            id: 2,
            from: a.clone(),
            to: to.join("a.mp3"),
            moved: false
        }));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Failed {
                id: 3,
                converting: false,
                ..
            }
        )));
        assert!(jobs.status(3).is_some(), "the failure shows");
        assert_eq!(jobs.status(2), None);
        jobs.forget(3);
        assert_eq!(jobs.status(3), None);
    }
}
