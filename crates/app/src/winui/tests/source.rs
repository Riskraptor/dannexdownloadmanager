//! Checks over the app's source files: no rect mirrored twice, no context call inside the
//! context's own lock, no `let` in an `if` that binds a condition. Every file of `src`, the
//! module folders' too (a module's parts moved into its folder were once out of their reach),
//! but not the tests: their own code asks the context freely.

use std::path::{Path, PathBuf};

/// Every `.rs` file under `src` and its folders, but test files (`tests.rs`, a `tests` folder),
/// with its text.
fn app_sources() -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if path.is_dir() {
                if name != "tests" && name != "e2e" {
                    walk(&path, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs") && name != "tests.rs" {
                out.push((path.clone(), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
    assert!(out.len() > 300, "the app's files: {}", out.len());
    out
}

/// `r` already gives the screen rect (mirrored in RTL); `rect` around it mirrors it back,
/// so the thing stays at its English place in Arabic (#170: the browser offer window's logo
/// over its subline). No window does that.
#[test]
fn no_rect_is_mirrored_twice() {
    let twice = ["rect(r(", "rect(winui::r("];
    let mut found = Vec::new();
    for (path, src) in app_sources() {
        for (n, line) in src.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            if twice.iter().any(|t| code.contains(t)) && !code.contains("\"rect(") {
                found.push(format!("{}:{}", path.display(), n + 1));
            }
        }
    }
    assert!(found.is_empty(), "rect(r(...)) mirrors twice: {found:?}");
}

#[test]
/// egui's context locks itself for `data`, `memory`, `input` and their `_mut`s: asking it
/// again inside one (`ctx.viewport_id()` to build a key) deadlocks the app at once. The
/// key is worked out first; this keeps it so in every file of the app.
fn no_context_call_inside_a_context_lock() {
    let opens = [
        ".data(|",
        ".data_mut(|",
        ".memory(|",
        ".memory_mut(|",
        ".input(|",
        ".input_mut(|",
        ".options(|",
        ".options_mut(|",
        ".fonts(|",
        ".fonts_mut(|",
    ];
    // What asks the context again: its own methods, and a Response's that read its memory
    // (`d.insert_temp(key, resp.has_focus())` froze every editable drop-down as it took the
    // focus: 0.2.2's Add URL).
    let inner = [
        "ctx()",
        ".viewport_id()",
        ".cumulative_pass_nr()",
        "_key(ctx",
        "_key(ui",
        "_key(&",
        ".has_focus()",
        ".gained_focus()",
        ".lost_focus()",
        ".request_focus()",
        ".surrender_focus()",
        "ui.data(",
        "ui.data_mut(",
        "ui.memory(",
        "ui.memory_mut(",
        "ui.input(",
        "ui.input_mut(",
        "keyboard_in_use(",
        "widget_id(",
    ];
    let mut found = Vec::new();
    for (path, src) in app_sources() {
        for open in opens {
            let mut from = 0;
            while let Some(at) = src[from..].find(open) {
                let start = from + at + open.len() - 2; // the "(" of the call
                let mut depth = 0;
                let mut end = start;
                for (k, c) in src[start..].char_indices() {
                    match c {
                        '(' => depth += 1,
                        ')' => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        end = start + k;
                        break;
                    }
                }
                let body = &src[start..end];
                if inner.iter().any(|i| body.contains(i)) {
                    let line = src[..start].lines().count();
                    found.push(format!("{}:{line}", path.display()));
                }
                from = end.max(start + 1);
            }
        }
    }
    assert!(
        found.is_empty(),
        "context asked inside its own lock: {found:?}"
    );
}

#[test]
fn no_let_in_an_if_binds_a_condition() {
    // `if a && let x = b && c` binds `b` alone and makes `c` a condition of the `if`: 0.2.3's
    // toolbar bound `on_arrow = dropdown && <pointer past the button>`, and only its arrows
    // ever clicked. Such a value is computed before the `if`.
    let mut found = Vec::new();
    for (path, src) in app_sources() {
        for (n, line) in src.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            // `let <name> = <expr> &&…` / `||…` after an `if` or `&&` on the same line.
            for lead in ["if let ", "&& let "] {
                if let Some(at) = code.find(lead) {
                    let rest = &code[at + lead.len()..];
                    if let Some(eq) = rest.find(" = ")
                        && rest[..eq].chars().all(|c| c.is_alphanumeric() || c == '_')
                        && (rest[eq..].contains(" && ") || rest[eq..].contains(" || "))
                    {
                        found.push(format!("{}:{}", path.display(), n + 1));
                    }
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "a let in an if binds only up to its &&: {found:?}"
    );
}
