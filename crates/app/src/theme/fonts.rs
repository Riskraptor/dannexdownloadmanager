//! The fonts from the system (D-019: nothing bundled): the interface font, each script's fonts
//! for the interface language (all of them while the language picker shows every language), the
//! symbols, and the text drawn smooth or classic.

use super::*;

/// The system's fonts for the scripts the UI font lacks (D-019; nothing bundled): a key, the
/// files to try (in the fonts folder), the interface languages that need it. CJK fonts are large
/// (13–20 MB), so only the interface language's are loaded, and all of them while the language
/// picker shows every language by its own name ([`all_scripts`]). Windows: Segoe UI and Tahoma
/// already cover Arabic, Hebrew, Armenian and Georgian.
#[cfg(windows)]
const SCRIPT_FONTS: &[(&str, &[&str], &[&str])] = &[
    (
        "han-sc",
        &["msyh.ttc", "Deng.ttf", "simsun.ttc"],
        &["zh-hans"],
    ),
    ("han-tc", &["msjh.ttc"], &["zh-hant"]),
    (
        "japanese",
        &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"],
        &["ja"],
    ),
    ("hangul", &["malgun.ttf"], &["ko"]),
    (
        "indic",
        &["Nirmala.ttc", "Nirmala.ttf"],
        &[
            "as", "bn", "gu", "hi", "kn", "kok", "ml", "mr", "ne", "or", "pa", "ta", "te",
        ],
    ),
    ("southeast-asian", &["LeelawUI.ttf"], &["km", "lo", "th"]),
    ("ethiopic", &["ebrima.ttf"], &["am"]),
    ("cherokee", &["gadugi.ttf"], &["chr"]),
];

/// macOS's fonts, in /System/Library/Fonts: the specific ones first, then Arial Unicode for
/// every other script the system font lacks.
#[cfg(target_os = "macos")]
const SCRIPT_FONTS: &[(&str, &[&str], &[&str])] = &[
    (
        "han",
        &[
            "PingFang.ttc",
            "Hiragino Sans GB.ttc",
            "STHeiti Light.ttc",
            "Supplemental/Songti.ttc",
        ],
        &["zh-hans", "zh-hant"],
    ),
    ("japanese", &["ヒラギノ角ゴシック W3.ttc"], &["ja"]),
    ("hangul", &["AppleSDGothicNeo.ttc"], &["ko"]),
    ("khmer", &["Supplemental/Khmer Sangam MN.ttf"], &["km"]),
    ("lao", &["Supplemental/Lao Sangam MN.ttf"], &["lo"]),
    ("ethiopic", &["Supplemental/Kefa.ttc", "Kefa.ttc"], &["am"]),
    (
        "cherokee",
        &["Supplemental/Plantagenet Cherokee.ttf"],
        &["chr"],
    ),
    (
        "unicode",
        &["Supplemental/Arial Unicode.ttf"],
        &[
            "ar", "fa", "ur", "ug", "he", "hy", "ka", "as", "bn", "gu", "hi", "kn", "kok", "ml",
            "mr", "ne", "or", "pa", "ta", "te", "th", "ja", "ko", "zh-hans", "zh-hant",
        ],
    ),
];

/// Linux: fontconfig names the font for each language (`fc-match :lang=…`), whatever the
/// distribution installs; these are the languages whose script needs one, as fontconfig names
/// them (one per script is enough for the picker's list of all languages).
#[cfg(not(any(windows, target_os = "macos")))]
const SCRIPT_LANGS: &[(&str, &str)] = &[
    ("ar", "ar"),
    ("fa", "fa"),
    ("ur", "ur"),
    ("ug", "ug"),
    ("he", "he"),
    ("hy", "hy"),
    ("ka", "ka"),
    ("am", "am"),
    ("chr", "chr"),
    ("km", "km"),
    ("lo", "lo"),
    ("th", "th"),
    ("ja", "ja"),
    ("ko", "ko"),
    ("zh-hans", "zh-cn"),
    ("zh-hant", "zh-tw"),
    ("hi", "hi"),
    ("mr", "mr"),
    ("ne", "ne"),
    ("kok", "kok"),
    ("as", "as"),
    ("bn", "bn"),
    ("gu", "gu"),
    ("pa", "pa"),
    ("or", "or"),
    ("ta", "ta"),
    ("te", "te"),
    ("kn", "kn"),
    ("ml", "ml"),
];

/// Marks that neither the interface font nor the script fonts have (✔ ✖ ↩ ⇧ ⌘ ⌥ ⌦, and → on
/// Linux: #185): the system's symbol fonts, last in every family's chain, in every language,
/// each one that is there. macOS keeps ✔ and ✖ in Zapf Dingbats, not in Apple Symbols.
#[cfg(windows)]
const SYMBOL_FONTS: &[&str] = &["seguisym.ttf"];
#[cfg(target_os = "macos")]
const SYMBOL_FONTS: &[&str] = &["Apple Symbols.ttf", "ZapfDingbats.ttf"];
/// Linux: the font fontconfig picks for those marks (glyph_tests lists every one the windows
/// draw; a new one goes here too).
#[cfg(not(any(windows, target_os = "macos")))]
const SYMBOL_PATTERN: &str = ":charset=2024 2192 21a9 21e7 2318 2325 2326 2714 2716";

/// The symbol fonts' bytes, in fallback order ([`SYMBOL_FONTS`], [`SYMBOL_PATTERN`]).
pub(super) fn symbol_fonts() -> Vec<Vec<u8>> {
    #[cfg(any(windows, target_os = "macos"))]
    return SYMBOL_FONTS
        .iter()
        .filter_map(|f| read_font(&font_dir().join(f)))
        .collect();
    #[cfg(not(any(windows, target_os = "macos")))]
    return fc_font(SYMBOL_PATTERN)
        .map(|(_, bytes)| bytes)
        .into_iter()
        .collect();
}

/// The folder the font tables name files in.
#[cfg(any(windows, target_os = "macos"))]
pub(super) fn font_dir() -> std::path::PathBuf {
    #[cfg(windows)]
    return std::env::var_os("WINDIR")
        .map(|w| std::path::PathBuf::from(w).join("Fonts"))
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows\Fonts"));
    #[cfg(target_os = "macos")]
    return std::path::PathBuf::from("/System/Library/Fonts");
}

/// Resolves a font file path in `dir`. On macOS 15+ (Sequoia / Tahoe), `PingFang.ttc` moved out
/// of `/System/Library/Fonts/PingFang.ttc` into `/System/Library/AssetsV2/com_apple_MobileAsset_Font*`.
#[cfg(any(windows, target_os = "macos"))]
pub(super) fn font_path(dir: &std::path::Path, rel: &str) -> std::path::PathBuf {
    let direct = dir.join(rel);
    #[cfg(target_os = "macos")]
    if rel == "PingFang.ttc" && !direct.exists() {
        for base in [
            "/System/Library/AssetsV2/com_apple_MobileAsset_Font8",
            "/System/Library/AssetsV2/com_apple_MobileAsset_Font7",
            "/System/Library/AssetsV2/com_apple_MobileAsset_Font6",
        ] {
            if let Ok(entries) = std::fs::read_dir(base) {
                for entry in entries.flatten() {
                    let p = entry.path().join("AssetData/PingFang.ttc");
                    if p.is_file() {
                        return p;
                    }
                }
            }
        }
    }
    direct
}

/// The interface font: Segoe UI as IDM has it on Windows, the system's own elsewhere.
fn ui_font() -> Option<Vec<u8>> {
    #[cfg(windows)]
    return read_font(&font_dir().join("segoeui.ttf"));
    #[cfg(target_os = "macos")]
    return ["SFNS.ttf", "Helvetica.ttc"]
        .iter()
        .find_map(|f| read_font(&font_dir().join(f)));
    #[cfg(not(any(windows, target_os = "macos")))]
    return fc_font("sans-serif").map(|(_, bytes)| bytes);
}

/// The script fonts for `code` (every language's with `all`): (key, bytes), in fallback order.
fn script_fonts(code: &str, all: bool) -> Vec<(String, Vec<u8>)> {
    if all {
        crate::instant::slow("every script's font read");
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        let dir = font_dir();
        SCRIPT_FONTS
            .iter()
            .filter(|(_, _, langs)| all || langs.contains(&code))
            // The first file there that can be drawn with is used (older systems name some
            // differently).
            .filter_map(|(key, files, _)| {
                let bytes = files.iter().find_map(|f| read_font(&font_path(&dir, f)))?;
                Some(((*key).to_owned(), bytes))
            })
            .collect()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let mut seen = std::collections::HashSet::new();
        SCRIPT_LANGS
            .iter()
            .filter(|(ours, _)| all || *ours == code)
            .map(|(_, fc)| format!(":lang={fc}"))
            // Several languages share a font (Devanagari, the CJK collection): loaded once.
            .filter(|pattern| fc_match(pattern).is_some_and(|f| seen.insert(f)))
            .filter_map(|pattern| {
                let (file, bytes) = fc_font(&pattern)?;
                Some((format!("fc:{}", file.display()), bytes))
            })
            .collect()
    }
}

/// The font file fontconfig picks for `pattern` (one of [`fc_files`]'s).
#[cfg(not(any(windows, target_os = "macos")))]
fn fc_match(pattern: &str) -> Option<std::path::PathBuf> {
    fc_files().get(pattern).cloned()
}

/// The font for `pattern`, its file and bytes: fontconfig's pick, or the next best it knows when
/// that one can't be drawn with ([`super::usable`]).
#[cfg(not(any(windows, target_os = "macos")))]
fn fc_font(pattern: &str) -> Option<(std::path::PathBuf, Vec<u8>)> {
    let file = fc_match(pattern)?;
    if let Some(bytes) = read_font(&file) {
        return Some((file, bytes));
    }
    fc_next_best(pattern)
}

/// How many of fontconfig's answers are looked at for one that can be drawn with.
#[cfg(not(any(windows, target_os = "macos")))]
const NEXT_BEST: usize = 12;

/// The first font that can be drawn with among fontconfig's answers for `pattern`, best first.
#[cfg(not(any(windows, target_os = "macos")))]
pub(super) fn fc_next_best(pattern: &str) -> Option<(std::path::PathBuf, Vec<u8>)> {
    let out = fc_ask(pattern, true).output().ok()?;
    let files = String::from_utf8_lossy(&out.stdout).into_owned();
    files
        .lines()
        .filter(|f| !f.trim().is_empty())
        .take(NEXT_BEST)
        .find_map(|f| {
            let file = std::path::PathBuf::from(f.trim());
            let bytes = read_font(&file)?;
            Some((file, bytes))
        })
}

/// `fc-match` for `pattern`: its best answer, or every one, best first (`all`). Fonts that scale
/// come before any other: a system can prefer a bitmap font for a language, or for everything.
/// So do those in one colour: an emoji's best font is most often one of coloured pictures, which
/// DDM can't draw.
#[cfg(not(any(windows, target_os = "macos")))]
pub(super) fn fc_ask(pattern: &str, all: bool) -> std::process::Command {
    let mut ask = std::process::Command::new("fc-match");
    if all {
        ask.arg("-s");
    }
    ask.args(["-f", "%{file}\n"])
        .arg(format!("{pattern}:scalable=true:color=false"))
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    ask
}

/// Every font file the windows may need, as fontconfig picks it: the interface font
/// (`sans-serif`) and each script's (`:lang=…`). Each answer is an `fc-match` program; asked one
/// after the other on the window's thread, the thirty of them held up DDM's first frame for 2 s
/// on an idle computer and past the freeze report's 8 s on a busy one (#164). So they are asked
/// once, all together (a third of the time), and [`prepare_fonts`] starts that while the window
/// opens; the fonts only wait for what is still running. A font installed while DDM runs is
/// used from its next start.
#[cfg(not(any(windows, target_os = "macos")))]
fn fc_files() -> &'static std::collections::HashMap<String, std::path::PathBuf> {
    use std::process::Stdio;
    static FILES: std::sync::OnceLock<std::collections::HashMap<String, std::path::PathBuf>> =
        std::sync::OnceLock::new();
    FILES.get_or_init(|| {
        let running: Vec<_> = ["sans-serif", SYMBOL_PATTERN]
            .into_iter()
            .map(str::to_owned)
            .chain(SCRIPT_LANGS.iter().map(|(_, fc)| format!(":lang={fc}")))
            .filter_map(|pattern| {
                let child = fc_ask(&pattern, false)
                    .stdout(Stdio::piped())
                    .spawn()
                    .ok()?;
                Some((pattern, child))
            })
            .collect();
        running
            .into_iter()
            .filter_map(|(pattern, child)| {
                let out = child.wait_with_output().ok()?;
                let file = String::from_utf8(out.stdout).ok()?;
                let file = file.trim();
                (out.status.success() && !file.is_empty()).then(|| (pattern, file.into()))
            })
            .collect()
    })
}

/// Start looking up the system's fonts while the window opens (Linux: [`fc_files`]); Windows and
/// macOS read theirs from known files, quickly, when the fonts load.
pub fn prepare_fonts() {
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = std::thread::Builder::new().name("fonts".into()).spawn(|| {
        fc_files();
    });
}

/// The script fonts loaded now: the interface language's, or all of them.
static LOADED: std::sync::Mutex<Option<(String, bool)>> = std::sync::Mutex::new(None);

/// Load the fonts the interface language needs (after it changed).
pub fn language_fonts(ctx: &egui::Context) {
    let all = LOADED.lock().unwrap().as_ref().is_some_and(|l| l.1);
    load_fonts(ctx, all);
}

/// Every script's font as read beside the window: asked, or read and waiting to be used.
enum Reading {
    Asked,
    Read(Vec<(String, Vec<u8>)>),
}

/// The script fonts [`all_scripts`] is reading. Their files are 75 MB on Windows: read on the
/// window's thread, the language window waited 50 ms for them each time it opened (2.3, item 21).
static READING: std::sync::Mutex<Option<Reading>> = std::sync::Mutex::new(None);

/// Load every script font, for a list of all languages by their own names, until
/// [`interface_fonts`] lets them go. They are read on their own thread: true once they draw
/// (until then only the names [`interface_draws`] can be drawn).
pub fn all_scripts(ctx: &egui::Context) -> bool {
    if LOADED.lock().unwrap().as_ref().is_some_and(|l| l.1) {
        return true;
    }
    let mut reading = READING.lock().unwrap();
    match reading.take() {
        // Loaded now, drawn with from the next pass (egui changes fonts between passes).
        Some(Reading::Read(read)) => {
            drop(reading);
            load(ctx, true, Some(read));
            ctx.request_repaint();
            false
        }
        Some(Reading::Asked) => {
            *reading = Some(Reading::Asked);
            false
        }
        None => {
            *reading = Some(Reading::Asked);
            let done = ctx.clone();
            let started = std::thread::Builder::new()
                .name("ddm-fonts".into())
                .spawn(move || {
                    // At the window's own priority: someone waits for these names.
                    let read = script_fonts("", true);
                    let mut reading = READING.lock().unwrap();
                    // Let go of meanwhile (the window closed): not kept.
                    if matches!(*reading, Some(Reading::Asked)) {
                        *reading = Some(Reading::Read(read));
                        done.request_repaint();
                    }
                });
            if started.is_err() {
                *reading = None;
                drop(reading);
                load(ctx, true, None);
                ctx.request_repaint();
            }
            false
        }
    }
}

/// Whether the interface language's fonts draw language `code`'s own name: it needs no script
/// font, or only those the interface language has (the others wait for [`all_scripts`]).
pub fn interface_draws(code: &str) -> bool {
    let have = LOADED
        .lock()
        .unwrap()
        .as_ref()
        .map(|(now, _)| needs_script(now, false))
        .unwrap_or_default();
    needs_script(code, false).iter().all(|k| have.contains(k))
}

/// Back to the interface language's script fonts only, once no list of every language shows
/// (#72: CJK fonts alone are 13–20 MB each; the language picker had kept them all loaded).
pub fn interface_fonts(ctx: &egui::Context) {
    // A read still running is let go of.
    *READING.lock().unwrap() = None;
    load_fonts(ctx, false);
}

/// The script fonts language `code` needs (every script's with `all`), by key.
fn needs_script(code: &str, all: bool) -> Vec<&'static str> {
    #[cfg(any(windows, target_os = "macos"))]
    return SCRIPT_FONTS
        .iter()
        .filter(|(_, _, langs)| all || langs.contains(&code))
        .map(|(key, ..)| *key)
        .collect();
    #[cfg(not(any(windows, target_os = "macos")))]
    return SCRIPT_LANGS
        .iter()
        .filter(|(ours, _)| all || *ours == code)
        .map(|(ours, _)| *ours)
        .collect();
}

pub(super) fn load_fonts(ctx: &egui::Context, all: bool) {
    load(ctx, all, None);
}

/// [`load_fonts`], with the script fonts already `read` (every script's, by [`all_scripts`]).
fn load(ctx: &egui::Context, all: bool, read: Option<Vec<(String, Vec<u8>)>>) {
    #[cfg(windows)]
    classic_text(ctx);
    let code = crate::i18n::code().to_owned();
    let mut loaded = LOADED.lock().unwrap();
    // Only the script fonts depend on the language: rebuild when that set changes.
    if let Some((old, old_all)) = loaded.as_ref()
        && *old_all == all
        && needs_script(old, all) == needs_script(&code, all)
    {
        *loaded = Some((code, all));
        return;
    }
    fonts(ctx, &code, all, read);
    *loaded = Some((code, all));
}

/// IDM draws with Segoe UI 9 pt (12 px at 100 %): the system's own copy, nothing bundled
/// (elsewhere the system's interface font, [`ui_font`]; else egui's default font). Every family
/// falls back to it (Tahoma has no Armenian or Georgian), then to the script fonts for `code`
/// (all with `all`), unless they were `read` already.
pub(super) fn fonts(
    ctx: &egui::Context,
    code: &str,
    all: bool,
    read: Option<Vec<(String, Vec<u8>)>>,
) {
    let mut defs = egui::FontDefinitions::default();
    let ui = ui_font();
    if let Some(bytes) = &ui {
        defs.font_data.insert(
            "segoe-ui".into(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes.clone())),
        );
        for fam in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            defs.families
                .entry(fam)
                .or_default()
                .insert(0, "segoe-ui".into());
        }
    }
    #[cfg(windows)]
    crate::winui::install_fonts(&mut defs, Some(&font_dir()));
    #[cfg(not(windows))]
    crate::winui::install_fonts(&mut defs, None);
    // A fallback's glyphs sit on the baseline of the family's first font (Japanese next to
    // Latin digits, Georgian in a Tahoma line), not centred in its row.
    let on_baseline = |bytes: Vec<u8>| {
        let mut tweak = egui::FontTweak::default();
        tweak.set_baseline_fallback(true);
        let index = regular_face(&bytes);
        let mut font = egui::FontData::from_owned(bytes).tweak(tweak);
        font.index = index;
        std::sync::Arc::new(font)
    };
    let mut fallbacks: Vec<String> = Vec::new();
    if let Some(bytes) = ui {
        defs.font_data
            .insert("segoe-ui-fallback".into(), on_baseline(bytes));
        fallbacks.push("segoe-ui-fallback".into());
    }
    for (key, bytes) in read.unwrap_or_else(|| script_fonts(code, all)) {
        defs.font_data.insert(key.clone(), on_baseline(bytes));
        fallbacks.push(key);
    }
    for (k, bytes) in symbol_fonts().into_iter().enumerate() {
        let key = format!("symbols-{k}");
        defs.font_data.insert(key.clone(), on_baseline(bytes));
        fallbacks.push(key);
    }
    for list in defs.families.values_mut() {
        for f in &fallbacks {
            // Segoe UI already leads the two built-in families (as itself, not a fallback).
            if f == "segoe-ui-fallback" && list.first().is_some_and(|l| l == "segoe-ui") {
                continue;
            }
            if !list.contains(f) {
                list.push(f.clone());
            }
        }
    }
    #[cfg(windows)]
    sharp_text(&mut defs);
    ctx.set_fonts(defs);
    text_styles(ctx);
}

/// Latin, Greek and Cyrillic text drawn the way Windows' classic controls draw it (#262, #323,
/// #334), by DirectWrite ([`crate::win32::text_rasterizer`]): the fonts' shapes and, with them,
/// whole-pixel widths, so a letter's width and the place it is drawn for finally agree. That
/// disagreement is what glued some letters together and pushed others apart. Set again when the
/// interface's direction changes: a right-to-left line needs its brackets mirrored by the shaper.
#[cfg(windows)]
fn classic_text(ctx: &egui::Context) {
    use std::sync::atomic::{AtomicI8, Ordering};
    static DRAWN: AtomicI8 = AtomicI8::new(-1);
    let rtl = crate::i18n::rtl();
    let smooth = SMOOTH_TEXT.load(Ordering::Relaxed);
    let now = i8::from(rtl) | (i8::from(smooth) << 1);
    if DRAWN.swap(now, Ordering::Relaxed) != now {
        ctx.set_glyph_rasterizers(
            crate::win32::text_rasterizer(font_dir(), rtl, smooth)
                .into_iter()
                .collect(),
        );
    }
}

/// View → Text: smooth (DirectWrite's natural look) or classic (hinted whole-pixel text, as
/// Windows' old controls, the default). Only Windows has the choice: elsewhere egui draws the text.
static SMOOTH_TEXT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The setting's value, before the first frame (it is read at start).
pub fn init_smooth_text(on: bool) {
    SMOOTH_TEXT.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Draw the text smooth (`true`) or classic from now on, in every window. Windows only: View →
/// Text exists only there, where DirectWrite draws the text; elsewhere egui draws it.
#[cfg(windows)]
pub fn set_smooth_text(ctx: &egui::Context, on: bool) {
    init_smooth_text(on);
    classic_text(ctx);
}

/// The text [`classic_text`] leaves to egui (Arabic, Hebrew, Indic, Thai, CJK; marks clustered
/// with their letter), fitted to whole pixels (#262) with hinting for egui's anti-aliased output.
/// Mono hinting targets black-and-white bitmaps: at small sizes it can distort curves and make
/// diagonals jagged. Smooth hinting keeps those outlines suited to coverage rendering, while
/// allowing horizontal grid-fitting so upright strokes stay sharp. Keep whole-pixel glyph origins
/// and the shaper's advances, so this changes neither layout nor the interface size. Linux and
/// macOS keep egui's defaults.
#[cfg(windows)]
fn sharp_text(defs: &mut egui::FontDefinitions) {
    for data in defs.font_data.values_mut() {
        let data = std::sync::Arc::make_mut(data);
        data.tweak.hinting_target =
            egui::epaint::text::HintingTarget::Smooth(egui::epaint::text::SmoothHinting {
                light: false,
                symmetric_rendering: false,
                preserve_linear_metrics: false,
            });
        data.tweak.subpixel_binning = Some(false);
    }
}
