use super::*;

#[test]
fn every_need_has_one_id_and_metro_has_them_all() {
    let mut ids: Vec<&str> = NEEDS.iter().map(|(n, _)| *n).collect();
    ids.sort_unstable();
    let n = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), n);
    let metro = set("metro").unwrap();
    for (need, _) in NEEDS {
        assert!(metro.has(need), "metro lacks {need}");
        let (_, f) = metro.file(need, 16.0).unwrap();
        // One colour, to be tinted: Fluent's drawings recoloured white, DDM's own pictures
        // made white where they are grey.
        assert!(f.mono, "{need}");
        if f.png {
            assert_white(&f.bytes, need);
            continue;
        }
        let text = std::str::from_utf8(&f.bytes).unwrap();
        assert!(!text.contains("#212121"), "{need} keeps Fluent's ink");
    }
    // DDM's own Hide to the notification area, where Fluent has none of that meaning: a
    // picture at every size; its torrent icons are drawings at Fluent's weight.
    for px in [16.0, 24.0, 32.0, 48.0] {
        assert!(metro.file("ui-to-tray", px).unwrap().1.png, "{px}");
        assert!(!metro.file("tb-add-torrent", px).unwrap().1.png, "{px}");
    }
}

/// A one-colour picture as the set holds it: its greys white, so the ink tints them.
fn assert_white(png: &[u8], need: &str) {
    let img = image::load_from_memory(png).unwrap().to_rgba8();
    assert!(img.pixels().any(|p| p.0[3] > 0), "{need}: empty");
    for p in img.pixels().filter(|p| p.0[3] > 0) {
        let [r, g, b, _] = p.0;
        let grey = r.max(g).max(b) - r.min(g).min(b) <= 24;
        assert!(!grey || [r, g, b] == [255, 255, 255], "{need}: {:?}", p.0);
    }
}

/// `<need>-symbolic.png` is a one-colour picture: its greys made white (their transparency
/// kept) to take the ink, its colours kept, as the SVGs' are.
#[test]
fn a_one_colour_picture_is_made_white() {
    let mut img = image::RgbaImage::new(2, 1);
    img.put_pixel(0, 0, image::Rgba([0x24, 0x24, 0x24, 200]));
    img.put_pixel(1, 0, image::Rgba([0xda, 0x44, 0x53, 255]));
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let out = image::load_from_memory(&whitened(&png)).unwrap().to_rgba8();
    assert_eq!(out.get_pixel(0, 0).0, [255, 255, 255, 200]);
    assert_eq!(out.get_pixel(1, 0).0, [0xda, 0x44, 0x53, 255]);
    let set = Set::from_files([(16, "tb-stop-symbolic.png", Arc::from(png))], false);
    let f = set.file("tb-stop", 16.0).unwrap().1;
    assert!(f.mono && f.png);
    // Not a PNG: kept as it is (and drawn as nothing, as any broken file).
    assert_eq!(&whitened(b"nope")[..], b"nope");
}

/// Luna, Aero and Aqua have a colour picture for every need, at 16, 24, 32 and 48 pixels, but
/// the title bar's four, which their title bars draw themselves; Hide to the notification area
/// is a picture.
#[test]
fn era_sets_have_every_picture_but_the_title_bars_glyphs() {
    for name in ["luna", "aero", "aqua"] {
        let set = set(name).unwrap();
        for (need, _) in NEEDS {
            let bar = matches!(
                *need,
                "ui-minimize" | "ui-maximize" | "ui-restore" | "ui-close"
            );
            for px in SIZES {
                let f = set.files.get(&((*need).to_owned(), px));
                assert_eq!(f.is_none(), bar, "{name} {need} {px}");
                let Some(f) = f else { continue };
                assert!(f.png && !f.mono, "{name} {need} {px}");
                let img = image::load_from_memory(&f.bytes).unwrap();
                assert_eq!((img.width(), img.height()), (px, px), "{name} {need}");
            }
        }
        // Each picture up to a pixel over its size on screen, the next one above.
        for (px, size) in [(16.0, 16), (17.0, 16), (18.0, 24), (26.0, 32), (34.0, 32)] {
            assert_eq!(set.file("tb-resume", px).unwrap().0, size, "{name} {px}");
        }
        assert_eq!(set.file("tb-resume", 40.0).unwrap().0, 48);
        assert_eq!(set.file("tb-resume", 96.0).unwrap().0, 48);
        assert!(set.file("ui-close", 16.0).is_none());
    }
}

/// Every file in a built-in set's folders is named for a need DDM asks for, and is in the
/// program (the lists above match the folders).
#[test]
fn every_built_in_icon_file_is_a_need_and_carried() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/themes");
    for name in ["metro", "adwaita", "breeze", "luna", "aero", "aqua"] {
        let carried = set(name).unwrap();
        let mut n = 0;
        for px in SIZES {
            let folder = dir.join(name).join("icons").join(px.to_string());
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            for entry in entries {
                let file = entry.unwrap().file_name().into_string().unwrap();
                let stem = file.rsplit_once('.').unwrap().0;
                let need = stem.strip_suffix("-symbolic").unwrap_or(stem);
                assert!(
                    NEEDS.iter().any(|(id, _)| *id == need),
                    "{name}/{px}/{file}: no such need"
                );
                assert!(
                    carried.files.contains_key(&(need.to_owned(), px)),
                    "{name}/{px}/{file} isn't in the program"
                );
                n += 1;
            }
        }
        assert_eq!(n, carried.files.len(), "{name}: one file per need and size");
    }
}

/// Every built-in set carries the sizes the loader asks for up to a screen at 300 %: a need
/// whose largest file is a picture has it at 48 pixels and at every size between (a
/// drawing's largest scales cleanly), so no picture is stretched.
#[test]
fn pictures_come_in_every_size_the_loader_asks_for() {
    for name in ["metro", "adwaita", "breeze", "luna", "aero", "aqua"] {
        let set = set(name).unwrap();
        for (need, _) in NEEDS {
            let sizes: Vec<u32> = SIZES
                .into_iter()
                .filter(|s| set.files.contains_key(&((*need).to_owned(), *s)))
                .collect();
            let Some(&largest) = sizes.last() else {
                continue;
            };
            let f = &set.files[&((*need).to_owned(), largest)];
            if !f.png {
                continue;
            }
            let from = sizes[0];
            let want: Vec<u32> = SIZES.into_iter().filter(|s| *s >= from).collect();
            assert_eq!(
                sizes, want,
                "{name} {need}: a picture at every size up to 48"
            );
            // At 100 %, 150 %, 200 % and 300 % (16-point icons), its own size, never one
            // stretched.
            for (px, size) in [(16.0, 16), (24.0, 24), (32.0, 32), (48.0, 48)] {
                if px as u32 >= from {
                    assert_eq!(set.file(need, px).unwrap().0, size, "{name} {need} {px}");
                }
            }
        }
    }
}

/// Adwaita has every need at both sizes: colour pictures at 16 pixels and drawings above,
/// its one-colour (symbolic) icons made white to be tinted, the others keeping their colours.
#[test]
fn adwaita_mixes_pictures_and_symbolic_icons() {
    let adw = set("adwaita").unwrap();
    for (need, _) in NEEDS {
        for px in [16u32, 24] {
            let f = adw.files.get(&((*need).to_owned(), px));
            assert!(f.is_some(), "adwaita lacks {need} at {px}");
            let f = f.unwrap();
            if f.png {
                assert!(f.bytes.starts_with(b"\x89PNG"), "{need} {px}");
                // DDM's own Hide to the notification area: one colour, as GNOME's toolbar.
                assert_eq!(f.mono, *need == "ui-to-tray", "{need} {px}");
                if f.mono {
                    assert_white(&f.bytes, need);
                }
                continue;
            }
            let text = std::str::from_utf8(&f.bytes).unwrap();
            assert!(text.contains("<svg"), "{need} {px}");
            if f.mono {
                let inked = inked(&f.bytes, "#123456");
                let text = std::str::from_utf8(&inked).unwrap();
                assert!(!text.contains("#2e3436"), "{need} {px} keeps GNOME's ink");
                assert!(text.contains("#123456"), "{need} {px}");
            }
        }
    }
    let (_, f) = adw.file("tb-resume", 16.0).unwrap();
    assert!(f.mono);
    let (_, f) = adw.file("cat-music", 16.0).unwrap();
    assert!(f.png && !f.mono);
    // A 16-pixel picture at 16 pixels; at 32 (twice the size), the drawing.
    let (_, f) = adw.file("cat-music", 32.0).unwrap();
    assert!(!f.png && !f.mono);
    // The scale between: at 18 pixels the drawing too, sharper than the picture stretched.
    assert!(!adw.file("ft-audio", 18.0).unwrap().1.png);
    // Our own PDF and torrent file keep their colours.
    assert!(!adw.file("ft-pdf", 16.0).unwrap().1.mono);
    assert!(!adw.file("ft-torrent", 32.0).unwrap().1.mono);
}

/// Breeze has every need: KDE's one-colour icons (ColorScheme-Text) take the ink and keep
/// their highlight and warning colours; its colour icons and our PDF keep theirs.
#[test]
fn breeze_has_every_need_and_keeps_its_colours() {
    let set = set("breeze").unwrap();
    for (need, _) in NEEDS {
        assert!(set.has(need), "breeze lacks {need}");
        for px in [16.0, 32.0] {
            let (_, f) = set.file(need, px).unwrap();
            // DDM's own: the PDF in colour, Hide to the notification area in one colour.
            if f.png {
                assert!(matches!(*need, "ft-pdf" | "ui-to-tray"), "{need}");
                assert_eq!(f.mono, *need == "ui-to-tray", "{need}");
                continue;
            }
            let text = std::str::from_utf8(&f.bytes).unwrap();
            assert!(text.contains("<svg"), "{need}");
            assert_eq!(f.mono, text.contains("ColorScheme-Text"), "{need} {px}");
            if f.mono {
                let inked = inked(&f.bytes, "#123456");
                let text = std::str::from_utf8(&inked).unwrap();
                assert!(!text.contains("#232629"), "{need} keeps KDE's ink");
            }
        }
    }
    // st-error's red stays red.
    let (_, f) = set.file("st-error", 16.0).unwrap();
    let text = String::from_utf8(inked(&f.bytes, "#123456").to_vec()).unwrap();
    assert!(text.contains("#da4453"), "{text}");
    assert!(!set.file("ft-pdf", 16.0).unwrap().1.mono);
}

/// A one-colour icon takes the ink in its greys (GNOME's #2e3436, KDE's ColorScheme-Text)
/// and by default; its colours (a warning's orange, KDE's highlight) stay.
#[test]
fn a_one_colour_svg_takes_the_ink() {
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg"><style>.ColorScheme-Text { color:#232629; }</style><path fill="#2e3436" d="M0 0"/><path style="fill:#ff7800;stroke:#aaa" class="warning"/><path fill="url(#a)" stroke="none"/><path/></svg>"##;
    let out = String::from_utf8(inked(svg, "#123456").to_vec()).unwrap();
    assert!(out.starts_with(r##"<svg fill="#123456" "##), "{out}");
    assert!(out.contains("{ color:#123456; }"), "{out}");
    assert!(out.contains(r##"fill="#123456" d="##), "{out}");
    assert!(out.contains("fill:#ff7800;stroke:#123456"), "{out}");
    assert!(out.contains(r##"fill="url(#a)" stroke="none""##), "{out}");
    assert!(!out.contains("2e3436") && !out.contains("232629"), "{out}");
    // A drawing that names its own default keeps one attribute.
    let out = inked(br##"<svg fill="#000"><path/></svg>"##, "#ffffff");
    assert_eq!(&out[..], br##"<svg fill="#ffffff"><path/></svg>"##);
}

#[test]
fn a_folder_set_reads_only_known_needs() {
    let dir = std::env::temp_dir().join(format!("mdm-iconset-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("16")).unwrap();
    std::fs::write(dir.join("16").join("tb-resume.svg"), "<svg/>").unwrap();
    std::fs::write(dir.join("16").join("not-a-need.svg"), "<svg/>").unwrap();
    std::fs::write(
        dir.join("16").join("tb-stop-symbolic.svg"),
        r##"<svg><path fill="#2e3436"/></svg>"##,
    )
    .unwrap();
    std::fs::write(dir.join("16").join("cat-music.png"), b"\x89PNG").unwrap();
    assert!(load_folder("test-folder-set", &dir, false));
    let s = set("test-folder-set").unwrap();
    assert!(s.has("tb-resume") && !s.has("not-a-need") && !s.has("tb-delete"));
    assert_eq!(s.file("tb-resume", 32.0).unwrap().0, 16);
    // By its name: a symbolic icon is one colour, a picture and a plain drawing keep theirs.
    assert!(s.file("tb-stop", 16.0).unwrap().1.mono);
    assert!(!s.file("tb-resume", 16.0).unwrap().1.mono);
    assert!(s.file("cat-music", 16.0).unwrap().1.png);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!load_folder(
        "empty",
        &std::env::temp_dir().join("mdm-no-such-set"),
        false
    ));
}

#[test]
fn file_types_map_to_needs() {
    assert_eq!(file_need("x-office-document", Some("pdf")), "ft-pdf");
    assert_eq!(file_need("text-x-generic", Some("torrent")), "ft-torrent");
    assert_eq!(file_need("package-x-generic", Some("zip")), "ft-archive");
    assert_eq!(file_need("folder", None), "cat-folder");
}
