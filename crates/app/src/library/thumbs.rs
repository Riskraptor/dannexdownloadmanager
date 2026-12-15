//! The thumbnails on the window's side: asked of their thread ([`super::grab`]) the first time a
//! tile shows, uploaded a few per frame as they come, the least recently drawn let go past a few
//! hundred (each comes back from the disk's copy at once). A frame never waits for one: a tile
//! shows its file type's icon until then, or when there's none.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

use super::grab::{self, Made, Want};
use super::media::Media;

/// At most this many thumbnails kept as textures (about 50 MB), the least recently drawn let
/// go past it.
const KEPT: usize = 240;

/// At most this many uploaded per frame.
const PER_FRAME: usize = 6;

/// A file with none is asked again after this (ffmpeg may have come meanwhile).
const AGAIN: Duration = Duration::from_secs(60);

enum Thumb {
    Asked,
    Ready {
        texture: egui::TextureHandle,
        used: u64,
    },
    None(Instant),
}

#[derive(Default)]
pub struct Thumbs {
    channel: Option<(Sender<Want>, Receiver<Made>)>,
    /// When the thread last didn't start (the system out of memory) or ended: tried again
    /// after [`AGAIN`].
    failed: Option<Instant>,
    shown: HashMap<u64, Thumb>,
    /// Each file's length as ffmpeg said it (seconds).
    durations: HashMap<u64, f64>,
    frame: u64,
    /// Made-up thumbnails (`/show library:sample`): none are asked.
    pub sample: bool,
    /// With `sample`: every one as if on its way (`/show library:thumbs`).
    pub sample_waiting: bool,
}

impl Thumbs {
    /// At every frame the Library shows: what came is uploaded (a few at a time), and the least
    /// recently drawn let go.
    pub fn take(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        let Some((_, rx)) = &self.channel else {
            return;
        };
        let mut came = 0;
        let mut gone = false;
        while came < PER_FRAME {
            let made = match rx.try_recv() {
                Ok(made) => made,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    gone = true;
                    break;
                }
            };
            came += 1;
            if let Some(d) = made.duration {
                self.durations.insert(made.id, d);
            }
            let thumb = match made.image {
                Some(image) => Thumb::Ready {
                    texture: ctx.load_texture(
                        format!("library-thumb-{}", made.id),
                        image,
                        egui::TextureOptions::LINEAR,
                    ),
                    used: self.frame,
                },
                None => Thumb::None(Instant::now()),
            };
            self.shown.insert(made.id, thumb);
        }
        if came == PER_FRAME {
            ctx.request_repaint();
        }
        if gone {
            self.lost();
        }
        self.let_go();
    }

    /// The thread never started (the system out of memory) or ended, with what it was asked:
    /// started again after [`AGAIN`], those asked again then.
    fn lost(&mut self) {
        self.channel = None;
        self.failed = Some(Instant::now());
        self.shown.retain(|_, t| !matches!(t, Thumb::Asked));
    }

    /// `m`'s thumbnail and its size when it is ready (asked for now otherwise).
    pub fn get(&mut self, ctx: &egui::Context, m: &Media) -> Option<(egui::TextureId, egui::Vec2)> {
        if self.sample {
            return None;
        }
        let frame = self.frame;
        match self.shown.get_mut(&m.id) {
            Some(Thumb::Ready { texture, used }) => {
                *used = frame;
                return Some((texture.id(), texture.size_vec2()));
            }
            Some(Thumb::Asked) => return None,
            Some(Thumb::None(at)) if at.elapsed() < AGAIN => return None,
            _ => {}
        }
        if self.channel.is_none() {
            if self.failed.is_some_and(|t| t.elapsed() < AGAIN) {
                return None;
            }
            self.channel = Some(grab::start(ctx));
        }
        let (tx, _) = self.channel.as_ref()?;
        let want = Want {
            id: m.id,
            path: m.path.clone(),
            music: !m.video,
        };
        if tx.send(want).is_ok() {
            self.shown.insert(m.id, Thumb::Asked);
        } else {
            self.lost();
        }
        None
    }

    /// `m`'s thumbnail is on its way (asked of its thread, not made yet): its tile shows the
    /// picture's bone meanwhile, not the icon of a file that has none.
    pub fn waiting(&self, m: &Media) -> bool {
        if self.sample {
            return self.sample_waiting;
        }
        matches!(self.shown.get(&m.id), Some(Thumb::Asked))
    }

    /// `m`'s picture as a tile draws it: its thumbnail (asked for now when not there), whether
    /// one is on its way, and how much of one that just came shows (it fades in,
    /// crate::loading).
    pub fn picture(&mut self, ui: &egui::Ui, m: &Media) -> Picture {
        let texture = self.get(ui.ctx(), m);
        let waiting = texture.is_none() && self.waiting(m);
        let id = egui::Id::unique(("library-thumb", m.id));
        let shown = crate::loading::arrived(ui, id, texture.is_some());
        Picture {
            texture,
            waiting,
            shown,
        }
    }
}

/// [`Thumbs::picture`]'s answer.
pub struct Picture {
    pub texture: Option<(egui::TextureId, egui::Vec2)>,
    pub waiting: bool,
    pub shown: f32,
}

impl Thumbs {
    /// `m`'s length as ffmpeg said it, once its thumbnail was made.
    pub fn duration(&self, m: &Media) -> Option<f64> {
        self.durations.get(&m.id).copied()
    }

    /// The least recently drawn textures let go past [`KEPT`].
    fn let_go(&mut self) {
        let ready = self
            .shown
            .values()
            .filter(|t| matches!(t, Thumb::Ready { .. }))
            .count();
        if ready <= KEPT {
            return;
        }
        let mut by_use: Vec<(u64, u64)> = self
            .shown
            .iter()
            .filter_map(|(id, t)| match t {
                Thumb::Ready { used, .. } => Some((*used, *id)),
                _ => None,
            })
            .collect();
        by_use.sort_unstable();
        for (_, id) in by_use.into_iter().take(ready - KEPT * 5 / 6) {
            self.shown.remove(&id);
        }
    }
}
