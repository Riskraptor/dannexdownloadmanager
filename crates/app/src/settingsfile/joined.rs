//! A list of the file's and the same list of this computer's become one: what the file has is
//! added, or replaces the entry for the same thing. Nothing this computer has is lost to a file.

use serde_json::Value;

/// What tells that two entries of a list are for the same thing.
enum By {
    First,
    Field(&'static str),
    Whole,
}

fn by(key: &str) -> Option<By> {
    Some(match key {
        "site_logins" | "conn_exceptions" | "category_dirs" => By::First,
        "site_cookies" => By::Field("site"),
        "search_indexers" => By::Field("url"),
        "builtin_categories" => By::Field("category"),
        "theme_looks" => By::Field("theme"),
        "excluded_addresses" | "ed2k_servers" => By::Whole,
        _ => return None,
    })
}

/// What setting `key` becomes: `said` (the file's), joined to `have` where it is a list whose
/// entries stand on their own.
pub(super) fn joined(key: &str, have: &Value, said: &Value) -> Value {
    let (mine, theirs) = match (have, said) {
        (Value::Array(mine), Value::Array(theirs)) => (mine, theirs),
        (Value::Object(mine), Value::Object(theirs)) if key == "after" => {
            // What happens after the downloads chosen one by one stays this computer's.
            let mut o = theirs.clone();
            if let Some(d) = mine.get("downloads") {
                o.insert("downloads".into(), d.clone());
            }
            return Value::Object(o);
        }
        (Value::String(mine), Value::String(theirs)) if key == "archive_passwords" => {
            return crate::settings::joined_archive_passwords(mine, theirs).into();
        }
        _ => return said.clone(),
    };
    match key {
        "custom_categories" => return numbered(mine, theirs, &["name"]),
        // An account of the same service under the same name is that account.
        "debrid_accounts" => return numbered(mine, theirs, &["service", "user"]),
        // Only the browsers DDM lists here: another one's entry would name no program.
        "browsers" => {
            let mut out = mine.clone();
            for b in &mut out {
                if let Some(t) = theirs.iter().find(|t| t.get(0) == b.get(0)) {
                    *b = t.clone();
                }
            }
            return Value::Array(out);
        }
        _ => {}
    }
    let Some(by) = by(key) else {
        return said.clone();
    };
    let same = |a: &Value, b: &Value| match by {
        By::First => a.get(0).is_some() && a.get(0) == b.get(0),
        By::Field(f) => a.get(f).is_some() && a.get(f) == b.get(f),
        By::Whole => a == b,
    };
    let mut out = mine.clone();
    for t in theirs {
        match out.iter_mut().find(|m| same(m, t)) {
            Some(m) => *m = t.clone(),
            None => out.push(t.clone()),
        }
    }
    Value::Array(out)
}

/// Entries with a number of their own (`id`), joined by what `fields` say: others refer to them
/// by that number (a download to its category), so one here keeps its and a new one gets the next.
fn numbered(mine: &[Value], theirs: &[Value], fields: &[&str]) -> Value {
    let said = |v: &Value| -> Vec<String> {
        fields
            .iter()
            .map(|f| match v.get(f) {
                Some(Value::String(s)) => s.to_lowercase(),
                Some(v) => v.to_string(),
                None => String::new(),
            })
            .collect()
    };
    let id = |v: &Value| v.get("id").and_then(Value::as_u64).unwrap_or(0);
    let mut out = mine.to_vec();
    for t in theirs {
        let what = said(t);
        let mut t = t.clone();
        let Some(o) = t.as_object_mut() else { continue };
        if what.iter().all(String::is_empty) {
            continue;
        }
        let here = out.iter().position(|m| said(m) == what);
        let number = match here {
            Some(i) => id(&out[i]),
            None => out.iter().map(id).max().unwrap_or(0) + 1,
        };
        o.insert("id".into(), number.into());
        match here {
            Some(i) => out[i] = t,
            None => out.push(t),
        }
    }
    Value::Array(out)
}
