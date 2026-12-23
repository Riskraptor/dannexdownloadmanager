//! The fonts for scripts outside the interface language (a file name in Bangla, a page title in
//! Japanese) and for emoji, loaded the first time a character of theirs is drawn.

use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[cfg(not(any(windows, target_os = "macos")))]
use super::{fc_ask, fc_next_best};
#[cfg(any(windows, target_os = "macos"))]
use super::{font_dir, font_path, read_font};

/// The fonts for scripts outside the interface language, loaded the first time a character
/// needs one (#405): a file or video named in Bangla, Japanese, Thai... The interface language's
/// own script fonts are loaded up front ([`SCRIPT_FONTS`], kept small for #72); anything else
/// comes from the system on demand, only when text in that script is shown.
///
/// Windows and macOS: the blocks below name the system's font for each script. Linux: fontconfig
/// is asked for a font that has the character (`:charset=`), one question per Unicode block.
pub(super) struct ScriptFallback {
    /// Whose text is drawn again when a font comes late.
    ctx: egui::Context,
}

impl ScriptFallback {
    pub(super) fn new(ctx: &egui::Context) -> Self {
        ScriptFallback { ctx: ctx.clone() }
    }
}

/// One script's fonts on demand: a key, its code points, the files to try (in order).
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(super) struct FallbackFont {
    key: &'static str,
    ranges: &'static [(u32, u32)],
    pub(super) files: &'static [&'static str],
}

/// Windows' fonts for the scripts egui's fonts and Segoe UI don't cover.
#[cfg(windows)]
pub(super) const FALLBACK_FONTS: &[FallbackFont] = &[
    FallbackFont {
        key: "indic",
        ranges: &[(0x0900, 0x0DFF), (0x1C50, 0x1C7F), (0xABC0, 0xABFF)],
        files: &["Nirmala.ttc", "Nirmala.ttf"],
    },
    FallbackFont {
        key: "thai-lao-khmer",
        ranges: &[(0x0E00, 0x0EFF), (0x1780, 0x17FF), (0x19E0, 0x1A1F)],
        files: &["LeelawUI.ttf", "leelawdb.ttf", "tahoma.ttf"],
    },
    FallbackFont {
        key: "myanmar",
        ranges: &[(0x1000, 0x109F), (0xA9E0, 0xA9FF), (0xAA70, 0xAA7F)],
        files: &["mmrtext.ttf"],
    },
    FallbackFont {
        key: "tibetan",
        ranges: &[(0x0F00, 0x0FFF)],
        files: &["himalaya.ttf"],
    },
    FallbackFont {
        key: "ethiopic",
        ranges: &[(0x1200, 0x139F), (0x2D80, 0x2DDF), (0xAB00, 0xAB2F)],
        files: &["ebrima.ttf"],
    },
    FallbackFont {
        key: "cherokee",
        ranges: &[(0x13A0, 0x13FF), (0xAB70, 0xABBF)],
        files: &["gadugi.ttf"],
    },
    FallbackFont {
        key: "african",
        ranges: &[
            (0x07C0, 0x07FF),
            (0x2D30, 0x2D7F),
            (0xA500, 0xA63F),
            (0x10480, 0x104AF),
            (0x1E900, 0x1E95F),
        ],
        files: &["ebrima.ttf"],
    },
    FallbackFont {
        key: "thaana",
        ranges: &[(0x0780, 0x07BF)],
        files: &["mvboli.ttf"],
    },
    FallbackFont {
        key: "canadian",
        ranges: &[(0x1400, 0x167F), (0x18B0, 0x18FF)],
        files: &["gadugi.ttf"],
    },
    FallbackFont {
        key: "yi",
        ranges: &[(0xA000, 0xA4CF)],
        files: &["msyi.ttf"],
    },
    FallbackFont {
        key: "mongolian",
        ranges: &[(0x1800, 0x18AF)],
        files: &["monbaiti.ttf"],
    },
    FallbackFont {
        key: "tai-le",
        ranges: &[(0x1950, 0x197F)],
        files: &["taile.ttf"],
    },
    FallbackFont {
        key: "new-tai-lue",
        ranges: &[(0x1980, 0x19DF)],
        files: &["ntailu.ttf"],
    },
    FallbackFont {
        key: "phags-pa",
        ranges: &[(0xA840, 0xA87F)],
        files: &["phagspa.ttf"],
    },
    FallbackFont {
        key: "javanese",
        ranges: &[(0xA980, 0xA9DF)],
        files: &["javatext.ttf"],
    },
    FallbackFont {
        key: "historic",
        ranges: &[
            (0x0700, 0x074F),
            (0x1680, 0x16FF),
            (0x2C00, 0x2C5F),
            (0x2C80, 0x2CFF),
        ],
        files: &["seguihis.ttf", "seguisym.ttf"],
    },
    FallbackFont {
        key: "hangul",
        ranges: &[
            (0x1100, 0x11FF),
            (0x3130, 0x318F),
            (0xA960, 0xA97F),
            (0xAC00, 0xD7FF),
        ],
        files: &["malgun.ttf"],
    },
    FallbackFont {
        key: "japanese",
        ranges: &[(0x3040, 0x30FF), (0x31F0, 0x31FF), (0xFF66, 0xFF9F)],
        files: &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"],
    },
    FallbackFont {
        key: "han",
        ranges: &[
            (0x2E80, 0x2FFF),
            (0x3000, 0x303F),
            (0x3100, 0x312F),
            (0x31A0, 0x31BF),
            (0x3200, 0x33FF),
            (0x3400, 0x4DBF),
            (0x4E00, 0x9FFF),
            (0xF900, 0xFAFF),
            (0xFE30, 0xFE4F),
            (0xFF00, 0xFF65),
            (0xFFE0, 0xFFEF),
            (0x20000, 0x3FFFF),
        ],
        files: &[
            "msyh.ttc",
            "msjh.ttc",
            "simsun.ttc",
            "YuGothM.ttc",
            "msgothic.ttc",
        ],
    },
    // The emoji egui's fonts and Segoe UI Symbol haven't got, most of those since 2017: their
    // outlines, in the text's own colour. Its 12 MB are read once, and only for one of these.
    FallbackFont {
        key: "emoji",
        ranges: &[
            (0x2600, 0x27BF),
            (0x1F170, 0x1F251),
            (0x1F300, 0x1F64F),
            (0x1F680, 0x1F6FF),
            (0x1F7E0, 0x1F7F0),
            (0x1F90C, 0x1F9FF),
            (0x1FA70, 0x1FAFF),
        ],
        files: &["seguiemj.ttf"],
    },
];

/// macOS's fonts for the same scripts; Arial Unicode for what isn't listed. No emoji: its font has
/// coloured pictures only, which DDM's text can't draw (and 190 MB of them), so those egui's own
/// font hasn't got stay boxes there. Compiled everywhere, so the tests check it on every system.
#[cfg(target_os = "macos")]
const FALLBACK_FONTS: &[FallbackFont] = MACOS_FALLBACK_FONTS;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(super) const MACOS_FALLBACK_FONTS: &[FallbackFont] = &[
    FallbackFont {
        key: "japanese",
        ranges: &[(0x3040, 0x30FF), (0x31F0, 0x31FF), (0xFF66, 0xFF9F)],
        files: &["ヒラギノ角ゴシック W3.ttc", "Hiragino Sans GB.ttc"],
    },
    FallbackFont {
        key: "hangul",
        ranges: &[
            (0x1100, 0x11FF),
            (0x3130, 0x318F),
            (0xA960, 0xA97F),
            (0xAC00, 0xD7FF),
        ],
        files: &["AppleSDGothicNeo.ttc"],
    },
    FallbackFont {
        key: "han",
        ranges: &[
            (0x2E80, 0x303F),
            (0x3100, 0x312F),
            (0x3200, 0x4DBF),
            (0x4E00, 0x9FFF),
            (0xF900, 0xFAFF),
            (0xFE30, 0xFE4F),
            (0xFF00, 0xFFEF),
            (0x20000, 0x3FFFF),
        ],
        files: &[
            "PingFang.ttc",
            "Hiragino Sans GB.ttc",
            "STHeiti Light.ttc",
            "Supplemental/Songti.ttc",
        ],
    },
    FallbackFont {
        key: "khmer",
        ranges: &[(0x1780, 0x17FF), (0x19E0, 0x19FF)],
        files: &["Supplemental/Khmer Sangam MN.ttf"],
    },
    FallbackFont {
        key: "lao",
        ranges: &[(0x0E80, 0x0EFF)],
        files: &["Supplemental/Lao Sangam MN.ttf"],
    },
    FallbackFont {
        key: "ethiopic",
        ranges: &[(0x1200, 0x139F), (0x2D80, 0x2DDF), (0xAB00, 0xAB2F)],
        files: &["Supplemental/Kefa.ttc", "Kefa.ttc"],
    },
    // Arial Unicode has no Sinhala.
    FallbackFont {
        key: "sinhala",
        ranges: &[(0x0D80, 0x0DFF)],
        files: &["Supplemental/Sinhala Sangam MN.ttc"],
    },
    // Armenian, Hebrew and the Arabic script (Persian, Urdu: #533) too: the system font (SF)
    // has none of them, and Windows' Segoe UI, which has them, isn't there. The same font an
    // Arabic or Persian interface loads ([`SCRIPT_FONTS`]).
    FallbackFont {
        key: "unicode",
        ranges: &[
            (0x0530, 0x13FF),
            (0x1800, 0x1FFF),
            (0xFB1D, 0xFDFF),
            (0xFE70, 0xFEFF),
        ],
        files: &["Supplemental/Arial Unicode.ttf"],
    },
];

/// The font in `fonts` for `c`: the first that lists its code point.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub(super) fn fallback_entry(
    fonts: &'static [FallbackFont],
    c: char,
) -> Option<&'static FallbackFont> {
    let cp = c as u32;
    fonts
        .iter()
        .find(|f| f.ranges.iter().any(|&(a, b)| (a..=b).contains(&cp)))
}

/// How long a pass waits for a font: most are there in a third of it, and the text is drawn right
/// the first time. A disk that sleeps, or a busy fontconfig, held the window for as long as it
/// took.
const PATIENCE: Duration = if cfg!(test) {
    Duration::from_secs(20)
} else {
    Duration::from_millis(75)
};

/// A font on its way from the disk, read on a thread of its own.
#[derive(Default)]
struct Coming {
    font: Mutex<Font>,
    came: Condvar,
}

#[derive(Default)]
struct Font {
    /// Once it was read: none when this computer has none.
    read: Option<Option<egui::FontData>>,
    /// Text was drawn without it.
    late: bool,
}

impl Coming {
    /// It was read. True: text was drawn without it, to be drawn again.
    fn put(&self, font: Option<egui::FontData>) -> bool {
        let mut f = self.font.lock().unwrap_or_else(|e| e.into_inner());
        f.read = Some(font);
        self.came.notify_all();
        f.late
    }

    /// The font, waited for once, at most `patience`.
    fn get(&self, patience: Duration) -> Option<egui::FontData> {
        let f = self.font.lock().unwrap_or_else(|e| e.into_inner());
        let patience = if f.late { Duration::ZERO } else { patience };
        let (mut f, _) = self
            .came
            .wait_timeout_while(f, patience, |f| f.read.is_none())
            .unwrap_or_else(|e| e.into_inner());
        f.late |= f.read.is_none();
        f.read.clone().flatten()
    }
}

/// The font for `c`, read once per font, shared by every family that asks; none yet when it takes
/// long: `ctx` draws its text again once it is there.
fn fallback_font(ctx: &egui::Context, c: char) -> Option<(String, egui::FontData)> {
    static ASKED: Mutex<BTreeMap<String, Arc<Coming>>> = Mutex::new(BTreeMap::new());

    #[cfg(any(windows, target_os = "macos"))]
    let (key, files): (String, Vec<std::path::PathBuf>) = {
        let font = fallback_entry(FALLBACK_FONTS, c)?;
        let dir = font_dir();
        (
            format!("fallback:{}", font.key),
            font.files.iter().map(|f| font_path(&dir, f)).collect(),
        )
    };
    // One question per Unicode block: a script's letters don't each need an fc-match.
    #[cfg(not(any(windows, target_os = "macos")))]
    let key = format!("fallback:{:x}", (c as u32) >> 8);

    let read = move || {
        #[cfg(any(windows, target_os = "macos"))]
        let bytes = files.iter().find_map(|f| read_font(f))?;
        #[cfg(not(any(windows, target_os = "macos")))]
        let bytes = fc_lookup(&format!(":charset={:x}", c as u32))?;
        let mut tweak = egui::FontTweak::default();
        tweak.set_baseline_fallback(true);
        #[cfg(windows)]
        {
            tweak.hinting_target =
                egui::epaint::text::HintingTarget::Smooth(egui::epaint::text::SmoothHinting {
                    light: false,
                    symmetric_rendering: false,
                    preserve_linear_metrics: false,
                });
            tweak.subpixel_binning = Some(false);
        }
        let index = super::regular_face(&bytes);
        let mut font = egui::FontData::from_owned(bytes).tweak(tweak);
        font.index = index;
        Some(font)
    };
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    let coming = asked.entry(key.clone()).or_insert_with(|| {
        let coming = Arc::new(Coming::default());
        let (there, none, ctx) = (coming.clone(), coming.clone(), ctx.clone());
        crate::launch::spawn_else(
            "font",
            move || {
                if there.put(read()) {
                    // What egui knows of the characters no font had is forgotten with this.
                    ctx.set_font_providers(vec![Arc::new(ScriptFallback::new(&ctx))]);
                }
            },
            move || {
                none.put(None);
            },
        );
        coming
    });
    let coming = coming.clone();
    drop(asked);
    Some((key, coming.get(PATIENCE)?))
}

/// The font fontconfig names for one pattern, asked right now (Linux, a character no loaded font
/// has): its best answer that can be drawn with.
#[cfg(not(any(windows, target_os = "macos")))]
fn fc_lookup(pattern: &str) -> Option<Vec<u8>> {
    let out = fc_ask(pattern, false).output().ok()?;
    let file = String::from_utf8(out.stdout).ok()?;
    let file = file.trim();
    if !out.status.success() || file.is_empty() {
        return None;
    }
    super::read_font(std::path::Path::new(file))
        .or_else(|| fc_next_best(pattern).map(|(_, bytes)| bytes))
}

impl egui::FontProvider for ScriptFallback {
    fn font_for(&self, request: &egui::FallbackRequest<'_>) -> Option<egui::FontInsert> {
        let c = request.cluster.chars().next()?;
        let (key, data) = fallback_font(&self.ctx, c)?;
        Some(egui::FontInsert::new(&key, data, Vec::new()))
    }
}

/// Tell the text system where the scripts outside the interface language come from, once.
pub(super) fn add_script_fallback(ctx: &egui::Context) {
    static ADDED: std::sync::Once = std::sync::Once::new();
    ADDED.call_once(|| ctx.add_font_provider(Arc::new(ScriptFallback::new(ctx))));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font that takes long is waited for once, a moment, and its text drawn again when it
    /// comes; one that is there in time asks for nothing more.
    #[test]
    fn a_font_that_takes_long_holds_nothing_up() {
        let (soon, long) = (Duration::from_millis(30), Duration::from_secs(60));
        let font = || Some(egui::FontData::from_static(b"a font"));
        let slow = Coming::default();
        let start = std::time::Instant::now();
        assert!(slow.get(soon).is_none());
        assert!(slow.get(long).is_none());
        assert!(start.elapsed() < long / 2, "waited for again");
        assert!(slow.put(font()), "its text is drawn again");
        assert!(slow.get(soon).is_some());

        let quick = Arc::new(Coming::default());
        let reading = quick.clone();
        let reader = std::thread::spawn(move || reading.put(font()));
        assert!(quick.get(long).is_some());
        assert!(!reader.join().unwrap(), "nothing was drawn without it");
        // None on this computer: the same, without a font.
        let none = Coming::default();
        assert!(!none.put(None));
        assert!(none.get(long).is_none());
        assert!(start.elapsed() < long / 2);
    }
}
