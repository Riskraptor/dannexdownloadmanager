use super::*;
use crate::palette::CLASSIC;
use egui::Color32;

fn toml_theme(id: &str, text: &str) -> Result<Loaded, String> {
    let v: Value = toml::from_str(text).map_err(|e| e.to_string())?;
    parse(id, &v, |base| load_in(Path::new("nowhere"), base, 1))
}

#[test]
fn a_file_changes_only_what_it_names() {
    let l = toml_theme(
        "mine",
        r##"
        name = "Mine"
        icons = "mono"
        [sizes]
        radius = 5
        "list.row" = 20
        [colors]
        accent = "#2f7d32"
        [dark]
        window = "202020"
        "segments.done" = "#3fa864"
        "##,
    )
    .unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    let t = l.theme;
    assert_eq!((t.id.as_ref(), t.name.as_ref()), ("mine", "Mine"));
    assert_eq!(t.icons, IconStyle::Mono);
    assert_eq!(t.metrics.control_radius, 5.0);
    assert_eq!(t.metrics.list_row, 20.0);
    assert_eq!(t.metrics.font_dialog, CLASSIC.metrics.font_dialog);
    let green = Color32::from_rgb(0x2f, 0x7d, 0x32);
    assert_eq!((t.light.accent, t.dark.accent), (green, green));
    assert_eq!(t.dark.window, Color32::from_gray(0x20));
    assert_eq!(t.light.window, CLASSIC.light.window);
    assert_eq!(
        t.dark.segments.done,
        [Color32::from_rgb(0x3f, 0xa8, 0x64); 13]
    );
    assert_eq!(t.dark.text, CLASSIC.dark.text);
}

/// View → Theme → Export this theme: the file read back is the same theme, every colour,
/// size, control style and icon style of it, for every built-in theme and with an accent.
#[test]
fn an_exported_theme_reads_back_the_same() {
    let green = crate::look::with_accent(&CLASSIC, Color32::from_rgb(0x10, 0x7c, 0x10));
    let themes: Vec<Theme> = palette::builtins()
        .into_iter()
        .cloned()
        .chain([green])
        .collect();
    for t in themes {
        let text = export(&t, "My \"copy\"");
        let back = toml_theme("my-copy", &text).unwrap();
        assert!(back.warnings.is_empty(), "{}: {:?}", t.id, back.warnings);
        let b = back.theme;
        assert_eq!(b.name, "My \"copy\"");
        // A see-through colour is written unmultiplied and read back premultiplied: a step
        // of rounding at most. An added light (no alpha, some colour: egui's faint stripes)
        // has no `#rrggbbaa` and comes back transparent.
        let near = |a: Option<Color32>, b: Option<Color32>| match (a, b) {
            (Some(a), Some(b)) if a.a() == 0 && b.a() == 0 => true,
            (Some(a), Some(b)) => a
                .to_array()
                .iter()
                .zip(b.to_array())
                .all(|(x, y)| x.abs_diff(y) <= 1),
            _ => a == b,
        };
        for (key, _) in palette::ROLES {
            let (x, y) = (b.light.role(key), t.light.role(key));
            assert!(near(x, y), "{} light {key}: {x:?} {y:?}", t.id);
            let (x, y) = (b.dark.role(key), t.dark.role(key));
            assert!(near(x, y), "{} dark {key}: {x:?} {y:?}", t.id);
        }
        for (x, y) in [(&b.light, &t.light), (&b.dark, &t.dark)] {
            assert_eq!(
                (
                    x.dark,
                    x.focus_line_straight,
                    x.access_keys_always,
                    x.tree_chevrons
                ),
                (
                    y.dark,
                    y.focus_line_straight,
                    y.access_keys_always,
                    y.tree_chevrons
                ),
                "{}",
                t.id
            );
        }
        assert_eq!(b.metrics, t.metrics, "{}", t.id);
        assert_eq!(b.controls, t.controls, "{}", t.id);
        assert_eq!(b.icons, t.icons, "{}", t.id);
        assert_eq!(b.icon_set, t.icon_set, "{}", t.id);
    }
}

#[test]
fn json_reads_the_same() {
    let v: Value = serde_json::from_str(
        r##"{ "name": "J", "light": { "accent": "#ff0000", "dark": true } }"##,
    )
    .unwrap();
    let l = parse("j", &v, |b| load_in(Path::new("nowhere"), b, 1)).unwrap();
    assert_eq!(l.theme.light.accent, Color32::RED);
    assert!(l.theme.light.dark);
}

#[test]
fn unknown_keys_and_bad_values_are_warnings() {
    let l = toml_theme(
        "w",
        r##"
        future = 1
        icons = "sparkly"
        [sizes]
        nope = 3
        radius = -1
        [light]
        "no.such.role" = "#000000"
        text = "black"
        "segments.missing" = ["#000000"]
        dark = "yes"
        "##,
    )
    .unwrap();
    assert_eq!(l.warnings.len(), 8, "{:?}", l.warnings);
    assert_eq!(l.theme.light, CLASSIC.light);
    assert_eq!(l.theme.metrics, CLASSIC.metrics);
}

#[test]
fn broken_files_and_loops_are_errors() {
    assert!(toml_theme("x", "name = ").is_err());
    assert!(toml_theme("x", r#"inherits = "x""#).is_err());
    assert!(toml_theme("x", r#"inherits = "not-there""#).is_err());
}

#[test]
fn files_in_the_folder_inherit_one_another() {
    let dir = std::env::temp_dir().join(format!("mdm-themes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("base.toml"), "[colors]\naccent = \"#112233\"\n").unwrap();
    std::fs::write(
        dir.join("child.json"),
        r##"{ "inherits": "base", "dark": { "text": "#eeeeee" } }"##,
    )
    .unwrap();
    std::fs::write(dir.join("a.toml"), "inherits = \"b\"").unwrap();
    std::fs::write(dir.join("b.toml"), "inherits = \"a\"").unwrap();
    let t = load_in(&dir, "child", 0).unwrap().theme;
    assert_eq!(t.light.accent, Color32::from_rgb(0x11, 0x22, 0x33));
    assert_eq!(t.dark.text, Color32::from_gray(0xee));
    assert_eq!(load_file(&dir.join("child.json")).unwrap().theme, t);
    assert!(load_file(&dir.join("child.txt")).is_err());
    assert!(load_in(&dir, "a", 0).is_err());
    assert_eq!(load_in(&dir, "classic", 0).unwrap().theme, CLASSIC);
    let _ = std::fs::remove_dir_all(&dir);
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mdm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

const SCHEME: &str = "scheme: \"Test Scheme\"\nbase00: \"1d2021\"\nbase01: \"32302f\"\n\
    base02: \"504945\"\nbase03: \"665c54\"\nbase04: \"bdae93\"\nbase05: \"d5c4a1\"\n\
    base06: \"ebdbb2\"\nbase07: \"fbf1c7\"\nbase08: \"fb4934\"\nbase09: \"fe8019\"\n\
    base0A: \"fabd2f\"\nbase0B: \"b8bb26\"\nbase0C: \"8ec07c\"\nbase0D: \"83a598\"\n\
    base0E: \"d3869b\"\nbase0F: \"d65d0e\"\n";

const WAL: &str = r##"{ "wallpaper": "C:\\Users\\someone\\Pictures\\dunes.png",
    "special": { "background": "#f2efe9", "foreground": "#3a3530" },
    "colors": { "color0": "#f2efe9", "color1": "#a8483c", "color2": "#4f7a3a",
        "color3": "#8a6a1e", "color4": "#3d6a9a", "color8": "#8c867c" } }"##;

#[test]
fn schemes_in_the_folder_are_themes() {
    let dir = temp_dir("schemes");
    std::fs::write(dir.join("gruvish.yaml"), SCHEME).unwrap();
    std::fs::write(dir.join("colors.json"), WAL).unwrap();
    std::fs::write(dir.join("broken.yml"), "base00: \"1d2021\"\n").unwrap();
    // A theme file built on a scheme: its colours, the file's own changes on top.
    std::fs::write(
        dir.join("mine.toml"),
        "inherits = \"gruvish\"\nicons = \"accent\"\n[sizes]\nradius = 6\n",
    )
    .unwrap();
    let t = load_in(&dir, "gruvish", 0).unwrap().theme;
    assert_eq!(t.name, "Test Scheme");
    assert_eq!(t.dark.field, Color32::from_rgb(0x1d, 0x20, 0x21));
    assert_eq!(t.light, t.dark);
    let mine = load_in(&dir, "mine", 0).unwrap().theme;
    assert_eq!(
        (mine.dark.field, mine.light.accent),
        (t.dark.field, t.light.accent)
    );
    assert_eq!(mine.icons, IconStyle::Accent);
    assert_eq!(mine.metrics.control_radius, 6.0);
    // pywal's file, here a light one: a light theme named after its wallpaper.
    let wal = load_in(&dir, "colors", 0).unwrap();
    assert_eq!(wal.theme.name, "pywal: dunes.png");
    assert!(!wal.theme.light.dark);
    assert_eq!(wal.theme.light.accent, Color32::from_rgb(0x3d, 0x6a, 0x9a));
    assert!(load_in(&dir, "broken", 0).unwrap_err().contains("base05"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn adding_copies_into_the_folder_once() {
    let from = temp_dir("add-from");
    let to = from.join("themes");
    std::fs::write(from.join("gruvish.yaml"), SCHEME).unwrap();
    std::fs::write(from.join("colors.json"), WAL).unwrap();
    std::fs::write(from.join("metro.toml"), "[colors]\naccent = \"#123456\"\n").unwrap();
    std::fs::write(from.join("bad.yaml"), "just: words\n").unwrap();
    std::fs::write(from.join("lonely.toml"), "inherits = \"not-here\"\n").unwrap();
    std::fs::write(from.join("notes.txt"), "hi").unwrap();
    assert_eq!(add_in(&to, &from.join("gruvish.yaml")).unwrap(), "gruvish");
    // The same file again: the copy there; another of the same name: a number added.
    assert_eq!(add_in(&to, &from.join("gruvish.yaml")).unwrap(), "gruvish");
    let other = from.join("other").join("gruvish.yml");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::write(&other, SCHEME.replace("83a598", "458588")).unwrap();
    assert_eq!(add_in(&to, &other).unwrap(), "gruvish-2");
    // pywal's colors.json: named after its wallpaper. A built-in's name: a number added.
    assert_eq!(
        add_in(&to, &from.join("colors.json")).unwrap(),
        "pywal-dunes-png"
    );
    assert_eq!(add_in(&to, &from.join("metro.toml")).unwrap(), "metro-2");
    assert_eq!(
        load_in(&to, "metro-2", 0).unwrap().theme.light.accent,
        Color32::from_rgb(0x12, 0x34, 0x56)
    );
    // Not themes, or not loading once copied: nothing left in the folder.
    for f in ["bad.yaml", "lonely.toml", "notes.txt", "missing.toml"] {
        assert!(add_in(&to, &from.join(f)).is_err(), "{f}");
    }
    let mut names: Vec<String> = std::fs::read_dir(&to)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "gruvish-2.yml",
            "gruvish.yaml",
            "metro-2.toml",
            "pywal-dunes-png.json"
        ]
    );
    let _ = std::fs::remove_dir_all(&from);
}

#[test]
fn a_rewritten_pywal_file_is_seen() {
    let dir = temp_dir("wal-follow");
    let file = dir.join("colors.json");
    std::fs::write(&file, WAL).unwrap();
    *PYWAL_READ.lock().unwrap() = Some((file.clone(), stamp(&file)));
    assert!(!pywal_changed());
    // `wal` run again: other colours, another size.
    std::fs::write(
        &file,
        WAL.replace("#3d6a9a", "#7b4d9e\", \"color5\": \"#000"),
    )
    .unwrap();
    assert!(pywal_changed());
    forget_pywal();
    assert!(!pywal_changed());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn file_names_from_names() {
    assert_eq!(file_name_of("pywal: lake.jpg"), "pywal-lake-jpg");
    assert_eq!(file_name_of("Gruvbox dark, medium"), "gruvbox-dark-medium");
    assert_eq!(file_name_of("  ..  "), "");
}
