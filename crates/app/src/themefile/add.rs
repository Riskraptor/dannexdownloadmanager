//! A theme file added from elsewhere (Add theme…): copied into the themes folder once, under a
//! file name made from its own.

use super::*;

/// View → Theme → Add a theme file (#45): a theme file or a colour scheme copied into [`dir`]
/// (made the first time), under its own file name, or with a number added when another theme
/// has that name; the same file already there is used as it is. The copy must load (with the
/// themes it inherits, beside it), or it is taken out again. Returns the theme's id.
pub fn add(source: &Path) -> Result<String, String> {
    let folder = dir().ok_or("DDM has no data folder")?;
    add_in(&folder, source)
}

pub(super) fn add_in(folder: &Path, source: &Path) -> Result<String, String> {
    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| EXTENSIONS.contains(&e.as_str()))
        .ok_or_else(|| {
            format!(
                "{}: not a theme file (.toml, .json, .yaml, .yml)",
                source.display()
            )
        })?;
    let bytes = std::fs::read(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    // Read before it is copied: a file that isn't a theme stays out of the folder.
    let (value, _) = read_value(source, &text)?;
    let raw: Option<Value> = (ext == "json")
        .then(|| serde_json::from_str(&text).ok())
        .flatten();
    // pywal's file is always `colors.json`: its copy is named after the wallpaper.
    let stem = match raw.filter(crate::schemes::is_pywal) {
        Some(_) => file_name_of(value.get("name").and_then(Value::as_str).unwrap_or("")),
        None => source
            .file_stem()
            .and_then(|s| s.to_str())
            .map(file_name_of)
            .unwrap_or_default(),
    };
    let stem = if stem.is_empty() {
        "theme".to_owned()
    } else {
        stem
    };
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    // The built-ins' ids, Native's and pywal's are never a file's (the file would be passed over).
    let reserved =
        |id: &str| palette::builtins().iter().any(|t| t.id == id) || id == "native" || id == PYWAL;
    let taken = |id: &str| {
        folder.join(id).exists()
            || EXTENSIONS
                .iter()
                .any(|e| folder.join(format!("{id}.{e}")).exists())
    };
    let mut id = stem.clone();
    let mut n = 1;
    loop {
        if !reserved(&id) {
            if std::fs::read(folder.join(format!("{id}.{ext}"))).is_ok_and(|b| b == bytes) {
                return Ok(id);
            }
            if !taken(&id) {
                break;
            }
        }
        n += 1;
        id = format!("{stem}-{n}");
    }
    let target = folder.join(format!("{id}.{ext}"));
    std::fs::write(&target, &bytes).map_err(|e| format!("{}: {e}", target.display()))?;
    if let Err(e) = load_in(folder, &id, 0) {
        let _ = std::fs::remove_file(&target);
        return Err(e);
    }
    Ok(id)
}

/// A name as a file name: letters and digits kept, lower case, the rest one dash
/// (`pywal: lake.jpg` → `pywal-lake-jpg`).
pub(super) fn file_name_of(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_alphanumeric() || c == '_' {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}
