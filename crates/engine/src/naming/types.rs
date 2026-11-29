//! A file's type (its `Content-Type`) in its name, as browsers do: an address like
//! `https://host/d/abc123`, or a server's name without an extension, gives a file named `abc123`
//! that no program opens; sent as an APK it is `abc123.apk`. A server script's name
//! (`download.php?id=7`) is the script's, not the file's: sent as a ZIP it is `download.zip`.

/// The usual extension of a file of MIME type `mime` (its parameters ignored), None for a type
/// that tells nothing of the file (`application/octet-stream`, an unknown one).
pub fn ext_of_type(mime: &str) -> Option<&'static str> {
    let m = mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    Some(match m.as_str() {
        // Programs and packages.
        "application/vnd.android.package-archive" => "apk",
        "application/x-msdownload"
        | "application/x-msdos-program"
        | "application/x-ms-dos-executable"
        | "application/vnd.microsoft.portable-executable"
        | "application/x-dosexec" => "exe",
        "application/x-msi" | "application/x-ms-installer" | "application/x-ole-storage" => "msi",
        "application/x-apple-diskimage" => "dmg",
        "application/vnd.debian.binary-package" | "application/x-debian-package" => "deb",
        "application/x-rpm" | "application/x-redhat-package-manager" => "rpm",
        "application/x-iso9660-image" => "iso",
        "application/java-archive" | "application/x-java-archive" => "jar",
        "application/x-bittorrent" => "torrent",
        "application/metalink4+xml" => "meta4",
        "application/x-appimage" | "application/vnd.appimage" => "AppImage",
        // Archives.
        "application/zip" | "application/x-zip-compressed" | "application/x-zip" => "zip",
        "application/vnd.rar" | "application/x-rar-compressed" | "application/x-rar" => "rar",
        "application/x-7z-compressed" => "7z",
        "application/gzip" | "application/x-gzip" => "gz",
        "application/x-tar" => "tar",
        "application/x-bzip2" => "bz2",
        "application/x-xz" => "xz",
        "application/zstd" => "zst",
        // Documents.
        "application/pdf" => "pdf",
        "application/epub+zip" => "epub",
        "application/x-mobipocket-ebook" => "mobi",
        "application/msword" => "doc",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.ms-excel" => "xls",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.ms-powerpoint" => "ppt",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/vnd.oasis.opendocument.text" => "odt",
        "application/vnd.oasis.opendocument.spreadsheet" => "ods",
        "application/vnd.oasis.opendocument.presentation" => "odp",
        "application/rtf" | "text/rtf" => "rtf",
        "text/plain" => "txt",
        "text/csv" => "csv",
        "text/html" => "html",
        "application/json" => "json",
        "application/xml" | "text/xml" => "xml",
        "text/calendar" => "ics",
        "text/vcard" => "vcf",
        // Pictures.
        "image/jpeg" | "image/pjpeg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/avif" => "avif",
        "image/heic" => "heic",
        "image/svg+xml" => "svg",
        "image/bmp" => "bmp",
        "image/tiff" => "tif",
        "image/x-icon" | "image/vnd.microsoft.icon" => "ico",
        // Sound.
        "audio/mpeg" | "audio/mp3" | "audio/mpeg3" | "audio/x-mpeg" => "mp3",
        "audio/mp4" | "audio/x-m4a" | "audio/m4a" => "m4a",
        "audio/aac" | "audio/x-aac" => "aac",
        "audio/ogg" | "audio/vorbis" => "ogg",
        "audio/opus" => "opus",
        "audio/wav" | "audio/x-wav" | "audio/wave" => "wav",
        "audio/flac" | "audio/x-flac" => "flac",
        "audio/webm" => "weba",
        "audio/x-ms-wma" => "wma",
        "audio/midi" | "audio/x-midi" => "mid",
        // Video.
        "video/mp4" | "video/x-m4v" => "mp4",
        "video/webm" => "webm",
        "video/x-matroska" => "mkv",
        "video/quicktime" => "mov",
        "video/x-msvideo" => "avi",
        "video/mpeg" => "mpg",
        "video/mp2t" => "ts",
        "video/3gpp" => "3gp",
        "video/x-flv" => "flv",
        "video/x-ms-wmv" => "wmv",
        "application/vnd.apple.mpegurl" | "application/x-mpegurl" | "audio/mpegurl" => "m3u8",
        "application/dash+xml" => "mpd",
        // Fonts.
        "font/ttf" | "application/x-font-ttf" => "ttf",
        "font/otf" => "otf",
        "font/woff" => "woff",
        "font/woff2" => "woff2",
        _ => return None,
    })
}

/// A server's scripts and pages: what the address of a script that sends a file ends with
/// (`download.php?id=7`, `get.aspx`), never the file's own extension.
const SCRIPTS: [&str; 20] = [
    "php", "php3", "php4", "php5", "phtml", "asp", "aspx", "ashx", "axd", "jsp", "jspx", "do",
    "action", "cgi", "pl", "cfm", "htm", "html", "shtml", "xhtml",
];

/// The extension of `name`: the word after its last dot, when it is one (1 to 9 letters or
/// digits, with a letter in it or three digits: `.001`, a split archive's part); `v1.2` and
/// `Song 2.0` have none.
fn ext_of(name: &str) -> Option<&str> {
    let (stem, ext) = name.rsplit_once('.')?;
    let word = !stem.trim().is_empty()
        && (1..=9).contains(&ext.len())
        && ext.chars().all(|c| c.is_ascii_alphanumeric());
    let named = ext.chars().any(|c| c.is_ascii_alphabetic()) || ext.len() == 3;
    (word && named).then_some(ext)
}

/// `name` (the server's or the address's, already a safe file name) with the extension of its
/// file's type `mime` when it has none (`abc123` sent as an APK: `abc123.apk`), or a server
/// script's or page's in its place (`download.php` sent as a ZIP: `download.zip`). Any other is
/// kept: the name's own word is trusted over a type servers often get wrong (`.mkv` sent as
/// `video/mp4`).
pub fn typed(name: &str, mime: Option<&str>) -> String {
    let Some(want) = mime.and_then(ext_of_type) else {
        return name.to_owned();
    };
    match ext_of(name) {
        None => format!("{name}.{want}"),
        Some(ext) if ext.eq_ignore_ascii_case(want) => name.to_owned(),
        Some(ext) if SCRIPTS.iter().any(|s| s.eq_ignore_ascii_case(ext)) => {
            format!("{}.{want}", &name[..name.len() - ext.len() - 1])
        }
        Some(_) => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_without_an_extension_takes_its_types() {
        let apk = Some("application/vnd.android.package-archive");
        assert_eq!(typed("abc123", apk), "abc123.apk");
        assert_eq!(
            typed("abc123", Some("Application/PDF; charset=binary")),
            "abc123.pdf"
        );
        assert_eq!(typed("v1.2", Some("application/zip")), "v1.2.zip");
        assert_eq!(typed("Song 2.0", Some("audio/mpeg")), "Song 2.0.mp3");
        assert_eq!(typed(".hidden", Some("text/plain")), ".hidden.txt");
    }

    #[test]
    fn a_scripts_name_gives_way_to_the_files_type() {
        assert_eq!(
            typed("download.php", Some("application/zip")),
            "download.zip"
        );
        assert_eq!(typed("get.ASPX", Some("video/mp4")), "get.mp4");
        assert_eq!(typed("file.html", Some("application/pdf")), "file.pdf");
        // A page that is a page stays one.
        assert_eq!(typed("index.html", Some("text/html")), "index.html");
    }

    #[test]
    fn the_names_own_extension_is_kept() {
        assert_eq!(typed("movie.mkv", Some("video/mp4")), "movie.mkv");
        assert_eq!(
            typed("setup.exe", Some("application/octet-stream")),
            "setup.exe"
        );
        assert_eq!(
            typed("archive.7z.001", Some("application/x-7z-compressed")),
            "archive.7z.001"
        );
        assert_eq!(typed("Report.PDF", Some("application/pdf")), "Report.PDF");
        // A type that says nothing, or none: as it was.
        assert_eq!(typed("abc123", Some("application/octet-stream")), "abc123");
        assert_eq!(typed("abc123", None), "abc123");
        assert_eq!(typed("abc123", Some("")), "abc123");
    }
}
