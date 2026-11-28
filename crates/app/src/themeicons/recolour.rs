//! One-colour icons inked: an SVG's greys drawn in the theme's text colour, a PNG made white to be
//! tinted.

use super::*;

/// A one-colour SVG in `ink` (`#rrggbb`), as GNOME and KDE recolour theirs: each grey it names
/// (`fill`, `stroke`, `color`, in attributes or styles: the icon's ink, whatever shade its
/// author drew it in) becomes the ink, and so does the drawing's default. Its colours (a
/// warning's orange, KDE's highlight blue) stay.
pub(super) fn inked(svg: &[u8], ink: &str) -> Arc<[u8]> {
    let Ok(text) = std::str::from_utf8(svg) else {
        return Arc::from(svg);
    };
    const KEYS: [&str; 7] = [
        "fill=\"",
        "stroke=\"",
        "fill:",
        "stroke:",
        "stop-color=\"",
        "color=\"",
        "color:",
    ];
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    'scan: while let Some(c) = rest.chars().next() {
        for key in KEYS {
            if let Some(after) = rest.strip_prefix(key)
                && let Some((len, grey)) = colour(after)
            {
                out.push_str(key);
                out.push_str(if grey { ink } else { &after[..len] });
                rest = &after[len..];
                continue 'scan;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    // A shape that names no fill is drawn black: the ink is the drawing's default instead.
    if let Some(at) = out.find("<svg")
        && let Some(end) = out[at..].find('>')
        && !out[at..at + end].contains(" fill=")
    {
        out.insert_str(at + 4, &format!(" fill=\"{ink}\""));
    }
    Arc::from(out.into_bytes())
}

/// A one-colour PNG (`<need>-symbolic.png`) made white where it is grey, its transparency
/// kept, so the theme's ink tints it as GNOME and KDE recolour theirs; its colours stay. The
/// bytes as they are when they aren't a PNG.
pub(super) fn whitened(png: &[u8]) -> Arc<[u8]> {
    let Ok(img) = image::load_from_memory_with_format(png, image::ImageFormat::Png) else {
        return Arc::from(png);
    };
    let mut img = img.to_rgba8();
    for px in img.pixels_mut() {
        let [r, g, b, _] = px.0;
        if r.max(g).max(b) - r.min(g).min(b) <= 24 {
            px.0[..3].copy_from_slice(&[255, 255, 255]);
        }
    }
    let mut out = Vec::new();
    match img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png) {
        Ok(()) => Arc::from(out),
        Err(_) => Arc::from(png),
    }
}

/// The colour `s` starts with (`#rgb`, `#rrggbb`, `#rrggbbaa` or a few named inks): its length,
/// and whether it is a grey (its channels within 24 of one another). None for anything else
/// (`none`, `url(#…)`, `currentColor`).
fn colour(s: &str) -> Option<(usize, bool)> {
    if let Some(hex) = s.strip_prefix('#') {
        let n = hex.bytes().take_while(u8::is_ascii_hexdigit).count();
        let ch = |i: usize, w: usize| u8::from_str_radix(&hex[i * w..i * w + w], 16).ok();
        let rgb = match n {
            3 => [ch(0, 1)? * 17, ch(1, 1)? * 17, ch(2, 1)? * 17],
            6 | 8 => [ch(0, 2)?, ch(1, 2)?, ch(2, 2)?],
            _ => return None,
        };
        let spread = rgb.iter().max()? - rgb.iter().min()?;
        return Some((n + 1, spread <= 24));
    }
    ["black", "white", "gray", "grey"]
        .iter()
        .find(|w| s.starts_with(**w))
        .map(|w| (w.len(), true))
}
