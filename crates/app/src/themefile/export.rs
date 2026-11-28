//! The active theme written out whole (every role of both sides, the sizes, the control styles
//! and the icon style), to start a theme file from.

use super::*;

/// The theme `t` as a theme file named `name` (View → Theme → Export this theme): every colour of
/// both its sides, every size, each control's style and its icons written out, on the classic
/// look, so the file is the same theme on any computer (its accent included). A built-in icon
/// set is named (`icon-set`); a theme folder's own icons stay in its folder.
pub fn export(t: &Theme, name: &str) -> String {
    use std::fmt::Write;
    let quote = |s: &str| {
        let mut q = String::from('"');
        for c in s.chars() {
            match c {
                '"' => q.push_str("\\\""),
                '\\' => q.push_str("\\\\"),
                c if c.is_control() => {}
                c => q.push(c),
            }
        }
        q.push('"');
        q
    };
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# A Dannex Download Manager theme ({}), every colour written out.",
        t.name
    );
    let _ = writeln!(
        out,
        "# Put it in DDM's themes folder, or add it with View → Theme → Add a theme file."
    );
    let _ = writeln!(out, "name = {}", quote(name));
    let _ = writeln!(out, "inherits = \"classic\"");
    let _ = writeln!(out, "icons = \"{}\"", t.icons.key());
    if let Some(set) = &t.icon_set
        && palette::builtins()
            .iter()
            .any(|b| b.icon_set.as_deref() == Some(set))
    {
        let _ = writeln!(out, "icon-set = {}", quote(set));
    }
    let _ = writeln!(out, "\n[controls]");
    for (key, value) in t.controls.entries() {
        let _ = writeln!(out, "{key} = \"{value}\"");
    }
    let _ = writeln!(out, "\n[sizes]");
    for (key, _) in palette::SIZES {
        if let Some(v) = t.metrics.get(key) {
            let _ = writeln!(out, "{} = {v}", quote(key));
        }
    }
    for (side, p) in [("light", &t.light), ("dark", &t.dark)] {
        let _ = writeln!(out, "\n[{side}]");
        // Whether this side is a dark surface (light text on it), and its few switches.
        let _ = writeln!(out, "dark = {}", p.dark);
        let _ = writeln!(out, "focus-line-straight = {}", p.focus_line_straight);
        let _ = writeln!(out, "access-keys-always = {}", p.access_keys_always);
        let _ = writeln!(out, "tree-chevrons = {}", p.tree_chevrons);
        for (key, _) in palette::ROLES {
            if let Some(c) = p.role(key) {
                let _ = writeln!(out, "{} = \"{}\"", quote(key), palette::to_hex(c));
            }
        }
    }
    out
}
