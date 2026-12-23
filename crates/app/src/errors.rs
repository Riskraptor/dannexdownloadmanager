//! Why a download failed, in the interface language (every visible text goes through the
//! catalog; D-019). The engine's own English (`Display`) stays for the command line and the
//! event log. Every engine error is named here, so a new one can't reach the list untranslated.
//! Data inside a message (status codes, paths, sizes) goes in as isolates (crate::i18n::fmt).

use mdm_engine::{CertFault, DnsError, Error, NetKind, Refusal};

use crate::i18n::{fmt, ltr, t};

/// The sentence the list, the progress window and Properties show for a download's own failure
/// `e`: [`describe`]'s, pointing at what the window offers for it where it offers something.
pub fn describe_download(e: &Error) -> String {
    match e {
        // A row the bot check refused offers "Download with the browser" (crate::handback).
        Error::BotCheck => {
            // i18n: why a download failed: the site's bot check (Cloudflare) lets browsers through, not programs; "Download with the browser" is the name of the button in the download's progress window and of the item in its right-click menu that opens it in the browser (translate it as they are)
            t("this site lets only browsers through; use \"Download with the browser\"").to_owned()
        }
        e => describe(e),
    }
}

/// The sentence for `e` where nothing is offered for it (a look at an address in Download File
/// Info, the Link grabber); a download's own: [`describe_download`].
pub fn describe(e: &Error) -> String {
    match e {
        Error::Http(h) => http(h),
        Error::Status(s) => fmt(
            t("the server answered {status}"),
            &[("status", &ltr(&s.to_string()))],
        ),
        // i18n: why a download failed: the site's bot check (Cloudflare) lets browsers through, not programs. Alt+click: the link clicked with the Alt key held, which leaves the download to the browser
        Error::BotCheck => t("this site lets only browsers through; Alt+click the link").to_owned(),
        Error::Throttled(s, _) => fmt(
            t("the server is busy ({status}); try again later"),
            &[("status", &ltr(&s.to_string()))],
        ),
        Error::BadRange(what) => fmt(
            t("the server sent an unexpected part of the file ({detail})"),
            &[("detail", &ltr(what))],
        ),
        Error::ShortBody => t("the connection closed before the part was complete").to_owned(),
        Error::FileChanged => t("the file changed on the server").to_owned(),
        Error::NoRanges => {
            t("the server can't send parts of the file, so it can't be resumed").to_owned()
        }
        Error::BadState(what) => fmt(t("cannot resume: {detail}"), &[("detail", &ltr(what))]),
        Error::Io(io) => fmt(
            t("disk error: {error}"),
            &[("error", &os_text(&io.to_string()))],
        ),
        Error::NoSpaceLeft {
            needed,
            free,
            others,
        } => fmt(
            // i18n: why a download didn't start: the drive has {free} free, but the downloads running now still need {others} of it
            t(
                "not enough disk space: {needed} needed, {free} free, of which the downloads under way still need {others}",
            ),
            &[
                ("needed", &crate::model::size(*needed)),
                ("free", &crate::model::size(*free)),
                ("others", &crate::model::size(*others)),
            ],
        ),
        Error::NoSpace { needed, free } => fmt(
            t("not enough disk space: {needed} needed, {free} free"),
            &[
                ("needed", &crate::model::size(*needed)),
                ("free", &crate::model::size(*free)),
            ],
        ),
        Error::DiskFull => t("the disk is full").to_owned(),
        Error::TooBigForDrive { size, file_system } => fmt(
            t("{size} is too big for this {file_system} drive (files up to 4 GB)"),
            &[
                ("size", &crate::model::size(*size)),
                ("file_system", &ltr(file_system)),
            ],
        ),
        Error::Cancelled => t("cancelled").to_owned(),
        Error::Adapter(e) => adapter(e),
        Error::InUse(path) => fmt(
            t("already being downloaded: {path}"),
            &[("path", &ltr(&path.display().to_string()))],
        ),
        Error::DestinationUnavailable(path) => fmt(
            t("the folder {path} is not available (drive removed or network share offline?)"),
            &[("path", &ltr(&path.display().to_string()))],
        ),
        Error::DriveGone => t("the drive or network share is no longer available").to_owned(),
        Error::PathTooLong(path) => fmt(
            t("the path is too long for Windows: {path}"),
            &[("path", &ltr(&path.display().to_string()))],
        ),
        Error::GotWebPage => t(
            "the server sent a web page instead of the file (sign-in needed or the link expired?)",
        )
        .to_owned(),
        // i18n: a download's error: a few words of the site's came where a film or an archive was expected ("this link has expired", an error code); {message} is what it wrote, left as sent
        Error::GotMessage(said) => fmt(
            t("the site sent a message instead of the file: {message}"),
            &[("message", &ltr(said))],
        ),
        // i18n: a download's error, rarely seen: its address answered with a video stream's playlist instead of a file; DDM then downloads it as a video by itself
        Error::GotStream => t("the address is a video stream's playlist, not a file").to_owned(),
        Error::RangesUnavailable => t("the server did not send the requested part").to_owned(),
        Error::LinkExpired => {
            t("the download link has expired (refresh the download address)").to_owned()
        }
        Error::SlowConnection => {
            t("much slower than the other connections; reconnecting").to_owned()
        }
        // i18n: a connection's state: one of a Metalink's servers failed, and the connection asks the next server
        Error::MirrorDropped => t("a mirror failed; asking the next source").to_owned(),
        // i18n: a connection's state: closed so that another download can have one from a server that allows only a few
        Error::GaveWay => t("given up for another download from the same server").to_owned(),
        Error::ChecksumMismatch(algorithm) => fmt(
            t("the file's {algorithm} checksum doesn't match (the data is kept; redownload it)"),
            &[("algorithm", &ltr(algorithm))],
        ),
        Error::FtpReply { code, text } => fmt(
            // i18n: {code} is the FTP server's reply number (such as 550), {reply} the words it sent with it (left as sent)
            t("the FTP server answered {code} {reply}"),
            &[("code", &ltr(&code.to_string())), ("reply", &ltr(text))],
        ),
        Error::Refused(r) => refusal(r),
        Error::NoCertificates => {
            // i18n: a download's error on a computer (a minimal Linux) without the certificates that secure connections check servers with; "ca-certificates" is the package's name, left as is
            t("this computer has no certificates to check the server with: install the ca-certificates package, then try again").to_owned()
        }
        Error::Name(e) => name(e),
        Error::Certificate { host, fault } => certificate(host, fault),
        Error::Net { kind, cause } => {
            let what = match kind {
                NetKind::Connect => t("cannot connect to the server"),
                NetKind::Timeout => t("the server did not answer in time"),
                NetKind::Lost => t("the connection was lost while receiving data"),
                // i18n: an FTPS (or other TLS) connection could not be secured
                NetKind::Tls => t("the secure connection failed"),
            };
            let cause = os_text(cause);
            if cause.is_empty() {
                what.to_owned()
            } else {
                fmt(
                    t("{problem} ({cause})"),
                    &[("problem", what), ("cause", &cause)],
                )
            }
        }
    }
}

/// A site's refusal to give the file (Google Drive, #34), with what to do about it.
/// A debrid service's refusal (#44), `{service}` its name ("Real-Debrid").
pub fn service(service: &str, fault: &mdm_engine::ServiceFault) -> String {
    use mdm_engine::ServiceFault as F;
    let text = match fault {
        // i18n: a download's error through a debrid account (Real-Debrid…): its sign-in no longer works
        F::SignIn => t("{service}: sign in again (Options → Accounts)"),
        // i18n: a debrid service's error: it wants the user to allow this computer (it sent an email)
        F::NeedsApproval => t("{service} asks you to allow this computer first: see its email"),
        // i18n: a debrid service's error: the account is locked, banned or not activated
        F::AccountBlocked => t("{service}: the account is locked or not activated"),
        // i18n: a debrid service's error: the account has no premium (or it ended)
        F::NotPremium => t("{service}: this needs a premium account"),
        // i18n: a debrid service's error: it can't reach the file's host now; DDM retries later
        F::HostDown => {
            t("{service} can't reach this file host right now; DDM will try again later")
        }
        // i18n: a debrid service's error: the account's limit (traffic) for this host is used up
        F::LimitReached => t("{service}: your limit for this file host is used up for now"),
        // i18n: a debrid service's error: too many downloads at once through the account
        F::TooManyActive => {
            t("{service}: too many downloads at once through your account; DDM will try again")
        }
        // i18n: a debrid service's error: it refuses this computer's address (a VPN or a server address)
        F::IpRefused => t("{service} refuses this connection (a VPN or server address?)"),
        // i18n: a debrid service's error: the file is gone from its host
        F::FileUnavailable => t("{service}: the file is gone or unavailable on the file host"),
        // i18n: a debrid service's error: it won't give this file (not allowed)
        F::FileRefused => t("{service} won't give this file"),
        // i18n: a debrid service's error: the file has a password
        F::PasswordNeeded => t("{service}: this file is password-protected"),
        // i18n: a debrid service's error: too many requests; DDM waits and retries
        F::TooManyRequests(_) => t("{service} asks to slow down; DDM will try again in a minute"),
        // i18n: a debrid service's error: it isn't answering
        F::ServiceDown => t("{service} is not responding; try again later"),
        // i18n: a debrid service's error: it can't get the torrent sent to it (nobody shares it any more, or its magnet link can't be read)
        F::TorrentUnavailable => {
            t("{service} can't get this torrent: nobody shares it, or its link can't be read")
        }
        // i18n: a debrid service's error: the torrent sent to it is done there, but it lists no files to download; it is still at the service, and Resume asks for them again
        F::NoFiles => {
            t("{service} says the torrent is ready, but gives no files for it: resume it later")
        }
        F::UnsafeName(name) => {
            return fmt(
                // i18n: a torrent through a debrid service: one of its files has a name that would be written outside its folder; nothing was written. {name} the file's name as the service gave it
                t("A file of this torrent can't be saved safely: {name}"),
                &[("name", &ltr(name))],
            );
        }
        F::Other(message) => {
            return fmt(
                // i18n: a debrid service's error in its own words (English); {service} its name
                t("{service}: {message}"),
                &[("service", service), ("message", &ltr(message))],
            );
        }
    };
    fmt(text, &[("service", service)])
}

fn refusal(r: &Refusal) -> String {
    match r {
        Refusal::Drive { message } => fmt(
            // i18n: a download's error; {message} = Google Drive's own explanation, in the language Google chose (often: too many people downloaded the file lately)
            t(
                "Google Drive won't give this file now: {message} (signing in to Google in your browser often helps; otherwise, try again later)",
            ),
            &[("message", &ltr(message))],
        ),
        Refusal::SignIn => {
            // i18n: a download's error: a Google Drive file that isn't shared with everyone
            t("this Google Drive file needs you to sign in: sign in to Google in your browser, then download it from there")
                .to_owned()
        }
        Refusal::NoAccess => {
            // i18n: a download's error: the signed-in Google account may not download this Drive file
            t("your Google account has no access to this file, or its owner turned off downloading")
                .to_owned()
        }
        Refusal::Folder => {
            // i18n: a download's error: the address is a Google Drive folder, which isn't one file
            t("this is a Google Drive folder, not a file").to_owned()
        }
        Refusal::NeedsBrowser { site } => fmt(
            // i18n: a download's error: the address is a site's web page that needs a browser, not the file; {site} = the site's name (gofile)
            t(
                "this {site} link is a web page, not the file: open it in your browser and download from there",
            ),
            &[("site", &ltr(site))],
        ),
        Refusal::Service { service, fault } => self::service(service, fault),
    }
}

/// Why a torrent couldn't be listed or added, in the interface language. librqbit's own errors
/// (`Engine`) come in its English.
pub fn torrent(e: &mdm_torrent::TorrentError) -> String {
    use mdm_torrent::TorrentError as E;
    match e {
        E::NotATorrent => t("this is not a magnet link or a .torrent file").to_owned(),
        E::MetadataTimeout => t("no peer sent the torrent's file list in time").to_owned(),
        // i18n: error when adding a torrent: a BitTorrent v2-only torrent or magnet link (BEP 52), which DDM's torrent engine doesn't read; a hybrid one (v1 and v2) works
        E::V2Only => t(
            "this is a BitTorrent v2-only torrent, which DDM can't download yet (a hybrid v1 and v2 torrent works)",
        )
        .to_owned(),
        E::Unknown => t("this torrent is not in the list").to_owned(),
        // i18n: an error: DDM's torrent engine stopped while a magnet link's file list was looked up (DDM is closing)
        E::Stopped => t("the torrent engine was stopped").to_owned(),
        // i18n: error when adding a torrent; {name} = a file's path inside the torrent
        E::UnsafeName(u) => fmt(
            t("this torrent has a file name that isn't safe to write, so it wasn't added: {name}"),
            &[("name", &ltr(&u.path))],
        ),
        E::Engine(text) => text.clone(),
    }
}

/// Why the chosen network adapter (#35) didn't let a connection open, in the interface language.
pub fn adapter(e: &mdm_engine::NetError) -> String {
    use mdm_engine::NetError as N;
    match e {
        N::Down { label } => fmt(
            // i18n: an error: the network adapter chosen in Options (a VPN's, usually) is off or gone; {adapter} its name
            t("the network adapter {adapter} is not connected"),
            &[("adapter", label)],
        ),
        N::Family { label, ip } => fmt(
            // i18n: an error: the server's address is IPv6 (or IPv4) and the chosen network adapter has none of that kind; {ip} the address, {adapter} the adapter's name
            t(
                "{ip} can't be reached through {adapter}: it has no address of that kind (IPv4 or IPv6)",
            ),
            &[("ip", &ltr(&ip.to_string())), ("adapter", label)],
        ),
        N::Unbound { label } => fmt(
            // i18n: an error: a server on this computer redirected the download to the internet, which would not go through the chosen network adapter; {adapter} its name
            t(
                "a server on this computer sent the download elsewhere, which would not go through {adapter}",
            ),
            &[("adapter", label)],
        ),
        N::NotSupported { label, what } => fmt(
            // i18n: an error: {what} (e.g. "ftps://") can't be held to the chosen network adapter yet, so it isn't sent; {adapter} its name
            t("{what} can't go through a chosen network adapter ({adapter}) yet"),
            &[("what", &ltr(what)), ("adapter", label)],
        ),
    }
}

/// Why a video's download failed (`mdm_tools::video::Failure`), in the interface language: what
/// happened and the one thing to do, never a helper's raw words (those are in the download's
/// log). `url`: the download's address, whose site some of the words name.
pub fn video(f: &mdm_tools::video::Failure, url: &url::Url) -> String {
    use mdm_tools::video::Failure as F;
    match f {
        // i18n: a video's download failed: the network stayed down longer than DDM waits for it; every piece downloaded so far is kept
        F::Network => t("The network stayed down too long. Every piece is kept: Resume goes on from them once you're online.").to_owned(),
        F::Server(Some(status)) => fmt(
            // i18n: a video's download failed: the video's server kept answering with an error; {status} = its HTTP status number
            t("The video's server kept refusing (HTTP {status}). Try again later: Resume goes on from what came."),
            &[("status", &status.to_string())],
        ),
        // i18n: a video's download failed: the video's server kept answering with errors
        F::Server(None) => t("The video's server kept refusing. Try again later: Resume goes on from what came.").to_owned(),
        F::PageGone(Some(status)) => fmt(
            // i18n: a video's download failed: its stream's addresses expired, and the page it came from is gone (a page that works once, a removed video); {status} = the HTTP status it answered (404); every piece is kept; Refresh download address is the right-click menu's command, where a new page or stream link is pasted
            t("The page this video came from is gone (HTTP {status}), and its stream's addresses expired. Every piece is kept: open the video's page again and give its link to Refresh download address (right-click) to go on."),
            &[("status", &status.to_string())],
        ),
        // i18n: a video's download failed: its stream's addresses expired, and the page it came from is gone; every piece is kept; Refresh download address is the right-click menu's command
        F::PageGone(None) => t("The page this video came from is gone, and its stream's addresses expired. Every piece is kept: open the video's page again and give its link to Refresh download address (right-click) to go on.").to_owned(),
        // i18n: a video's download failed: its stream's addresses expired and there was no way to get new ones; every piece is kept; Refresh download address is the right-click menu's command, where a new page or stream link is pasted
        F::Expired => t("The video's stream addresses expired. Every piece is kept: open the video's page again and give its link (or the stream's) to Refresh download address (right-click) to go on.").to_owned(),
        // i18n: a video's download failed: the disk refused its pieces (full, removed, no permission)
        F::Disk => t("The disk refused the video's pieces (full, or the drive removed?). Make room, then Resume.").to_owned(),
        // i18n: the recording of a live broadcast failed with nothing recorded: it wasn't reached, or broke off each time
        F::Broadcast => t("The live broadcast couldn't be recorded: it can't be reached, or it broke off each time. Check that it is still on the air, then Resume.").to_owned(),
        // i18n: a video's download failed at its end: DDM couldn't join the picture and the sound, or convert the sound (MP3…); the streams are kept
        F::Merge => t("The picture and the sound couldn't be joined (or the sound converted). Its streams are kept: Resume tries again; another quality may do.").to_owned(),
        // i18n: a video's or song's download failed: the server that gives the stream's key (which unlocks its pieces) refused DDM; DDM's button is the one the browser extension shows over the player
        F::KeyRefused => t("The stream's key was refused to DDM. Play it again in the browser and use DDM's button over the player: the page hands its key over.").to_owned(),
        // i18n: a download of a video's subtitles alone failed: the video has none in the languages chosen, or its site refused to give them
        F::NoSubtitles => t("No subtitles came: the video has none in these languages, or its site refuses them just now. Try other languages, or again later.").to_owned(),
        F::Tool(e) => crate::videodlg::plain_lookup_error(e, false, None, url.as_str()),
    }
}

/// Why a helper program couldn't be installed, in the interface language (mdm-tools words its
/// errors in English, for the command line), never naming it.
pub fn tools(e: &mdm_tools::Error) -> String {
    use mdm_tools::Error as E;
    match e {
        E::Http(e) => http(e),
        // i18n: error installing one of DDM's helper programs; {error} = the system's reason
        E::Io(e) => fmt(
            t("its files could not be written: {error}"),
            &[("error", &e.to_string())],
        ),
        E::BadSignature => {
            t("the release's checksum list is not signed by its publisher's key").to_owned()
        }
        E::BadChecksum => t("the downloaded program doesn't match its signed checksum").to_owned(),
        // A helper's file, never named (mdm_tools::words).
        E::Missing(what) if mdm_tools::words::names_helper(what) => {
            // i18n: error installing one of DDM's helper programs: its release lacks one of the files DDM downloads
            t("the release lacks a file DDM needs").to_owned()
        }
        // i18n: error installing one of DDM's helper programs; {what} = what its release lacks (a file name, or e.g. "LGPL Windows build")
        E::Missing(what) => fmt(t("the release has no {what}"), &[("what", &ltr(what))]),
        // i18n: error installing one of DDM's helper programs; {detail} = the technical detail, in English
        E::BadRelease(detail) => fmt(
            t("its release information is not as expected: {detail}"),
            &[("detail", detail)],
        ),
        E::Download(e) => describe(e),
        E::Adapter(e) => adapter(e),
        // i18n: error updating DDM: another program kept one of DDM's files open; {file} = its path
        E::InUse(file) => fmt(
            t("another program is using {file}"),
            &[("file", &ltr(&file.display().to_string()))],
        ),
        // i18n: error updating DDM: this user may not change DDM's folder; {folder} = its path
        E::NoAccess(folder) => fmt(
            t("no permission to change {folder}"),
            &[("folder", &ltr(&folder.display().to_string()))],
        ),
        // i18n: error updating DDM: it stopped half-way and a file couldn't be restored; {file} = its path
        E::Broken(file) => fmt(
            t("the update stopped half-way and {file} couldn't be put back"),
            &[("file", &ltr(&file.display().to_string()))],
        ),
        // i18n: Helpers: error: the program the person chose for this line doesn't answer as DDM needs
        E::NotTheProgram(_) => t("DDM can't use this program for that").to_owned(),
        E::TooOld {
            version, oldest, ..
        } => fmt(
            // i18n: Video helpers: the person's own program for this line is too old and not used; {version} = its version, {oldest} = the oldest DDM can use
            t("Your own program ({version}) is too old: DDM needs {oldest} or newer"),
            &[("version", version), ("oldest", oldest)],
        ),
    }
}

/// The address of a server's name couldn't be found.
fn name(e: &DnsError) -> String {
    let not_found = |host: &str, why: &str| {
        // i18n: why a download failed: the DNS gave no address for the server's name; {server} its name (files.example.com)
        let what = fmt(
            t("the address of {server} could not be found"),
            &[("server", &ltr(host))],
        );
        if why.is_empty() {
            return what;
        }
        fmt(
            t("{problem} ({cause})"),
            &[("problem", &what), ("cause", why)],
        )
    };
    match e {
        DnsError::NoSuchName { dns, host } => fmt(
            // i18n: why a download failed: the DNS chosen in Options says that the server's name isn't a name; {dns} the DNS's name ("Cloudflare (DNS over HTTPS)"), {server} the server's (files.example.com)
            t("{dns} says {server} doesn't exist"),
            &[("dns", dns), ("server", &ltr(host))],
        ),
        DnsError::Unreachable { dns, host, why } => {
            not_found(host, &format!("{dns}: {}", ltr(&os_text(why))))
        }
        DnsError::Setup { dns, why } => format!("{dns}: {}", ltr(why)),
        DnsError::System { host, why } => not_found(host, &os_text(why)),
        DnsError::Adapter(e) => adapter(e),
    }
}

/// What is wrong with the certificate of `host`.
pub fn certificate(host: &str, fault: &CertFault) -> String {
    let text = match fault {
        // i18n: why a download failed: the secure connection's certificate; {server} = the server's name (files.example.com)
        CertFault::Expired => {
            t("{server}'s certificate is out of date, or this computer's clock is wrong")
        }
        // i18n: why a download failed: the certificate names another site than the one asked (a wrong address, or something in between answered); {server} = the server's name
        CertFault::OtherName => t("{server} showed another site's certificate"),
        // i18n: why a download failed: nobody this computer trusts vouches for the server's certificate; {server} = the server's name
        CertFault::UnknownIssuer => {
            t("{server}'s certificate comes from an issuer this computer doesn't know")
        }
        // i18n: why a download failed: whoever gave the server its certificate declared it invalid since; {server} = the server's name
        CertFault::Revoked => t("{server}'s certificate was taken back by its issuer"),
        // i18n: why a download failed; {server} = the server's name, {cause} the technical reason, in English or in the system's words
        CertFault::Other(why) => {
            return fmt(
                t("{server}'s certificate can't be trusted ({cause})"),
                &[("server", &ltr(host)), ("cause", &ltr(&os_text(why)))],
            );
        }
    };
    fmt(text, &[("server", &ltr(host))])
}

/// Why a part DDM gets by itself for videos couldn't be downloaded: which server, what went
/// wrong, what to look at. Any other trouble (the disk, a release that isn't right) as [`tools`].
pub fn part(e: &mdm_tools::Error) -> String {
    use mdm_tools::Error as E;
    let server = match e {
        E::Http(h) if h.status().is_none() => h.url().and_then(|u| u.host_str()),
        E::Download(mdm_engine::Error::Http(h)) => h.url().and_then(|u| u.host_str()),
        _ => None,
    };
    let unreachable = match e {
        E::Http(h) => h.status().is_none(),
        E::Download(d) => d.network_lost(),
        _ => false,
    };
    if !unreachable {
        return tools(e);
    }
    let server = server.unwrap_or("github.com");
    fmt(
        // i18n: a part DDM needs for videos couldn't be downloaded; {reason} = what went wrong ("cannot connect to github.com"), {server} = the server it comes from (github.com)
        t(
            "{reason}. Check the connection, and that no firewall, antivirus or proxy blocks {server}.",
        ),
        &[("reason", &tools(e)), ("server", &ltr(server))],
    )
}

/// A network error in words a user can act on, with the server's name (a redirect may have led to
/// another than the window's address) and Windows' own description of the cause (Windows words it
/// in its display language).
fn http(e: &reqwest::Error) -> String {
    let server = e.url().and_then(|u| u.host_str()).map(ltr);
    // With the server's name when the failure has it.
    let of = |named: &'static str, plain: &'static str| match &server {
        Some(s) => fmt(named, &[("server", s)]),
        None => plain.to_owned(),
    };
    let what = if e.is_timeout() {
        of(
            // i18n: why a download failed; {server} = the server's name (files.example.com)
            t("{server} did not answer in time"),
            t("the server did not answer in time"),
        )
    } else if e.is_connect() {
        of(
            // i18n: why a download failed; {server} = the server's name (files.example.com)
            t("cannot connect to {server}"),
            t("cannot connect to the server"),
        )
    } else if e.is_body() || e.is_decode() {
        of(
            // i18n: why a download failed; {server} = the server's name (files.example.com)
            t("the connection to {server} was lost while receiving data"),
            t("the connection was lost while receiving data"),
        )
    } else if e.is_redirect() {
        t("too many redirects").to_owned()
    } else {
        t("network error").to_owned()
    };
    let mut cause = None;
    let mut source = std::error::Error::source(e);
    while let Some(s) = source {
        cause = Some(s.to_string());
        source = s.source();
    }
    match cause.map(|c| os_text(&c)) {
        Some(c) if !c.is_empty() && !c.contains("://") => fmt(
            t("{problem} ({cause})"),
            &[("problem", &what), ("cause", &c)],
        ),
        _ => what,
    }
}

/// What the system said of a file or folder, in its own words.
pub fn io(e: &std::io::Error) -> String {
    os_text(&e.to_string())
}

/// An OS message without its "(os error N)" tail and final period.
fn os_text(s: &str) -> String {
    const TAIL: &str = " (os error "; // not translated: Rust's own wording, parsed
    let s = match s.rfind(TAIL) {
        Some(i) if s.ends_with(')') => &s[..i],
        _ => s,
    };
    s.trim().trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The server and what is wrong with its certificate are named; a name without an address
    /// isn't a server that "did not answer".
    #[test]
    fn a_servers_fault_is_named_with_the_server() {
        let host = || "files.example.com".to_owned();
        let of = |fault| {
            describe(&Error::Certificate {
                host: host(),
                fault,
            })
        };
        for (fault, word) in [
            (CertFault::Expired, "out of date"),
            (CertFault::OtherName, "another site's"),
            (CertFault::UnknownIssuer, "doesn't know"),
            (CertFault::Revoked, "taken back"),
            (CertFault::Other("a reason".into()), "a reason"),
        ] {
            let said = of(fault);
            assert!(
                said.contains("files.example.com") && said.contains(word),
                "{said}"
            );
        }
        let late = describe(&Error::Name(DnsError::System {
            host: host(),
            why: String::new(),
        }));
        assert!(
            late.contains("files.example.com") && late.contains("could not be found"),
            "{late}"
        );
        let none = describe(&Error::Name(DnsError::NoSuchName {
            dns: "Cloudflare".into(),
            host: host(),
        }));
        assert!(none.contains("Cloudflare") && none.contains("doesn't exist"));
    }

    /// A video's failures in plain words, never a helper's (#owner: "yt-dlp failed: [generic]…
    /// HTTP Error 404" in the list): each kind says what to do, the page's status where it has one.
    #[test]
    fn a_videos_failures_are_said_plainly() {
        use mdm_tools::video::{Failure as F, failure_of};
        let url = url::Url::parse("https://tube.test/_stream?id=1").unwrap();
        let owner = failure_of(
            "the stream's addresses expired: the piece: the server answered 403; asked again: yt-dlp failed: [generic] Unable to download webpage: HTTP Error 404: Not Found",
        );
        assert_eq!(owner, F::PageGone(Some(404)));
        let said = video(&owner, &url);
        assert!(
            said.contains("404") && said.contains("Refresh download address"),
            "{said}"
        );
        for f in [
            F::Network,
            F::Server(Some(503)),
            F::Server(None),
            F::PageGone(None),
            F::Expired,
            F::Disk,
            F::Merge,
            F::Tool("yt-dlp failed: [generic] something nobody has seen".into()),
            F::Tool("yt-dlp failed: Postprocessing: Error opening output files".into()),
        ] {
            let said = video(&f, &url);
            assert!(
                !said.is_empty() && !said.contains("yt-dlp") && !said.contains("[generic]"),
                "{f:?}: {said}"
            );
        }
        assert!(video(&F::Server(Some(503)), &url).contains("503"));
    }

    /// A part that couldn't be downloaded: the server and what to look at; the disk's trouble as
    /// it is.
    #[test]
    fn a_part_that_didnt_come_says_where_from() {
        let lost = mdm_tools::Error::Download(Error::ShortBody);
        let said = part(&lost);
        assert!(
            said.contains("github.com") && said.contains("firewall"),
            "{said}"
        );
        let disk = mdm_tools::Error::Io(std::io::Error::other("no room"));
        assert_eq!(part(&disk), tools(&disk));
        assert!(!part(&mdm_tools::Error::BadChecksum).contains("github.com"));
    }

    #[test]
    fn messages_carry_their_data() {
        assert!(describe(&Error::Status(reqwest::StatusCode::NOT_FOUND)).contains("404"));
        let quota = Error::Refused(Refusal::Drive {
            message: "Too many users".into(),
        });
        assert!(describe(&quota).contains("Too many users"));
        assert_eq!(
            os_text("Access is denied. (os error 5)"),
            "Access is denied"
        );
    }

    /// #376: a row the bot check refused points at the action its windows offer; where nothing
    /// is offered (Download File Info's look, the Link grabber), the Alt+click hint stays.
    #[test]
    fn a_bot_check_points_at_what_is_offered() {
        let row = describe_download(&Error::BotCheck);
        assert!(row.contains("Download with the browser"), "{row}");
        assert!(!row.contains("Alt"), "{row}");
        assert!(describe(&Error::BotCheck).contains("Alt+click"));
        assert_eq!(
            describe_download(&Error::DiskFull),
            describe(&Error::DiskFull)
        );
    }
}
