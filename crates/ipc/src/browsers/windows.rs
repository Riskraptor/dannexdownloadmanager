//! Windows' side of the table: which browser a program is, where the browsers' own setups put
//! it, and where each keeps its data.

use std::path::{Path, PathBuf};

/// The programs of the browsers in the table, with the folder that tells apart those that share
/// a program's name (Chrome, Chromium and Helium all install a `chrome.exe`).
pub const WINDOWS_PROGRAMS: &[(&str, Option<&str>, &str)] = &[
    ("chrome.exe", Some(r"\google\chrome\"), "Google Chrome"),
    ("chrome.exe", Some(r"\imput\helium\"), "Helium"),
    ("chrome.exe", Some(r"\chromium\"), "Chromium"),
    ("msedge.exe", None, "Microsoft Edge"),
    ("brave.exe", None, "Brave"),
    ("vivaldi.exe", None, "Vivaldi"),
    ("opera.exe", None, "Opera"),
    ("thorium.exe", None, "Thorium"),
    ("dia.exe", Some(r"\thebrowsercompany.dia_"), "Dia"),
    ("firefox.exe", None, "Mozilla Firefox"),
    ("zen.exe", None, "Zen Browser"),
    ("librewolf.exe", None, "LibreWolf"),
    ("floorp.exe", None, "Floorp"),
    ("waterfox.exe", None, "Waterfox"),
];

/// Where the browsers' own setups put their program, under each of [`program_bases`], and the
/// name each has in DDM. A browser is found here when it is in no list of Windows' (a setup that
/// wrote nothing there, or a list another program cleaned); a channel (Beta, Dev, Canary) and a
/// browser built on another are told apart by their folder.
pub const WINDOWS_PLACES: &[(&str, &str)] = &[
    (r"Google\Chrome\Application\chrome.exe", "Google Chrome"),
    (
        r"Google\Chrome Beta\Application\chrome.exe",
        "Google Chrome Beta",
    ),
    (
        r"Google\Chrome Dev\Application\chrome.exe",
        "Google Chrome Dev",
    ),
    (
        r"Google\Chrome SxS\Application\chrome.exe",
        "Google Chrome Canary",
    ),
    (r"Microsoft\Edge\Application\msedge.exe", "Microsoft Edge"),
    (
        r"Microsoft\Edge Beta\Application\msedge.exe",
        "Microsoft Edge Beta",
    ),
    (
        r"Microsoft\Edge Dev\Application\msedge.exe",
        "Microsoft Edge Dev",
    ),
    (
        r"Microsoft\Edge SxS\Application\msedge.exe",
        "Microsoft Edge Canary",
    ),
    (
        r"BraveSoftware\Brave-Browser\Application\brave.exe",
        "Brave",
    ),
    (
        r"BraveSoftware\Brave-Browser-Beta\Application\brave.exe",
        "Brave Beta",
    ),
    (
        r"BraveSoftware\Brave-Browser-Nightly\Application\brave.exe",
        "Brave Nightly",
    ),
    (
        r"BraveSoftware\Brave-Origin\Application\brave.exe",
        "Brave Origin",
    ),
    (r"Vivaldi\Application\vivaldi.exe", "Vivaldi"),
    (r"Opera\opera.exe", "Opera"),
    (r"Opera\launcher.exe", "Opera"),
    (r"Opera GX\opera.exe", "Opera GX"),
    (r"Opera GX\launcher.exe", "Opera GX"),
    (r"Opera beta\opera.exe", "Opera beta"),
    (r"Opera beta\launcher.exe", "Opera beta"),
    (r"Opera developer\opera.exe", "Opera developer"),
    (r"Opera developer\launcher.exe", "Opera developer"),
    (r"imput\Helium\Application\chrome.exe", "Helium"),
    (r"Chromium\Application\chrome.exe", "Chromium"),
    (r"Thorium\Application\thorium.exe", "Thorium"),
    (
        r"Yandex\YandexBrowser\Application\browser.exe",
        "Yandex Browser",
    ),
    (r"CocCoc\Browser\Application\browser.exe", "Cốc Cốc"),
    (r"Naver\Naver Whale\Application\whale.exe", "Naver Whale"),
    (r"Perplexity\Comet\Application\comet.exe", "Comet"),
    (r"Supermium\Application\chrome.exe", "Supermium"),
    (r"CentBrowser\Application\chrome.exe", "Cent Browser"),
    (r"CentBrowser\chrome.exe", "Cent Browser"),
    (r"Mozilla Firefox\firefox.exe", "Mozilla Firefox"),
    (
        r"Firefox Developer Edition\firefox.exe",
        "Firefox Developer Edition",
    ),
    (r"Firefox Nightly\firefox.exe", "Firefox Nightly"),
    // The Microsoft Store's Firefox: its alias, the only file of it a program may start.
    (r"Microsoft\WindowsApps\firefox.exe", "Mozilla Firefox"),
    (r"Zen Browser\zen.exe", "Zen Browser"),
    (r"LibreWolf\librewolf.exe", "LibreWolf"),
    (r"Ablaze Floorp\floorp.exe", "Floorp"),
    (r"Waterfox\waterfox.exe", "Waterfox"),
];

/// The folders programs are installed in: everyone's two, this user's, and the one under it
/// setups that need no administrator use.
pub fn program_bases(
    program_files: &[PathBuf],
    local: Option<&Path>,
) -> impl Iterator<Item = PathBuf> {
    program_files
        .iter()
        .cloned()
        .chain(local.map(Path::to_path_buf))
        .chain(local.map(|l| l.join("Programs")))
        .collect::<Vec<_>>()
        .into_iter()
}

/// The browser `program` (a full path) is, by its file name and folder; none for a program not
/// in the table (or a `chrome.exe` in another folder).
pub fn windows_named(program: &str) -> Option<&'static str> {
    let lower = program.to_lowercase().replace('/', r"\");
    let placed = WINDOWS_PLACES.iter().find(|(place, _)| {
        lower
            .strip_suffix(&place.to_lowercase())
            .is_some_and(|base| base.ends_with('\\'))
    });
    if let Some((_, name)) = placed {
        return Some(name);
    }
    let file = lower.rsplit('\\').next().unwrap_or(&lower);
    WINDOWS_PROGRAMS
        .iter()
        .find(|(exe, folder, _)| *exe == file && folder.is_none_or(|f| lower.contains(f)))
        .map(|(_, _, name)| *name)
}

/// The program a `shell\open\command` value starts (`"C:\…\zen.exe" -osint -url "%1"` or
/// unquoted `C:\…\x.exe %1`).
pub fn command_program(command: &str) -> Option<String> {
    let c = command.trim();
    let program = if let Some(rest) = c.strip_prefix('"') {
        rest.split('"').next()?
    } else {
        // Found in the text as it is: lower-casing some letters changes their length.
        let end = c
            .as_bytes()
            .windows(4)
            .position(|w| w.eq_ignore_ascii_case(b".exe"))?
            + 4;
        c.get(..end)?
    };
    let program = program.trim();
    (!program.is_empty()).then(|| program.to_owned())
}

/// Windows lists Internet Explorer as a browser; it can't run the extension.
pub fn windows_can_run_extension(program: &str) -> bool {
    !program.to_lowercase().ends_with("iexplore.exe")
}

/// The folders where the browser `program` may keep its data, the likeliest first (the caller
/// takes those that are there): `local` and `roaming` are this user's `%LOCALAPPDATA%` and
/// `%APPDATA%`.
///
/// Chromium's rule: `…\<company>\<product>\Application\x.exe` keeps its data in
/// `%LOCALAPPDATA%\<company>\<product>\User Data`, wherever the program itself is, and one
/// installed for a folder of its own (Vivaldi's standalone install) in the `User Data` beside
/// `Application`. Opera's and Firefox's family have folders of their own, and a portable copy
/// (PortableApps' layout) keeps everything in its `Data\profile`.
pub fn windows_data_dirs(program: &Path, local: &Path, roaming: &Path) -> Vec<PathBuf> {
    let text = program.to_string_lossy().replace('/', r"\");
    let lower = text.to_lowercase();
    let mut parts: Vec<&str> = text.split('\\').filter(|p| !p.is_empty()).collect();
    let file = parts.pop().unwrap_or_default().to_lowercase();
    // Parts of the folder `n` levels up from the program, as a path.
    let up = |n: usize| -> Option<PathBuf> {
        let mut p = program;
        for _ in 0..=n {
            p = p.parent()?;
        }
        Some(p.to_path_buf())
    };
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    // A portable copy: `<its folder>\App\<program's folder>\x.exe` and `<its folder>\Data\profile`.
    if parts.len() >= 2 && parts[parts.len() - 2].eq_ignore_ascii_case("App") {
        if let Some(root) = up(2) {
            push(root.join("Data").join("profile"));
        }
        return out;
    }
    let gecko = match file.as_str() {
        "firefox.exe" => Some(r"Mozilla\Firefox"),
        "zen.exe" => Some("zen"),
        "librewolf.exe" => Some("librewolf"),
        "floorp.exe" => Some("Floorp"),
        "waterfox.exe" => Some("Waterfox"),
        _ => None,
    };
    if let Some(folder) = gecko {
        push(join_windows(roaming, folder));
        if file == "firefox.exe" {
            // The Microsoft Store's Firefox sees its own copy of %APPDATA%.
            push(join_windows(
                local,
                r"Packages\Mozilla.Firefox_n80bbvh6b1yt2\LocalCache\Roaming\Mozilla\Firefox",
            ));
        }
        return out;
    }
    if file == "opera.exe" || (file == "launcher.exe" && lower.contains(r"\opera")) {
        // A USB install keeps its profile beside the program.
        if let Some(dir) = up(0) {
            push(dir.join("profile").join("data"));
        }
        let folder = if lower.contains(r"\opera gx") {
            "Opera GX Stable"
        } else if lower.contains(r"\opera beta") {
            "Opera Next"
        } else if lower.contains(r"\opera developer") {
            "Opera Developer"
        } else {
            "Opera Stable"
        };
        push(roaming.join("Opera Software").join(folder));
        return out;
    }
    if parts
        .last()
        .is_some_and(|p| p.eq_ignore_ascii_case("Application"))
    {
        parts.pop();
        if let Some(beside) = up(1) {
            push(beside.join("User Data"));
        }
        if let Some(product) = parts.pop() {
            if let Some(company) = parts.pop() {
                push(local.join(company).join(product).join("User Data"));
            }
            push(local.join(product).join("User Data"));
        }
    } else if let Some(dir) = up(0) {
        push(dir.join("User Data"));
    }
    out
}

/// `base` and a folder written with Windows' slashes (the tests run on every system).
fn join_windows(base: &Path, folder: &str) -> PathBuf {
    folder
        .split('\\')
        .fold(base.to_path_buf(), |p, f| p.join(f))
}
