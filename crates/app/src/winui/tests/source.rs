//! Checks over the app's source files: no rect mirrored twice, no context call inside the
//! context's own lock, no `let` in an `if` that binds a condition.

/// `r` already gives the screen rect (mirrored in RTL); `rect` around it mirrors it back,
/// so the thing stays at its English place in Arabic (#170: the browser offer window's logo
/// over its subline). No window does that.
#[test]
fn no_rect_is_mirrored_twice() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let twice = ["rect(r(", "rect(winui::r("];
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let Ok(src) = std::fs::read_to_string(&path) else {
            continue;
        };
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
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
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
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let mut src = std::fs::read_to_string(&path).unwrap();
        // Not this test's own patterns.
        if let Some(me) = src.find("fn no_context_call_inside_a_context_lock") {
            src.truncate(me);
        }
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
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        for (n, line) in src.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") || code.contains("fn no_let_in_an_if") {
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
