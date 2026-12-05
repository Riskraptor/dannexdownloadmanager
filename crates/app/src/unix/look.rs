//! The desktop's look: dark or light, its accent colour, higher contrast and less motion. Linux:
//! the freedesktop portal, followed on threads of their own, with the theme settings
//! (`theme_settings`) when it can't say; macOS: System Settings' accent colour and Reduce motion.

#[cfg(target_os = "macos")]
use std::process::Command;

#[cfg(target_os = "linux")]
use super::theme_settings::{SETTINGS, watch_theme_settings};

/// The desktop's light or dark preference on Linux: `Some(true)` dark, `Some(false)` light,
/// `None` when nothing says (then the window system's answer is used). X11 reports no theme to
/// winit at all, so without this "Dark Mode support" never turns dark there.
///
/// First the freedesktop portal (`org.freedesktop.appearance` `color-scheme`, which KDE, GNOME,
/// Cinnamon, COSMIC and the others set). When it has no Settings interface (XFCE's, MATE's and
/// older desktops' portals) or no preference, the desktop's theme settings decide
/// ([`theme_settings_dark`](super::theme_settings::theme_settings_dark)). The first call starts
/// a thread that reads the portal and follows its changes (D-Bus can take seconds to answer, or
/// start the portal), and the fallback's watchers when it is needed; `ctx` is repainted when
/// either changes.
#[cfg(target_os = "linux")]
pub fn desktop_dark(ctx: &egui::Context) -> Option<bool> {
    use std::sync::atomic::Ordering;
    static WATCH: std::sync::Once = std::sync::Once::new();
    WATCH.call_once(|| {
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("desktop-theme".into())
            .spawn(move || {
                let set = |v: &zbus::zvariant::Value| {
                    let scheme = match color_scheme(v) {
                        Some(1) => 1,
                        Some(2) => 2,
                        _ => 0,
                    };
                    if SCHEME.swap(scheme, Ordering::Relaxed) != scheme {
                        desktop_changed(&ctx);
                    }
                    // No preference: the theme settings may still say (GNOME's "default" with
                    // a dark GTK theme, a portal that answers 0 for every desktop).
                    if scheme == 0 {
                        watch_theme_settings(&ctx);
                    }
                };
                let watch = || -> zbus::Result<()> {
                    let conn = zbus::blocking::Connection::session()?;
                    let portal = zbus::blocking::Proxy::new(
                        &conn,
                        "org.freedesktop.portal.Desktop",
                        "/org/freedesktop/portal/desktop",
                        "org.freedesktop.portal.Settings",
                    )?;
                    let changes = portal.receive_signal("SettingChanged")?;
                    let key = ("org.freedesktop.appearance", "color-scheme");
                    // ReadOne since version 2 of the portal; Read (the value wrapped once more)
                    // before it.
                    let now: zbus::zvariant::OwnedValue = portal
                        .call("ReadOne", &key)
                        .or_else(|_| portal.call("Read", &key))?;
                    set(&now);
                    for change in changes {
                        let (namespace, name, value): (String, String, zbus::zvariant::OwnedValue) =
                            change.body().deserialize()?;
                        if (namespace.as_str(), name.as_str()) == key {
                            set(&value);
                        }
                    }
                    Ok(())
                };
                if let Err(e) = watch() {
                    tracing::info!("desktop theme: no answer from the portal ({e})");
                    SCHEME.store(0, Ordering::Relaxed);
                    watch_theme_settings(&ctx);
                }
            });
    });
    let known = |v: u8| match v {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    };
    known(SCHEME.load(Ordering::Relaxed)).or_else(|| known(SETTINGS.load(Ordering::Relaxed)))
}

/// How many times the desktop's light or dark, accent or contrast changed (the watchers here).
/// The app's theme check runs every 2 s; a change seen here runs it at once ([`desktop_changed`]),
/// so the window follows the desktop in the frame that the change wakes (#156).
#[cfg(target_os = "linux")]
static DESKTOP_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// See [`DESKTOP_GENERATION`].
#[cfg(target_os = "linux")]
pub fn desktop_generation() -> u64 {
    DESKTOP_GENERATION.load(std::sync::atomic::Ordering::Relaxed)
}

/// The desktop's look changed: counted, and a frame woken to show it.
#[cfg(target_os = "linux")]
pub(super) fn desktop_changed(ctx: &egui::Context) {
    DESKTOP_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    ctx.request_repaint();
}

// The portal's answer (0: not known, 1: dark, 2: light); the theme settings' is
// `theme_settings::SETTINGS`.
#[cfg(target_os = "linux")]
static SCHEME: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The desktop's accent colour and whether it asks for higher contrast (the freedesktop portal's
/// `accent-color` and `contrast`, GNOME 47+, KDE Plasma), read on a thread of their own that
/// follows their changes; `ctx` is repainted when one changes. None / false until the portal
/// answers, or when it has neither.
#[cfg(target_os = "linux")]
fn desktop_look(ctx: &egui::Context) -> (Option<egui::Color32>, bool) {
    use std::sync::Mutex;
    static LOOK: Mutex<(Option<egui::Color32>, bool)> = Mutex::new((None, false));
    static WATCH: std::sync::Once = std::sync::Once::new();
    WATCH.call_once(|| {
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("desktop-look".into())
            .spawn(move || {
                let set = |name: &str, v: &zbus::zvariant::Value| {
                    let mut look = LOOK.lock().unwrap_or_else(|e| e.into_inner());
                    let before = *look;
                    match name {
                        "accent-color" => look.0 = accent_color(v),
                        "contrast" => look.1 = color_scheme(v) == Some(1),
                        _ => {}
                    }
                    if *look != before {
                        desktop_changed(&ctx);
                    }
                };
                let watch = || -> zbus::Result<()> {
                    let conn = zbus::blocking::Connection::session()?;
                    let portal = zbus::blocking::Proxy::new(
                        &conn,
                        "org.freedesktop.portal.Desktop",
                        "/org/freedesktop/portal/desktop",
                        "org.freedesktop.portal.Settings",
                    )?;
                    let changes = portal.receive_signal("SettingChanged")?;
                    for name in ["accent-color", "contrast"] {
                        let key = ("org.freedesktop.appearance", name);
                        let now: zbus::Result<zbus::zvariant::OwnedValue> = portal
                            .call("ReadOne", &key)
                            .or_else(|_| portal.call("Read", &key));
                        if let Ok(now) = now {
                            set(name, &now);
                        }
                    }
                    for change in changes {
                        let (namespace, name, value): (String, String, zbus::zvariant::OwnedValue) =
                            change.body().deserialize()?;
                        if namespace == "org.freedesktop.appearance" {
                            set(&name, &value);
                        }
                    }
                    Ok(())
                };
                if let Err(e) = watch() {
                    tracing::info!("desktop accent: no answer from the portal ({e})");
                }
            });
    });
    *LOOK.lock().unwrap_or_else(|e| e.into_inner())
}

/// The desktop's accent colour (the Native theme's), if it has one.
#[cfg(target_os = "linux")]
pub fn desktop_accent(ctx: &egui::Context) -> Option<egui::Color32> {
    desktop_look(ctx).0
}

/// The desktop asks for higher contrast.
#[cfg(target_os = "linux")]
pub fn desktop_contrast(ctx: &egui::Context) -> bool {
    desktop_look(ctx).1
}

/// The portal's `accent-color`: sRGB, each part from 0 to 1, unwrapped from `Read`'s variants;
/// a part out of range means none is set.
#[cfg(target_os = "linux")]
fn accent_color(v: &zbus::zvariant::Value) -> Option<egui::Color32> {
    use zbus::zvariant::Value;
    match v {
        Value::Value(inner) => accent_color(inner),
        Value::Structure(s) => {
            let parts: Vec<f64> = s
                .fields()
                .iter()
                .filter_map(|f| match f {
                    Value::F64(x) => Some(*x),
                    _ => None,
                })
                .collect();
            accent_parts(&parts)
        }
        _ => None,
    }
}

/// Three parts from 0 to 1 as a colour; None for anything else.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn accent_parts(parts: &[f64]) -> Option<egui::Color32> {
    if parts.len() != 3 || parts.iter().any(|p| !(0.0..=1.0).contains(p)) {
        return None;
    }
    let b = |p: f64| (p * 255.0).round() as u8;
    Some(egui::Color32::from_rgb(
        b(parts[0]),
        b(parts[1]),
        b(parts[2]),
    ))
}

/// macOS's accent colour (System Settings → Appearance), from `defaults read -g
/// AppleAccentColor`: -1 graphite, 0 red, 1 orange, 2 yellow, 3 green, 4 blue, 5 purple, 6 pink;
/// no value is the default (multicolour: blue). Mapped to Apple's published system colours.
///
/// The Native theme asks every 2 s, from the window's thread, so `defaults` runs on a thread of
/// its own (#222, crate::launch::Asked) and this answers what it said last, one check late; only
/// the first answer is waited for, at most half a second, so Native starts in the right colour.
#[cfg(target_os = "macos")]
pub fn mac_accent() -> Option<egui::Color32> {
    use std::time::Duration;
    /// What `defaults` said last (None inside: it couldn't be asked).
    static SAID: std::sync::LazyLock<crate::launch::Asked<(), Option<egui::Color32>>> =
        std::sync::LazyLock::new(Default::default);
    SAID.get(
        &(),
        Duration::ZERO,
        Duration::from_millis(500),
        None,
        |_| {
            let out = crate::launch::output_within(
                Command::new("defaults").args(["read", "-g", "AppleAccentColor"]),
                Duration::from_secs(2),
            );
            out.map(|out| {
                let n = String::from_utf8_lossy(&out.stdout)
                    .trim()
                    .parse::<i32>()
                    .ok();
                mac_accent_color(n)
            })
        },
    )
    .flatten()
}

/// AppleAccentColor's number (None: not set) as the colour it stands for.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn mac_accent_color(n: Option<i32>) -> egui::Color32 {
    let rgb = egui::Color32::from_rgb;
    match n {
        Some(-1) => rgb(0x8c, 0x8c, 0x8c),
        Some(0) => rgb(0xff, 0x3b, 0x30),
        Some(1) => rgb(0xff, 0x95, 0x00),
        Some(2) => rgb(0xff, 0xcc, 0x00),
        Some(3) => rgb(0x28, 0xcd, 0x41),
        Some(5) => rgb(0xaf, 0x52, 0xde),
        Some(6) => rgb(0xff, 0x2d, 0x55),
        _ => rgb(0x00, 0x7a, 0xff),
    }
}

/// `win32::animation_effects`: whether the windows' insides may move, false when the desktop asks
/// for less motion (crate::loading). Linux: the freedesktop portal's `reduced-motion` where it
/// has one, and the desktops' own settings it passes on (GNOME's `enable-animations`, KDE's
/// `AnimationDurationFactor` at 0), read on a thread of their own that follows their changes;
/// on until the portal answers. macOS: System Settings → Accessibility → Display → Reduce motion
/// (`defaults read com.apple.universalaccess reduceMotion`), asked on a thread of its own every
/// 2 s (crate::launch::Asked), on until it answers.
pub fn animation_effects() -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::sync::atomic::Ordering;
        static WATCH: std::sync::Once = std::sync::Once::new();
        WATCH.call_once(|| {
            let _ = std::thread::Builder::new()
                .name("desktop-motion".into())
                .spawn(watch_motion);
        });
        !REDUCED_MOTION.load(Ordering::Relaxed)
    }
    #[cfg(target_os = "macos")]
    {
        use std::time::Duration;
        static SAID: std::sync::LazyLock<crate::launch::Asked<(), bool>> =
            std::sync::LazyLock::new(Default::default);
        let reduced = SAID.get(&(), Duration::from_secs(2), Duration::ZERO, None, |_| {
            crate::launch::output_within(
                Command::new("defaults").args([
                    "read",
                    "com.apple.universalaccess",
                    "reduceMotion",
                ]),
                Duration::from_secs(2),
            )
            .is_some_and(|out| String::from_utf8_lossy(&out.stdout).trim() == "1")
        });
        !reduced.unwrap_or(false)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        true
    }
}

/// The desktop asks for less motion (the portal's answers, [`animation_effects`]).
#[cfg(target_os = "linux")]
static REDUCED_MOTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The settings that say less motion, as the portal passes them on: (namespace, key).
#[cfg(target_os = "linux")]
const MOTION_KEYS: [(&str, &str); 3] = [
    ("org.freedesktop.appearance", "reduced-motion"),
    ("org.gnome.desktop.interface", "enable-animations"),
    ("org.kde.kdeglobals.KDE", "AnimationDurationFactor"),
];

/// Reads the motion settings from the portal and follows their changes (its thread's body).
#[cfg(target_os = "linux")]
fn watch_motion() {
    use std::sync::atomic::Ordering;
    let mut said = [false; MOTION_KEYS.len()];
    let mut set = |at: usize, v: &zbus::zvariant::Value| {
        said[at] = motion_reduced(MOTION_KEYS[at].1, v);
        REDUCED_MOTION.store(said.iter().any(|s| *s), Ordering::Relaxed);
    };
    let mut watch = || -> zbus::Result<()> {
        let conn = zbus::blocking::Connection::session()?;
        let portal = zbus::blocking::Proxy::new(
            &conn,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
        )?;
        let changes = portal.receive_signal("SettingChanged")?;
        for (at, key) in MOTION_KEYS.iter().enumerate() {
            let now: zbus::Result<zbus::zvariant::OwnedValue> = portal
                .call("ReadOne", key)
                .or_else(|_| portal.call("Read", key));
            if let Ok(now) = now {
                set(at, &now);
            }
        }
        for change in changes {
            let (namespace, name, value): (String, String, zbus::zvariant::OwnedValue) =
                change.body().deserialize()?;
            if let Some(at) = MOTION_KEYS
                .iter()
                .position(|(n, k)| *n == namespace && *k == name)
            {
                set(at, &value);
            }
        }
        Ok(())
    };
    if let Err(e) = watch() {
        tracing::info!("desktop motion: no answer from the portal ({e})");
    }
}

/// Whether a motion setting's value (`key` of [`MOTION_KEYS`]) asks for less motion, unwrapped
/// from the variants `Read` adds: `reduced-motion` 1, `enable-animations` false, a duration
/// factor of 0 (KDE passes it as text).
#[cfg(target_os = "linux")]
fn motion_reduced(key: &str, v: &zbus::zvariant::Value) -> bool {
    use zbus::zvariant::Value;
    match v {
        Value::Value(inner) => motion_reduced(key, inner),
        Value::Bool(on) => key == "enable-animations" && !on,
        Value::U32(n) => key == "reduced-motion" && *n == 1,
        Value::F64(f) => key == "AnimationDurationFactor" && *f <= 0.0,
        Value::Str(s) => {
            key == "AnimationDurationFactor" && s.trim().parse::<f64>().is_ok_and(|f| f <= 0.0)
        }
        _ => false,
    }
}

/// The portal's `color-scheme` number (0 no preference, 1 dark, 2 light), unwrapped from the
/// variants `Read` adds around it.
#[cfg(target_os = "linux")]
fn color_scheme(v: &zbus::zvariant::Value) -> Option<u32> {
    match v {
        zbus::zvariant::Value::U32(n) => Some(*n),
        zbus::zvariant::Value::Value(inner) => color_scheme(inner),
        _ => None,
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use zbus::zvariant::Value;

    /// `ReadOne` answers the number, `Read` the number wrapped in one more variant.
    #[test]
    fn color_scheme_unwraps_the_portals_answers() {
        assert_eq!(super::color_scheme(&Value::U32(1)), Some(1));
        assert_eq!(
            super::color_scheme(&Value::Value(Box::new(Value::U32(2)))),
            Some(2)
        );
        assert_eq!(super::color_scheme(&Value::Str("dark".into())), None);
    }

    /// Less motion as each desktop says it, wrapped or not; anything else is motion as usual.
    #[test]
    fn motion_settings_say_less_motion() {
        use super::motion_reduced;
        assert!(motion_reduced("reduced-motion", &Value::U32(1)));
        assert!(!motion_reduced("reduced-motion", &Value::U32(0)));
        assert!(motion_reduced(
            "enable-animations",
            &Value::Value(Box::new(Value::Bool(false)))
        ));
        assert!(!motion_reduced("enable-animations", &Value::Bool(true)));
        assert!(motion_reduced(
            "AnimationDurationFactor",
            &Value::Str("0".into())
        ));
        assert!(motion_reduced("AnimationDurationFactor", &Value::F64(0.0)));
        assert!(!motion_reduced(
            "AnimationDurationFactor",
            &Value::Str("0.5".into())
        ));
        assert!(!motion_reduced("enable-animations", &Value::U32(0)));
    }
}
