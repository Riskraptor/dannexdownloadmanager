//! gallery-dl itself: its releases and their signature, which releases DDM can drive and what
//! each accepts, the copy to use, and installing DDM's own.

use super::*;

/// gallery-dl's author's signing key (Mike Fährmann, fingerprint
/// 3E09F5908333DD83DBDCE7375680CA389D365A88): the same key on keys.openpgp.org, on his GitHub
/// account and on his Codeberg account. It signs each release's `SHA256SUMS`.
const KEY: &str = include_str!("../../keys/gallery-dl.asc");
/// Where releases come from (Gitea's API, as GitHub's: `tag_name`, `assets`).
const RELEASES: &str = "https://codeberg.org/api/v1/repos/mikf/gallery-dl/releases/latest";

/// gallery-dl's program for this system in its releases. None on macOS (it publishes no build
/// for it: Homebrew's `gallery-dl`, chosen in Helpers, works there) and on Linux other than
/// x86-64 (the same, from the system's packages or pip).
pub fn asset() -> Option<&'static str> {
    if cfg!(windows) {
        Some("gallery-dl.exe")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("gallery-dl.bin")
    } else {
        None
    }
}

/// Whether `sums` carries a valid signature `sig` by gallery-dl's author's key.
pub fn signed_by_gallery_dl(sums: &[u8], sig: &[u8]) -> bool {
    crate::signed_by(KEY, sums, sig)
}

/// The oldest gallery-dl DDM can drive: `--directory` (the files right in the gallery's own
/// folder) came in 1.20.0. Debian 11's 1.17 lacks it; Ubuntu 22.04's 1.20.5 and every later
/// distribution's has it (#236).
pub const OLDEST: &str = "1.20.0";

/// What a gallery-dl release accepts of the options DDM passes, past those every release from
/// [`OLDEST`] has (`--extractor-info`, `--sleep`, `--range`, `--limit-rate`, `--cookies`,
/// `--proxy`, `--ignore-config`). Each release from 1.17 to 1.30 was asked in mdm-lab (#236):
/// argparse refuses an option it doesn't know, so one too many fails the whole download, as
/// `--no-input` did with Ubuntu 24.04's 1.26.9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accepts {
    /// `--no-input` (1.27.1): never a question on the console. Without it the same holds, as
    /// DDM gives it no input to read (`proc::spawn`): a question ends it instead of waiting.
    pub no_input: bool,
    /// `--user-agent` (1.24.0); before it, the same setting as `-o user-agent=…`.
    pub user_agent: bool,
    /// Worth asking for the files' list for DDM's engine (#769, [`listing_args`]): `--print`
    /// came in 1.27.7 (Ubuntu 24.04's 1.26.9 lacks it; before 1.30.0 it still printed the paths
    /// and skipped the files already there, which the listing reads too). The system's copy,
    /// whose version isn't asked, is asked too: one that refuses the options (argparse's exit
    /// code 2) downloads the files itself after all.
    pub listing: bool,
}

impl Accepts {
    /// For `version` as gallery-dl prints it (`1.26.9`, `1.31.0-dev`). A version that can't be
    /// read is taken as a recent one, as before #236. The system's copy (#571), whose version
    /// isn't asked (finding it starts no program), gets what every release DDM drives accepts:
    /// a distribution's may be one of the oldest.
    pub fn of(version: &str) -> Accepts {
        if version == crate::SYSTEM {
            return Accepts {
                no_input: false,
                user_agent: false,
                listing: true,
            };
        }
        let at_least = |v: &str| release(version).is_none_or(|have| Some(have) >= release(v));
        Accepts {
            no_input: at_least("1.27.1"),
            user_agent: at_least("1.24.0"),
            listing: at_least("1.27.7"),
        }
    }
}

/// `1.26.9` as (1, 26, 9): the leading digits of its first three parts (`0-dev` is 0).
fn release(version: &str) -> Option<(u32, u32, u32)> {
    let mut parts = version.trim().trim_start_matches('v').split('.').map(|p| {
        let digits: String = p.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<u32>().ok()
    });
    let major = parts.next()??;
    let minor = parts.next()??;
    Some((major, minor, parts.next().flatten().unwrap_or(0)))
}

/// Whether a gallery-dl of `version` is older than [`OLDEST`] (one that can't be read isn't).
pub fn too_old(version: &str) -> bool {
    release(version).is_some_and(|have| Some(have) < release(OLDEST))
}

/// The gallery-dl to use: the person's own (`chosen`), else DDM's install in `dir`; on Linux
/// and macOS, else the system's (#571, as yt-dlp's: a package manager's or Homebrew's, kept up
/// to date by it). A chosen one too old for DDM ([`too_old`], chosen before #236 checked) is
/// passed over; [`chosen_too_old`] names it, for the Helpers window to say so.
pub fn installed(dir: &Path) -> Option<Installed> {
    let own = chosen::chosen(dir, chosen::Helper::GalleryDl)
        .filter(|mine| !too_old(&mine.version))
        .or_else(|| own(dir));
    #[cfg(unix)]
    return own.or_else(|| crate::system::installed("gallery-dl"));
    #[cfg(not(unix))]
    own
}

/// The person's own gallery-dl when it is too old for DDM, so passed over.
pub fn chosen_too_old(dir: &Path) -> Option<Installed> {
    chosen::chosen(dir, chosen::Helper::GalleryDl).filter(|mine| too_old(&mine.version))
}

fn own(dir: &Path) -> Option<Installed> {
    let text = std::fs::read(dir.join("gallery-dl").join("current.json")).ok()?;
    let i: Installed = serde_json::from_slice(&text).ok()?;
    i.exe.is_file().then_some(i)
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// Install the latest gallery-dl into `dir` unless the installed one is as new, downloaded with
/// DDM's engine (`net`), counted into `progress`. The person's own copy is theirs to update. A
/// system copy doesn't count as installed here: this is the way to DDM's own instead (Helpers,
/// #571), which then wins ([`installed`]).
pub async fn install_latest(
    dir: &Path,
    net: &mdm_engine::Options,
    progress: Option<&crate::update::Progress>,
) -> Result<Installed, Error> {
    if let Some(mine) = chosen::chosen(dir, chosen::Helper::GalleryDl) {
        return Ok(mine);
    }
    let Some(asset) = asset() else {
        return Err(Error::Missing(
            "build for this system: install gallery-dl with the system's packages (Homebrew, pip) and choose it in Helpers".into(),
        ));
    };
    let client = crate::release_client(net, RELEASES)?;
    let body = crate::get_bytes(&client, RELEASES).await?;
    let release: Release =
        serde_json::from_slice(&body).map_err(|e| Error::BadRelease(e.to_string()))?;
    let version = release.tag_name.trim_start_matches('v').to_owned();
    if let Some(current) = own(dir)
        && !crate::newer(&version, &current.version)
    {
        return Ok(current); // never the same again, never older
    }
    let url = |name: &str| {
        release
            .assets
            .iter()
            .find(|a| a.name == name)
            .map(|a| a.browser_download_url.clone())
            .ok_or_else(|| Error::Missing(name.to_owned()))
    };
    let sums = crate::signed_list(
        &client,
        &url("SHA256SUMS")?,
        &url("SHA256SUMS.sig")?,
        signed_by_gallery_dl,
    )
    .await?;
    let expected = crate::sum_for(&sums, asset)
        .ok_or_else(|| Error::Missing(format!("checksum for {asset}")))?;
    let exe_url = url(asset)?;
    let root = dir.join("gallery-dl");
    std::fs::create_dir_all(&root)?;
    // Named by its checksum: one release's cut-off download resumes, never another's.
    let download = root.join(format!(
        "gallery-dl-{}.download",
        hex::encode(&expected[..8])
    ));
    crate::fetch_verified(&exe_url, &download, expected, net, progress).await?;
    let program = std::fs::read(&download)?;
    let _ = std::fs::remove_file(&download);
    if Sha256::digest(&program).as_slice() != expected {
        return Err(Error::BadChecksum);
    }
    crate::put(dir, "gallery-dl", &version, asset, &program, &exe_url)
}
