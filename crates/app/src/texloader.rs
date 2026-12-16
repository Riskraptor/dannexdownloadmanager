//! The textures of images drawn by address (the toolbar's and dialogs' SVG icons, the logo,
//! flags), kept for every window alike.
//!
//! egui's own texture loader keeps each SVG at every size it is drawn at, and at the end of each
//! pass drops the sizes "not used this pass", by the pass's number. That number is the window's
//! own (each viewport counts its passes), while the cache is the whole app's: the main window,
//! tens of thousands of passes in, dropped the sizes a dialog had just drawn, a few dozen passes
//! in, while the dialog still showed them. The dialog then drew a texture that was gone ("Missing
//! texture" in the log, every frame while a Download File Info or Download complete was open), and
//! loaded and drew the icons again on every pass. Here a size is dropped when no window has drawn
//! it for [`KEEP`]: the same cache, the same loading, the time the same for every window.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use egui::load::{
    ImagePoll, SizeHint, SizedTexture, TextureLoadResult, TextureLoader, TexturePoll,
};
use egui::{Context, TextureHandle, TextureOptions, Vec2};

/// How long a size of an image no window draws is kept (one that some window draws, never
/// dropped).
pub const KEEP: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    uri: String,
    options: TextureOptions,
}

struct Entry {
    used: Instant,
    /// The image's own size (an SVG's, or its pixels').
    source_size: Vec2,
    handle: TextureHandle,
}

/// An SVG's sizes (by size hint), or a picture's one texture (None).
type Bucket = HashMap<Option<SizeHint>, Entry>;

/// egui's texture loader, dropping by time instead of by one window's pass number.
#[derive(Default)]
pub struct Loader {
    cache: Mutex<HashMap<Key, Bucket>>,
}

/// Installs it before egui's own (it is asked first).
pub fn install(ctx: &Context) {
    ctx.add_texture_loader(std::sync::Arc::new(Loader::default()));
}

impl Loader {
    fn cache(&self) -> std::sync::MutexGuard<'_, HashMap<Key, Bucket>> {
        self.cache.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The end of a pass at `now`: of an image kept at several sizes, those no window drew for
    /// [`KEEP`] are dropped (a window resized or zoomed leaves sizes nobody draws again).
    fn drop_unused(&self, now: Instant) {
        self.cache().retain(|_, bucket| {
            if bucket.len() >= 2 {
                bucket.retain(|_, e| now.saturating_duration_since(e.used) < KEEP);
            }
            !bucket.is_empty()
        });
    }

    /// How many textures are kept (tests).
    #[cfg(test)]
    fn kept(&self) -> usize {
        self.cache().values().map(HashMap::len).sum()
    }
}

fn is_svg(uri: &str) -> bool {
    let path = uri.split(['?', '#']).next().unwrap_or(uri);
    path.rsplit('.')
        .next()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

impl TextureLoader for Loader {
    fn id(&self) -> &str {
        concat!(module_path!(), "::Loader")
    }

    fn load(
        &self,
        ctx: &Context,
        uri: &str,
        texture_options: TextureOptions,
        size_hint: SizeHint,
    ) -> TextureLoadResult {
        // An SVG is drawn at the size it is shown at (scaled up, it would blur): each size its own.
        let sized = is_svg(uri).then_some(size_hint);
        let key = Key {
            uri: uri.to_owned(),
            options: texture_options,
        };
        if let Some(e) = self
            .cache()
            .get_mut(&key)
            .and_then(|bucket| bucket.get_mut(&sized))
        {
            e.used = Instant::now();
            return Ok(TexturePoll::Ready {
                texture: SizedTexture::new(e.handle.id(), e.source_size),
            });
        }
        // Not under the cache's lock: the image loaders may take a while (an SVG drawn).
        match ctx.try_load_image(uri, size_hint)? {
            ImagePoll::Pending { size } => Ok(TexturePoll::Pending { size }),
            ImagePoll::Ready { image } => {
                let source_size = image.source_size;
                let handle = ctx.load_texture(uri, image, texture_options);
                let texture = SizedTexture::new(handle.id(), source_size);
                self.cache().entry(key).or_default().insert(
                    sized,
                    Entry {
                        used: Instant::now(),
                        source_size,
                        handle,
                    },
                );
                // As egui's: its bytes and pixels let go once it is a texture, when asked to.
                if ctx.options(|o| o.reduce_texture_memory) {
                    let loaders = ctx.loaders();
                    use egui::load::BytesLoader as _;
                    loaders.include.forget(uri);
                    for loader in loaders.bytes.lock().iter().rev() {
                        loader.forget(uri);
                    }
                    for loader in loaders.image.lock().iter().rev() {
                        loader.forget(uri);
                    }
                }
                Ok(TexturePoll::Ready { texture })
            }
        }
    }

    fn forget(&self, uri: &str) {
        self.cache().retain(|k, _| k.uri != uri);
    }

    fn forget_all(&self) {
        self.cache().clear();
    }

    fn end_pass(&self, _pass_index: u64) {
        // The pass's number is its window's own: never compared with another window's.
        self.drop_unused(Instant::now());
    }

    fn byte_size(&self) -> usize {
        self.cache()
            .values()
            .flat_map(HashMap::values)
            .map(|e| e.handle.byte_size())
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="red"/></svg>"#;

    fn ctx() -> Context {
        let ctx = Context::default();
        egui_extras::install_image_loaders(&ctx);
        ctx.include_bytes("bytes://test/icon.svg", SVG);
        ctx
    }

    fn at(ctx: &Context, loader: &dyn TextureLoader, px: u32) -> egui::TextureId {
        match loader
            .load(
                ctx,
                "bytes://test/icon.svg",
                TextureOptions::LINEAR,
                SizeHint::Size {
                    width: px,
                    height: px,
                    maintain_aspect_ratio: true,
                },
            )
            .unwrap()
        {
            TexturePoll::Ready { texture } => texture.id,
            TexturePoll::Pending { .. } => panic!("an included SVG is ready at once"),
        }
    }

    /// The main window (its passes in the thousands) and a dialog (a few) draw one icon at two
    /// sizes, passes taking turns. egui's own loader drops the dialog's size at the main
    /// window's every pass (the bug); this one keeps both, the same textures every pass.
    #[test]
    fn an_icon_two_windows_draw_is_kept_for_both() {
        let ctx = ctx();
        // Each window draws during its pass, then its pass ends with its own number.
        let own = egui::load::DefaultTextureLoader::default();
        own.end_pass(20_000);
        let main = at(&ctx, &own, 16);
        own.end_pass(30);
        let dialog = at(&ctx, &own, 24);
        own.end_pass(20_001);
        assert_eq!(at(&ctx, &own, 16), main);
        assert_ne!(
            at(&ctx, &own, 24),
            dialog,
            "egui's own loader dropped the dialog's size at the main window's pass"
        );

        let ours = Loader::default();
        ours.end_pass(20_000);
        let main = at(&ctx, &ours, 16);
        ours.end_pass(30);
        let dialog = at(&ctx, &ours, 24);
        for pass in 1..50u64 {
            ours.end_pass(20_000 + pass);
            assert_eq!(at(&ctx, &ours, 16), main, "pass {pass}");
            ours.end_pass(30 + pass);
            assert_eq!(at(&ctx, &ours, 24), dialog, "pass {pass}");
        }
        assert_eq!(ours.kept(), 2);
    }

    /// A size no window has drawn for a while (the window zoomed, closed) is let go; the last
    /// size of an image, and a picture's one texture, are kept.
    #[test]
    fn sizes_nobody_draws_are_let_go() {
        let ctx = ctx();
        let ours = Loader::default();
        at(&ctx, &ours, 16);
        at(&ctx, &ours, 24);
        let later = Instant::now() + KEEP + Duration::from_secs(1);
        ours.drop_unused(Instant::now());
        assert_eq!(ours.kept(), 2, "both drawn just now");
        ours.drop_unused(later);
        assert_eq!(
            ours.kept(),
            0,
            "neither drawn since: a bucket of two, both old"
        );
        at(&ctx, &ours, 16);
        ours.drop_unused(later);
        assert_eq!(ours.kept(), 1, "an image's only size is kept");
        ours.forget("bytes://test/icon.svg");
        assert_eq!(ours.kept(), 0);
    }
}
