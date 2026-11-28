//! A theme file's values read onto the theme it inherits: its seeds, sizes, colours (one or a
//! segment bar's 13) and control styles, with warnings for what can't be read.

use super::*;

/// A built-in theme shipped as a theme file (inheriting the classic look at most): a file that
/// doesn't read is a bug, caught by the tests, and falls back to the classic look.
pub fn builtin(id: &str, text: &str) -> Theme {
    let read = toml::from_str::<Value>(text)
        .map_err(|e| e.to_string())
        .and_then(|v| {
            parse(id, &v, |base| {
                if base == "classic" {
                    Ok(Loaded {
                        theme: palette::CLASSIC.clone(),
                        warnings: Vec::new(),
                    })
                } else {
                    Err(format!(
                        "{base}: a built-in theme inherits the classic look only"
                    ))
                }
            })
        });
    match read {
        Ok(l) => {
            debug_assert!(l.warnings.is_empty(), "{id}: {:?}", l.warnings);
            l.theme
        }
        Err(e) => {
            debug_assert!(false, "{id}: {e}");
            palette::CLASSIC.clone()
        }
    }
}

/// A theme from a file's value tree; `base` loads the theme it inherits.
pub fn parse(
    id: &str,
    v: &Value,
    base: impl FnOnce(&str) -> Result<Loaded, String>,
) -> Result<Loaded, String> {
    let top = v
        .as_object()
        .ok_or_else(|| format!("{id}: a theme is a table of keys"))?;
    let mut warnings = Vec::new();
    let inherits = match top.get("inherits") {
        None => "classic",
        Some(Value::String(s)) => s.as_str(),
        Some(_) => return Err(format!("{id}: inherits names a theme")),
    };
    if inherits == id {
        return Err(format!("{id}: a theme can't inherit itself"));
    }
    let Loaded {
        mut theme,
        warnings: inherited,
    } = base(inherits)?;
    warnings.extend(inherited);
    theme.id = id.to_owned().into();
    theme.name = match top.get("name").and_then(Value::as_str) {
        Some(n) => n.to_owned().into(),
        None => id.to_owned().into(),
    };
    // A few colours, every role derived from them (before the roles a file sets itself).
    if let Some(v) = top.get("seeds") {
        seeds(v, &mut theme, &mut warnings);
    }
    // High contrast: every edge in the text's colour (then the file's own roles still win).
    match top.get("contrast").map(|c| c.as_str()) {
        None | Some(Some("normal")) => {}
        Some(Some("high")) => {
            crate::derive::strengthen(&mut theme.light);
            crate::derive::strengthen(&mut theme.dark);
        }
        Some(_) => warnings.push("contrast: \"normal\" or \"high\"".into()),
    }
    for (key, value) in top {
        match key.as_str() {
            "name" | "inherits" | "seeds" | "contrast" | "icon-mono" => {}
            // A built-in icon set by name (a theme folder's own icons are read by `load_in`).
            "icon-set" => match value.as_str() {
                Some(name) => theme.icon_set = Some(name.to_owned().into()),
                None => warnings.push("icon-set: a set's name".into()),
            },
            "icons" => match value.as_str().and_then(IconStyle::from_key) {
                Some(s) => theme.icons = s,
                None => warnings.push(format!("icons: {value} is not color, mono or accent")),
            },
            "sizes" => sizes(value, &mut theme, &mut warnings),
            "controls" => match value.as_object() {
                Some(table) => {
                    for (k, v) in table {
                        let ok = v.as_str().is_some_and(|v| theme.controls.set(k, v));
                        if !ok {
                            warnings.push(format!("controls.{k}: {v} is not a style of it"));
                        }
                    }
                }
                None => warnings.push("controls: not a table".into()),
            },
            "colors" | "colours" => {
                colors(key, value, &mut theme.light, &mut warnings);
                colors(key, value, &mut theme.dark, &mut warnings);
            }
            "light" => colors(key, value, &mut theme.light, &mut warnings),
            "dark" => colors(key, value, &mut theme.dark, &mut warnings),
            _ => warnings.push(format!("{key}: not a theme key")),
        }
    }
    Ok(Loaded { theme, warnings })
}

/// `[seeds]` (both variants), `[seeds.light]` and `[seeds.dark]`: each variant given any is
/// derived again from its seeds (`crate::derive`), the ones not given kept from the theme it
/// inherits.
fn seeds(v: &Value, theme: &mut Theme, warnings: &mut Vec<String>) {
    let Some(table) = v.as_object() else {
        warnings.push("seeds: not a table".into());
        return;
    };
    // Shared seeds are read for both variants: their warnings once.
    let mut found = Vec::new();
    for (variant, pal) in [("light", &mut theme.light), ("dark", &mut theme.dark)] {
        let mut s = crate::derive::Seeds::of(pal);
        let mut given = false;
        let both = table.iter().filter(|(k, _)| *k != "light" && *k != "dark");
        let own = table
            .get(variant)
            .and_then(Value::as_object)
            .into_iter()
            .flatten();
        for (key, value) in both.chain(own) {
            let Some(c) = value.as_str().and_then(palette::parse_hex) else {
                found.push(format!("seeds.{key}: {value} is not a colour"));
                continue;
            };
            let slot = match key.as_str() {
                "background" => &mut s.background,
                "surface" => &mut s.surface,
                "header" => &mut s.header,
                "text" => &mut s.text,
                "accent" => &mut s.accent,
                "error" => &mut s.error,
                "warning" => &mut s.warning,
                "success" => &mut s.success,
                "selection" => {
                    s.selection = Some(c);
                    given = true;
                    continue;
                }
                _ => {
                    found.push(format!("seeds.{key}: not a seed"));
                    continue;
                }
            };
            *slot = c;
            given = true;
        }
        if given {
            *pal = crate::derive::derive(&s);
        }
    }
    for w in found {
        if !warnings.contains(&w) {
            warnings.push(w);
        }
    }
}

fn sizes(v: &Value, theme: &mut Theme, warnings: &mut Vec<String>) {
    let Some(table) = v.as_object() else {
        warnings.push("sizes: not a table".into());
        return;
    };
    for (key, value) in table {
        match value.as_f64() {
            // A size from 0 to 400 points (a tooltip's width is the largest).
            Some(n) if (0.0..=400.0).contains(&n) => {
                if !theme.metrics.set(key, n as f32) {
                    warnings.push(format!("sizes.{key}: not a size"));
                }
            }
            _ => warnings.push(format!("sizes.{key}: {value} is not a size")),
        }
    }
}

/// A `[colors]`, `[light]` or `[dark]` table into `pal`.
fn colors(table_name: &str, v: &Value, pal: &mut Palette, warnings: &mut Vec<String>) {
    let Some(table) = v.as_object() else {
        warnings.push(format!("{table_name}: not a table"));
        return;
    };
    for (key, value) in table {
        let flag = match key.as_str() {
            "dark" => Some(&mut pal.dark),
            "focus-line-straight" => Some(&mut pal.focus_line_straight),
            "access-keys-always" => Some(&mut pal.access_keys_always),
            "tree-chevrons" => Some(&mut pal.tree_chevrons),
            _ => None,
        };
        if let Some(flag) = flag {
            match value.as_bool() {
                Some(b) => *flag = b,
                None => warnings.push(format!("{table_name}.{key}: true or false")),
            }
            continue;
        }
        let rows = match key.as_str() {
            "segments.missing" => Some(&mut pal.segments.missing),
            "segments.done" => Some(&mut pal.segments.done),
            "segments.start" => Some(&mut pal.segments.start),
            _ => None,
        };
        if let Some(rows) = rows {
            if !gradient(value, rows) {
                warnings.push(format!(
                    "{table_name}.{key}: one colour or a list of 13 colours"
                ));
            }
            continue;
        }
        match value.as_str().and_then(palette::parse_hex) {
            Some(c) => {
                if !pal.set_role(key, c) {
                    warnings.push(format!("{table_name}.{key}: not a colour role"));
                }
            }
            None => warnings.push(format!(
                "{table_name}.{key}: {value} is not a colour (#rrggbb or #rrggbbaa)"
            )),
        }
    }
}

/// One colour for every row, or 13 colours top to bottom.
fn gradient(v: &Value, rows: &mut [egui::Color32; 13]) -> bool {
    if let Some(c) = v.as_str().and_then(palette::parse_hex) {
        *rows = [c; 13];
        return true;
    }
    let Some(list) = v.as_array().filter(|l| l.len() == 13) else {
        return false;
    };
    let parsed: Option<Vec<_>> = list
        .iter()
        .map(|c| c.as_str().and_then(palette::parse_hex))
        .collect();
    match parsed {
        Some(cs) => {
            rows.copy_from_slice(&cs);
            true
        }
        None => false,
    }
}
