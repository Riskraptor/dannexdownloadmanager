use super::*;

/// The close decision (#750, #718, #754, #545): an icon the shell says is there, or no answer
/// at all, hides the window; only the shell saying the icon is gone leaves it in the taskbar.
#[test]
fn closing_hides_unless_the_shell_says_the_icon_is_gone() {
    for icon in [Icon::There, Icon::Unknown] {
        assert_eq!(on_close(true, true, icon, true), OnClose::Hide, "{icon:?}");
    }
    assert_eq!(on_close(true, true, Icon::Gone, true), OnClose::Minimize);
}

/// The rest of the close decision, on every system (#457, #59).
#[test]
fn closing_quits_with_the_option_off_no_tray_or_nowhere_to_wait() {
    // No icon and no taskbar to wait in (Linux with no tray host): quit.
    assert_eq!(on_close(true, true, Icon::Gone, false), OnClose::Quit);
    assert_eq!(on_close(true, true, Icon::There, false), OnClose::Hide);
    // The option off, or no tray object at all: closing quits, whatever the shell says.
    for icon in [Icon::There, Icon::Unknown, Icon::Gone] {
        assert_eq!(on_close(false, true, icon, true), OnClose::Quit);
        assert_eq!(on_close(true, false, icon, true), OnClose::Quit);
    }
}

/// The tip: the name, how many run and how fast, then each download with its part done and
/// speed, as many as Windows' 127 characters hold, the rest counted.
#[test]
fn the_tip_lists_each_running_download() {
    let row = |name: &str, done: Option<f64>, rate: f64| TipRow {
        name: name.into(),
        done,
        rate,
    };
    assert_eq!(
        tip_text("Dannex Download Manager", &[], 0, (None, None)),
        "Dannex Download Manager",
        "nothing runs: the name alone"
    );
    let tip = tip_text(
        "Dannex Download Manager",
        &[
            row("movie.mkv", Some(0.45), 1_363_149.0),
            row("stream", None, 512_000.0),
        ],
        0,
        (None, None),
    );
    assert_eq!(
        tip,
        "DDM: 2 downloading, 1.8 MB/sec\n45% movie.mkv, 1.3 MB/sec\nstream, 500 KB/sec"
    );
    let many: Vec<TipRow> = (0..9)
        .map(|k| {
            row(
                &format!("a-rather-long-file-name-number-{k}.zip"),
                Some(0.5),
                2e6,
            )
        })
        .collect();
    let limited = tip_text(
        "Dannex Download Manager",
        &many[..1],
        0,
        (Some(2 << 20), None),
    );
    assert!(limited.starts_with("DDM: 1 downloading, 1.9 MB/sec (limit: 2 MB/sec)\n"));
    let tip = tip_text("Dannex Download Manager", &many, 0, (None, None));
    assert!(tip.encode_utf16().count() <= TIP_MAX, "{tip}");
    assert!(tip.contains('…') && tip.ends_with("more"), "{tip}");
    assert!(tip.lines().count() >= 4, "{tip}");
}

#[test]
fn menu_names_are_shortened_and_keep_their_ampersands() {
    assert_eq!(short("a & b.zip"), "a && b.zip");
    let s = short(&"x".repeat(60));
    assert_eq!(s.chars().count(), MENU_NAME_MAX + 1);
    assert!(s.ends_with('…'));
}

fn look(style: TrayStyle, side: u32, bar: Bar) -> Look {
    Look {
        style,
        side,
        dark_bar: true,
        template: false,
        bar,
    }
}

/// #529: the tray's picture is a real one on every system, macOS's menu bar included (where
/// the window icon, `app_icon`, is empty on purpose), in each style, at every size a tray
/// asks for.
#[test]
fn the_tray_picture_is_never_empty() {
    let p = crate::app_picture();
    assert_eq!((p.width, p.height), (256, 256));
    assert_eq!(p.rgba.len(), 256 * 256 * 4);
    assert!(p.rgba.chunks(4).any(|px| px[3] > 0), "a blank picture");
    for style in [TrayStyle::ThreeD, TrayStyle::Classic] {
        for side in [16, 20, 24, 28, 32, 36, 40, 48] {
            assert!(
                picture(look(style, side, Bar::None)).is_ok(),
                "{style:?} {side}"
            );
        }
    }
    #[cfg(target_os = "macos")]
    assert_eq!(
        crate::app_icon().width,
        0,
        "the Dock keeps the bundle's icon"
    );
}

/// The classic mark is one ink: white where the taskbar is dark, near black where it is
/// light, black for a macOS template; the 3D style is the app icon's own colours.
#[test]
fn the_classic_mark_takes_the_taskbars_ink() {
    let inks = |l: Look| -> Vec<[u8; 3]> {
        let px = picture_rgba(l);
        let mut inks: Vec<[u8; 3]> = px
            .chunks(4)
            .filter(|p| p[3] > 0)
            .map(|p| [p[0], p[1], p[2]])
            .collect();
        inks.sort_unstable();
        inks.dedup();
        inks
    };
    let mut dark = look(TrayStyle::Classic, 16, Bar::None);
    assert_eq!(inks(dark), vec![[255, 255, 255]]);
    dark.dark_bar = false;
    assert_eq!(inks(dark), vec![[0x1b, 0x1b, 0x1f]]);
    dark.template = true;
    assert_eq!(inks(dark), vec![[0, 0, 0]]);
    assert!(inks(look(TrayStyle::ThreeD, 16, Bar::None)).len() > 20);
    // Its 16-pixel picture is the mark drawn for 16 pixels, not a smaller copy of a larger.
    let px = picture_rgba(look(TrayStyle::Classic, 16, Bar::None));
    let mark = crate::logo::mark_rgba(16, [255, 255, 255]);
    assert_eq!(px, mark);
}

/// Not a check: writes the tray's pictures (each style, for a dark and a light taskbar, at
/// each size, idle, half done and with no size known) as PNGs into the folder MDM_TRAY_DUMP
/// names, to look at (a PR's screenshots).
#[test]
#[ignore]
fn dump_pictures() {
    let Some(dir) = std::env::var_os("MDM_TRAY_DUMP") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    for style in [TrayStyle::ThreeD, TrayStyle::Classic] {
        for dark_bar in [true, false] {
            for side in [16, 20, 24, 32] {
                let half = Bar::of(Some(Some(0.5)), side, std::time::Duration::ZERO);
                for (what, bar) in [
                    ("idle", Bar::None),
                    ("half", half),
                    ("sweep", Bar::Sweep(1)),
                ] {
                    let l = Look {
                        style,
                        side,
                        dark_bar,
                        template: false,
                        bar,
                    };
                    let name = format!(
                        "{}-{}-{side}-{what}.png",
                        if style == TrayStyle::ThreeD {
                            "3d"
                        } else {
                            "classic"
                        },
                        if dark_bar { "dark" } else { "light" },
                    );
                    image::save_buffer(
                        dir.join(name),
                        &picture_rgba(l),
                        side,
                        side,
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                }
            }
        }
    }
}

/// The downloads' bar: none while nothing runs; filled as far as they are, in whole pixels
/// (so the picture changes only when the bar does); with no size known a short piece in one
/// of four places, a step every half second. Drawn along the foot.
#[test]
fn the_bar_shows_the_running_downloads() {
    use std::time::Duration;
    let s = Duration::from_millis;
    assert_eq!(Bar::of(None, 16, s(0)), Bar::None);
    let (x0, x1, y0, y1) = bar_rect(16);
    assert_eq!((x0, x1, y0, y1), (2, 14, 13, 15));
    assert_eq!(Bar::of(Some(Some(0.0)), 16, s(0)), Bar::Filled(0));
    assert_eq!(Bar::of(Some(Some(0.5)), 16, s(0)), Bar::Filled(6));
    assert_eq!(Bar::of(Some(Some(0.52)), 16, s(0)), Bar::Filled(6));
    assert_eq!(Bar::of(Some(Some(1.5)), 16, s(0)), Bar::Filled(12));
    assert_eq!(Bar::of(Some(None), 16, s(0)), Bar::Sweep(0));
    assert_eq!(Bar::of(Some(None), 16, s(499)), Bar::Sweep(0));
    assert_eq!(Bar::of(Some(None), 16, s(500)), Bar::Sweep(1));
    assert_eq!(Bar::of(Some(None), 16, s(2000)), Bar::Sweep(0));
    for side in [16, 20, 24, 32, 40, 48] {
        let (x0, x1, y0, y1) = bar_rect(side);
        assert!(
            x0 >= 2 && x1 <= side - 2 && y1 < side && y1 - y0 >= 2,
            "{side}"
        );
    }
    for style in [TrayStyle::ThreeD, TrayStyle::Classic] {
        let half = picture_rgba(look(style, 16, Bar::Filled(6)));
        let at = |x: u32, y: u32| {
            let i = ((y * 16 + x) * 4) as usize;
            [half[i], half[i + 1], half[i + 2], half[i + 3]]
        };
        // Done to the left of the middle, to do to its right, the same on both rows.
        assert_eq!(at(2, 13), at(7, 14));
        assert_ne!(at(7, 13), at(8, 13), "{style:?}");
        assert_eq!(at(8, 13), at(13, 14));
        assert_eq!(at(7, 13)[3], 0xff);
    }
    // The classic mark stops a pixel above its bar.
    let classic = picture_rgba(look(TrayStyle::Classic, 16, Bar::Filled(6)));
    assert!((0..16).all(|x| classic[((12 * 16 + x) * 4 + 3) as usize] == 0));
    let pieces: Vec<Vec<u8>> = (0..4)
        .map(|step| picture_rgba(look(TrayStyle::ThreeD, 16, Bar::Sweep(step))))
        .collect();
    assert!(pieces.windows(2).all(|w| w[0] != w[1]));
}
