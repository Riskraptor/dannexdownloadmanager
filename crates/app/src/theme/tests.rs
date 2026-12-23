use super::*;

/// A font file that can't be drawn with (a bitmap font a Linux system prefers, a copy that
/// stopped halfway) is passed over for the next: given to egui, it ended DDM as it started.
#[test]
fn a_font_that_cannot_be_drawn_with_is_passed_over() {
    let dir = tempfile::tempdir().unwrap();
    let defaults = egui::FontDefinitions::default();
    let whole = defaults.font_data["Ubuntu-Light"].bytes().to_vec();
    let file = |name: &str, bytes: &[u8]| {
        let p = dir.path().join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    };
    let bad = [
        // A bitmap font (PCF), and the same one compressed.
        file("a.pcf", b"\x01fcp\x08\0\0\0\x01\0\0\0"),
        file("a.pcf.gz", b"\x1f\x8b\x08\0\0\0\0\0\0\x03"),
        file("cut.ttf", &whole[..whole.len() / 2]),
        file("empty.ttf", b""),
    ];
    for f in &bad {
        assert_eq!(read_font(f), None, "{}", f.display());
    }
    // Coloured pictures and no outlines, as Linux' emoji font: its letters would be drawn as
    // nothing. (The same font, its outlines' table under the pictures' name.)
    let mut pictures = whole.clone();
    let tables = usize::from(u16::from_be_bytes([whole[4], whole[5]]));
    let mut records: Vec<[u8; 16]> = whole[12..12 + 16 * tables]
        .chunks_exact(16)
        .map(|r| r.try_into().unwrap())
        .collect();
    let outlines = records.iter_mut().find(|r| r[..4] == *b"glyf").unwrap();
    outlines[..4].copy_from_slice(b"CBDT");
    records.sort();
    pictures[12..12 + 16 * tables].copy_from_slice(&records.concat());
    assert_eq!(read_font(&file("pictures.ttf", &pictures)), None);
    let good = file("whole.ttf", &whole);
    let picked = bad.iter().chain([&good]).find_map(|f| read_font(f));
    assert_eq!(picked.as_deref(), Some(&whole[..]));
}

mod mode_tests {
    use super::{wanted, window_look};

    /// macOS: a window with a look of its own hides the system's, which is read through it.
    #[test]
    fn a_window_that_tells_the_systems_look_is_given_none() {
        for dark in [false, true] {
            assert_eq!(window_look(dark, true), egui::SystemTheme::SystemDefault);
        }
        assert_eq!(window_look(true, false), egui::SystemTheme::Dark);
        assert_eq!(window_look(false, false), egui::SystemTheme::Light);
    }

    /// #60: Always dark wins whatever the system says; otherwise Dark Mode support follows it.
    #[test]
    fn always_dark_wins_else_the_system_decides() {
        for system in [false, true] {
            for support in [false, true] {
                assert!(wanted(support, true, system), "always dark");
            }
            assert_eq!(wanted(true, false, system), system, "following the system");
            assert!(!wanted(false, false, system), "support off: light");
        }
    }
}

/// Every mark a window draws (punctuation, arrows, ✔, quotation marks…: what isn't a letter or a
/// digit) has a glyph in every language's font chain, so none comes out as an empty box (#185:
/// "✔ Connected" in the browser offer window; "→" on Linux).
mod glyph_tests {

    /// #405: a script the interface language doesn't use: Bangla in a file name, Japanese in a
    /// playlist, under an English interface. Before: nothing loaded it, so boxes.
    #[cfg(windows)]
    #[test]
    fn text_in_other_scripts_gets_its_font_on_demand() {
        use egui::epaint::text::{Fonts, TextOptions};
        use egui::{FontFamily, FontId};
        let mut fonts = Fonts::new(TextOptions::default(), egui::FontDefinitions::default())
            .with_font_providers(vec![std::sync::Arc::new(super::ScriptFallback::new(
                &egui::Context::default(),
            ))]);
        let id = FontId::new(13.0, FontFamily::Proportional);
        for text in [
            "\u{09AC}\u{09BE}\u{0982}\u{09B2}\u{09BE}", // Bangla
            "\u{65E5}\u{672C}\u{8A9E}\u{306E}\u{30BF}\u{30A4}\u{30C8}\u{30EB}", // Japanese
            "\u{D55C}\u{AD6D}\u{C5B4}",                 // Korean
            "\u{0E44}\u{0E17}\u{0E22}",                 // Thai
            "\u{4E2D}\u{6587}",                         // Chinese
        ] {
            assert!(fonts.has_glyphs(&id, text), "no font for {text}");
        }
    }

    /// Emoji newer than egui's font and Segoe UI Symbol, in a file's name: boxes before. They
    /// have outlines in Windows' emoji font, which is read for them and for nothing older.
    #[cfg(windows)]
    #[test]
    fn newer_emoji_get_the_systems_font_when_one_is_drawn() {
        use egui::epaint::text::{Fonts, TextOptions};
        use egui::{FontFamily, FontId};
        let mut defs = egui::FontDefinitions::default();
        for (k, bytes) in super::symbol_fonts().into_iter().enumerate() {
            let key = format!("symbols-{k}");
            let font = std::sync::Arc::new(egui::FontData::from_owned(bytes));
            defs.font_data.insert(key.clone(), font);
            for list in defs.families.values_mut() {
                list.push(key.clone());
            }
        }
        let id = FontId::new(13.0, FontFamily::Proportional);
        // Exploding head, smiling face with hearts, yarn, ringed planet: 2017 to 2019, in
        // every Windows 10 and 11 there is now.
        let newer = "\u{1F92F}\u{1F970}\u{1F9F6}\u{1FA90}";
        // Grinning face, rocket, heart, scissors.
        let older = "\u{1F600}\u{1F680}\u{2764}\u{2702}";
        let mut without = Fonts::new(TextOptions::default(), defs.clone());
        assert!(without.has_glyphs(&id, older), "no font is asked for these");
        for c in newer.chars() {
            assert!(!without.has_glyph(&id, c), "{c:?} was a box");
        }
        let mut fonts = Fonts::new(TextOptions::default(), defs).with_font_providers(vec![
            std::sync::Arc::new(super::ScriptFallback::new(&egui::Context::default())),
        ]);
        assert!(fonts.has_glyphs(&id, newer));
        for c in newer.chars() {
            let font = super::fallback_entry(super::FALLBACK_FONTS, c).unwrap();
            assert_eq!(font.files, ["seguiemj.ttf"], "{c:?}");
        }
    }

    /// Names in the Arabic script (a Persian file name, #533), Hebrew and Armenian, under an
    /// English interface on macOS: its system font has none of them, so the fallback must name a
    /// font for every letter. Before, macOS's list started at Devanagari, and they were boxes.
    /// Checked on every system (the table is data); the font itself in the macOS test below.
    const OTHER_SCRIPTS: [&str; 5] = [
        "\u{0641}\u{0627}\u{06CC}\u{0644} \u{067E}\u{0698}\u{0648}\u{0647}\u{0634}\u{06CC} \u{06F1}\u{06F4}\u{06F0}\u{06F3}", // Persian, with Persian digits
        "\u{06AF}\u{0632}\u{0627}\u{0631}\u{0634} \u{0686}\u{06A9}", // Persian
        "\u{0645}\u{0644}\u{0641}",                                  // Arabic
        "\u{05E7}\u{05D5}\u{05D1}\u{05E5}",                          // Hebrew
        "\u{0586}\u{0561}\u{0575}\u{056C}",                          // Armenian
    ];

    #[test]
    fn macos_names_a_font_for_the_arabic_script() {
        for text in OTHER_SCRIPTS {
            for c in text.chars().filter(|c| !c.is_whitespace()) {
                let font = super::fallback_entry(super::MACOS_FALLBACK_FONTS, c)
                    .unwrap_or_else(|| panic!("no macOS font for U+{:04X} in {text}", c as u32));
                // The file macOS ships (/System/Library/Fonts/Supplemental), which an Arabic or
                // Persian interface already loads.
                assert!(
                    font.files.contains(&"Supplemental/Arial Unicode.ttf"),
                    "U+{:04X}: {:?}",
                    c as u32,
                    font.files
                );
            }
        }
    }

    /// Sinhala, which Arial Unicode hasn't got: named before it.
    #[test]
    fn macos_names_a_font_for_sinhala() {
        let font = super::fallback_entry(super::MACOS_FALLBACK_FONTS, '\u{0DC3}')
            .expect("a font for Sinhala");
        assert!(font.files.iter().all(|f| f.contains("Sinhala")));
    }

    /// The same names drawn with macOS's own fonts: the fallback finds a file that is there and
    /// has the letters.
    #[cfg(target_os = "macos")]
    #[test]
    fn persian_names_get_a_font_on_macos() {
        use egui::epaint::text::{Fonts, TextOptions};
        use egui::{FontFamily, FontId};
        let mut fonts = Fonts::new(TextOptions::default(), egui::FontDefinitions::default())
            .with_font_providers(vec![std::sync::Arc::new(super::ScriptFallback::new(
                &egui::Context::default(),
            ))]);
        let id = FontId::new(13.0, FontFamily::Proportional);
        for text in OTHER_SCRIPTS {
            assert!(fonts.has_glyphs(&id, text), "no font for {text}");
        }
    }

    /// Names in rarer scripts drawn with Windows' own fonts. The fonts are part of every Windows
    /// 10 and 11; one a person took out is passed over.
    #[cfg(windows)]
    #[test]
    fn names_in_rarer_scripts_get_a_font_on_windows() {
        use egui::epaint::text::{Fonts, TextOptions};
        use egui::{FontFamily, FontId};
        let mut fonts = Fonts::new(TextOptions::default(), egui::FontDefinitions::default())
            .with_font_providers(vec![std::sync::Arc::new(super::ScriptFallback::new(
                &egui::Context::default(),
            ))]);
        let id = FontId::new(13.0, FontFamily::Proportional);
        for (script, text) in [
            ("Thaana", "\u{078B}\u{07A8}\u{0788}\u{07AC}\u{0780}\u{07A8}"),
            ("N'Ko", "\u{07D2}\u{07DE}\u{07CF}"),
            ("Tifinagh", "\u{2D5C}\u{2D30}\u{2D4E}\u{2D30}"),
            ("Vai", "\u{A559}\u{A524}"),
            (
                "Canadian syllabics",
                "\u{1403}\u{14C4}\u{1483}\u{144E}\u{1450}\u{1466}",
            ),
            ("Yi", "\u{A188}\u{A320}"),
            ("Mongolian", "\u{182E}\u{1823}\u{1829}"),
            ("Tai Le", "\u{1956}\u{196D}"),
            ("New Tai Lue", "\u{1985}\u{19B8}"),
            ("Phags-pa", "\u{A84F}\u{A861}"),
            ("Javanese", "\u{A997}\u{A9AE}"),
            ("Buginese", "\u{1A05}\u{1A14}"),
            ("Meetei Mayek", "\u{ABC3}\u{ABE4}"),
            ("Syriac", "\u{0723}\u{0718}\u{072A}"),
        ] {
            let c = text.chars().next().unwrap();
            let font = super::fallback_entry(super::FALLBACK_FONTS, c).expect(script);
            let dir = super::font_dir();
            if !font
                .files
                .iter()
                .any(|f| super::font_path(&dir, f).is_file())
            {
                continue;
            }
            assert!(fonts.has_glyphs(&id, text), "no font for {script}");
        }
    }
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;
    use unicode_segmentation::UnicodeSegmentation;

    const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

    /// Drawn as nothing on purpose: bidi controls and isolates, joiners, the soft hyphen, the
    /// BOM (craft-i18n's isolates around data, the translations' own marks).
    fn invisible(c: char) -> bool {
        matches!(c, '\u{00ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{fe00}'..='\u{fe0f}')
    }

    /// The marks in `text`: each grapheme's first character that is neither a letter, a digit,
    /// a space nor invisible (a grapheme's other characters are its accents and joiners).
    fn marks(text: &str, out: &mut BTreeSet<char>) {
        for g in text.graphemes(true) {
            if let Some(c) = g.chars().next()
                && !c.is_alphanumeric()
                && !c.is_whitespace()
                && !c.is_control()
                && !invisible(c)
            {
                out.insert(c);
            }
        }
    }

    /// A catalog's texts: the translations (and the English sources, which a missing row shows).
    fn catalog(code: &str) -> String {
        let file = Path::new(ROOT).join("i18n").join(format!("{code}.tsv"));
        let text = std::fs::read_to_string(&file).unwrap();
        text.lines()
            .filter(|l| !l.starts_with('#') && !l.starts_with('@'))
            .flat_map(|l| l.split('\t').skip(1))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The marks the code draws itself, beside the catalogs' ("\u{2714} {}", "→"): every
    /// string literal in the app's sources, escapes read.
    fn literals() -> BTreeSet<char> {
        let mut out = BTreeSet::new();
        let dir = Path::new(ROOT).join("crates/app/src");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let src = std::fs::read_to_string(&path).unwrap();
            // The tests' own data (other scripts, emoji in file names) is not drawn.
            let src = src.split("#[cfg(test)]").next().unwrap_or_default();
            for lit in src.split('"').skip(1).step_by(2) {
                let mut s = String::new();
                let mut rest = lit;
                while let Some(at) = rest.find("\\u{") {
                    s.push_str(&rest[..at]);
                    let end = rest[at..].find('}').map_or(rest.len(), |e| at + e);
                    if let Some(c) = u32::from_str_radix(&rest[at + 3..end], 16)
                        .ok()
                        .and_then(char::from_u32)
                    {
                        s.push(c);
                    }
                    rest = &rest[(end + 1).min(rest.len())..];
                }
                s.push_str(rest);
                // Only what isn't plain ASCII: every font has that.
                let mut found = BTreeSet::new();
                marks(&s, &mut found);
                out.extend(found.into_iter().filter(|c| !c.is_ascii()));
            }
        }
        out
    }

    fn languages() -> Vec<String> {
        let file = Path::new(ROOT).join("i18n/languages.tsv");
        std::fs::read_to_string(file)
            .unwrap()
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| l.split('\t').next().map(str::to_owned))
            .collect()
    }

    #[test]
    fn every_language_draws_its_marks() {
        let code_marks = literals();
        let families = [
            egui::FontFamily::Name("tahoma".into()),
            egui::FontFamily::Name("tahoma-bold".into()),
            egui::FontFamily::Proportional,
        ];
        let mut missing: BTreeMap<String, BTreeSet<char>> = BTreeMap::new();
        let mut skipped = Vec::new();
        for code in languages() {
            let text = catalog(&code);
            let mut needed = code_marks.clone();
            marks(&text, &mut needed);
            let ctx = egui::Context::default();
            super::fonts(&ctx, &code, false, None);
            let mut out = ctx.run_ui(Default::default(), |_| {});
            out.textures_delta.clear();
            // A computer without the language's script font draws none of it (a CI image without
            // CJK fonts): nothing to check there.
            let letters: Vec<char> = text
                .chars()
                .filter(|c| c.is_alphabetic() && !c.is_ascii())
                .take(200)
                .collect();
            let has_script = ctx.fonts_mut(|f| {
                let id = egui::FontId::new(11.0, families[0].clone());
                letters.is_empty()
                    || letters.iter().filter(|c| f.has_glyph(&id, **c)).count() * 10
                        >= letters.len() * 9
            });
            if !has_script {
                skipped.push(code);
                continue;
            }
            for family in &families {
                let id = egui::FontId::new(11.0, family.clone());
                let lacks: Vec<char> = ctx.fonts_mut(|f| {
                    needed
                        .iter()
                        .copied()
                        .filter(|c| !f.has_glyph(&id, *c))
                        .collect()
                });
                // Linux: a mark the loaded fonts lack comes from the system's other fonts when
                // it is drawn (fontconfig, `fallback_font`); a computer without one (a CI image
                // without Urdu's own fonts) has nothing to check, as for a script above. The
                // fonts Windows and macOS load are fixed: there it must be in them.
                if !lacks.is_empty() && cfg!(not(any(windows, target_os = "macos"))) {
                    eprintln!("{code} ({family:?}): left to the system's fonts: {lacks:?}");
                } else if !lacks.is_empty() {
                    missing
                        .entry(format!("{code} ({family:?})"))
                        .or_default()
                        .extend(lacks);
                }
            }
        }
        if !skipped.is_empty() {
            eprintln!(
                "no font for these languages' script on this computer, not checked: {skipped:?}"
            );
        }
        let report: Vec<String> = missing
            .iter()
            .map(|(k, v)| {
                format!(
                    "{k}: {}",
                    v.iter()
                        .map(|c| format!("{c} U+{:04X}", *c as u32))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
            .collect();
        assert!(
            report.is_empty(),
            "marks without a glyph:\n{}",
            report.join("\n")
        );
    }
}

/// The language window's fonts of every script (75 MB on Windows) are read beside the window,
/// never in its pass: it waited 50 ms for them each time it opened (2.3, item 21). They come
/// in a moment, drawn with from the pass after they are loaded.
#[test]
fn every_scripts_font_is_read_beside_the_window() {
    let ctx = egui::Context::default();
    let slow = crate::instant::slow_work_in(|| {
        all_scripts(&ctx);
    });
    assert!(slow.is_empty(), "read in the window's pass: {slow:?}");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let mut ready = false;
    while !ready && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(20));
        ready = all_scripts(&ctx);
    }
    assert!(ready, "every script's font never came");
    interface_fonts(&ctx);
}
