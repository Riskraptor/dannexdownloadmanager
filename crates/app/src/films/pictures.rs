//! TMDB's pictures as textures: decoded off the window's thread, uploaded when first drawn, the
//! ones drawn longest ago let go (each comes back from the disk).

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// At most this many held (a poster is about 0.7 MB).
const HELD: usize = 120;

/// The largest side a picture may have: more isn't one of TMDB's sizes.
const SIDE: u32 = 4096;

/// One that didn't come is asked again after this, when still looked at.
const AGAIN: Duration = Duration::from_secs(30);

/// What there is to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Picture {
    /// There is none.
    None,
    Waiting,
    Ready(egui::TextureId, egui::Vec2),
}

enum State {
    Waiting,
    Came(egui::ColorImage),
    Ready(egui::TextureHandle),
    Missing(Instant),
}

#[derive(Default)]
pub struct Pictures {
    all: HashMap<String, (State, u64)>,
}

impl Pictures {
    /// `name`'s picture; None: it is to be asked for.
    pub fn get(&mut self, ctx: &egui::Context, name: &str, now: u64) -> Option<Picture> {
        let (state, used) = self.all.get_mut(name)?;
        *used = now;
        if let State::Came(image) = state {
            let image = std::mem::take(image);
            *state = State::Ready(ctx.load_texture(
                format!("film-{name}"),
                image,
                egui::TextureOptions::LINEAR,
            ));
        }
        match state {
            State::Ready(t) => Some(Picture::Ready(t.id(), t.size_vec2())),
            State::Missing(at) if at.elapsed() > AGAIN => None,
            State::Missing(_) => Some(Picture::None),
            _ => Some(Picture::Waiting),
        }
    }

    pub fn waits(&mut self, name: &str, now: u64) {
        if self.all.len() >= HELD {
            let mut by_use: Vec<(u64, String)> = self
                .all
                .iter()
                .filter(|(_, (s, _))| !matches!(s, State::Waiting))
                .map(|(n, (_, used))| (*used, n.clone()))
                .collect();
            by_use.sort_unstable();
            for (_, n) in by_use.into_iter().take(HELD / 4) {
                self.all.remove(&n);
            }
        }
        self.all.insert(name.to_owned(), (State::Waiting, now));
    }

    pub fn came(&mut self, name: &str, image: Option<egui::ColorImage>) {
        if let Some((state, _)) = self.all.get_mut(name) {
            *state = image.map_or_else(|| State::Missing(Instant::now()), State::Came);
        }
    }
}

/// A picture's bytes as an image (None: not one, or too large to be one of TMDB's).
pub async fn decode(bytes: Vec<u8>) -> Option<egui::ColorImage> {
    crate::launch::blocking_here(move || read(&bytes))
        .await
        .ok()?
}

fn read(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(SIDE);
    limits.max_image_height = Some(SIDE);
    limits.max_alloc = Some(96 << 20);
    r.limits(limits);
    let img = r.decode().ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_read_and_rubbish_is_not_one() {
        let mut png = Vec::new();
        image::RgbImage::from_pixel(3, 5, image::Rgb([9, 8, 7]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert_eq!(read(&png).unwrap().size, [3, 5]);
        assert!(read(b"<html>not found</html>").is_none());
        assert!(read(&png[..20]).is_none());
        assert!(read(&[]).is_none());
    }
}
