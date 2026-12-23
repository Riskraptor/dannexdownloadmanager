//! What Download video and the browser's quality menu say: a look-up's failure in plain words,
//! the browsers' names, the choices' labels in the user's language.

/// A browser's name as people know it, from yt-dlp's (`chrome`: Chrome).
pub fn browser_label(name: &str) -> &'static str {
    match name {
        "firefox" => "Firefox",
        "chrome" => "Chrome",
        "edge" => "Edge",
        "brave" => "Brave",
        "opera" => "Opera",
        "vivaldi" => "Vivaldi",
        "chromium" => "Chromium",
        "whale" => "Whale",
        "safari" => "Safari",
        _ => "?",
    }
}

/// Whether yt-dlp's `e` says the page gave it no video it could download.
pub(super) fn no_format(e: &str) -> bool {
    let lower = e.to_ascii_lowercase();
    mdm_tools::servers::format_unavailable(e)
        || lower.contains("no video formats found")
        || lower.contains("only images are available")
        || lower.contains("forcing sabr")
}

/// A part DDM gets by itself couldn't be got (`why`, a sentence): said in Download video, beside
/// Try again.
pub(super) fn part_failed(why: &str) -> String {
    crate::i18n::fmt(
        // i18n: Download video, when a part DDM needs for videos couldn't be downloaded; {reason} = why and what to look at, a sentence or two ("github.com: cannot connect to the server. Check the connection, ...")
        crate::i18n::t("DDM isn't ready for videos yet. {reason}"),
        &[("reason", why)],
    )
}

/// A YouTube look-up that found no video because nothing here reads its page's scripts
/// (`mdm_tools::scripts`): DDM is getting what does, or why it couldn't (`failed`).
fn scripts_error(failed: Option<String>) -> String {
    match failed {
        Some(why) => crate::i18n::fmt(
            // i18n: the Download video window, the browser's quality menu and a video's download: YouTube's videos need a small program DDM downloads once ("part"), and that download failed; {reason} = why, a sentence
            crate::i18n::t(
                "YouTube's videos need one more part of DDM, which couldn't be downloaded. {reason}",
            ),
            &[("reason", why.as_str())],
        ),
        // i18n: the Download video window, the browser's quality menu and a video's download: YouTube's videos need a small program DDM downloads once ("part"); it has begun by itself
        None => crate::i18n::t(
            "YouTube's videos need one more part of DDM, which is being downloaded now. Try again in a minute.",
        )
        .to_owned(),
    }
}

/// A YouTube look-up's failure `e` said plainly when the watch page found the video offered
/// only through YouTube's own streaming protocol (SABR, `YouTubeFacts::sabr`) and yt-dlp found
/// no format it could download: what it is, not a general "couldn't read". None for any other
/// failure (a sign-in, a bot check, a page gone), said as usual.
pub(crate) fn sabr_lookup_error(
    e: &str,
    youtube: Option<&mdm_ipc::page::YouTubeFacts>,
) -> Option<String> {
    if !youtube.is_some_and(|y| y.sabr) {
        return None;
    }
    if !no_format(e) {
        return None;
    }
    tracing::info!("video: YouTube offers it only through SABR, and yt-dlp found no format: {e}");
    // i18n: the Download video window and the browser's quality menu over a YouTube video: the page plays the video only through YouTube's own streaming protocol (SABR), which DDM's video helper couldn't download
    Some(
        crate::i18n::t(
            "YouTube offers this video only through its own way of streaming (SABR), which DDM can't download yet. Try again later: DDM keeps its video tools up to date.",
        )
        .to_owned(),
    )
}

/// [`lookup_error_at`], never a helper's raw words, as the window, the browser's quality menu
/// and the download list say a failure: a page that is gone (404, 410) said so, anything else
/// DDM has no plain words for in a general sentence. The raw words go to DDM's log (and a
/// download's to its own log).
pub(crate) fn plain_lookup_error(
    e: &str,
    sent: bool,
    store: Option<&mdm_tools::proc::BrowserCookies>,
    page: &str,
) -> String {
    if no_format(e) && crate::autohelpers::scripts::missing_for(page) {
        tracing::info!("video: nothing here reads the page's scripts: {e}");
        crate::autohelpers::scripts::later();
        return scripts_error(crate::autohelpers::scripts::failed());
    }
    let said = lookup_error_at(e, sent, store, page);
    if said != e {
        return said;
    }
    tracing::info!("video: a failure said in general words: {e}");
    let lower = e.to_ascii_lowercase();
    if lower.contains("http error 404") || lower.contains("http error 410") {
        // i18n: the Download video window, the browser's quality menu and a video's download: the video's page answered "not found" (it was removed, or it was a page that works only once)
        return crate::i18n::t(
            "The video's page is gone (it answered \"not found\"). Open it again in your browser and use the Download video button over the video.",
        )
        .to_owned();
    }
    // i18n: the Download video window, the browser's quality menu and a video's download: a failure DDM can't put in plain words; DDM's log (and the download's own) has the details
    crate::i18n::t(
        "DDM couldn't read this video. Try again later, or from the Download video button over the video in your browser; the log has the details.",
    )
    .to_owned()
}

/// [`lookup_error`] for a look-up of `page`: a site that refused yt-dlp outright (HTTP 403
/// Forbidden, 429 Too Many Requests), not through a bot check it names nor for want of a
/// sign-in, is named. TikTok does that to an address for a while after many requests: the
/// page still plays in the browser, whose own copy the button over the video downloads.
pub(crate) fn lookup_error_at(
    e: &str,
    sent: bool,
    store: Option<&mdm_tools::proc::BrowserCookies>,
    page: &str,
) -> String {
    let lower = e.to_ascii_lowercase();
    let theirs = (store.is_some() && mdm_tools::proc::cookie_trouble(&lower))
        || lower.contains("anti-bot")
        || lower.contains("sign in")
        || lower.contains("login");
    let site = url::Url::parse(page)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_owned())
        })
        .filter(|h| !h.is_empty());
    let (Some(site), false) = (site, theirs) else {
        return lookup_error(e, sent, store);
    };
    let text = if lower.contains("http error 403") {
        // i18n: the Download video window and the browser's quality menu: the video's site refused DDM's connection (HTTP 403 Forbidden), as TikTok does to an address for a while after many requests; {site} = the site's name (tiktok.com)
        crate::i18n::t(
            "{site} refused the connection (HTTP 403 Forbidden). It may turn this address away for a while: try again in a few minutes. A video playing in your browser can still be saved from the Download video button over it.",
        )
    } else if lower.contains("http error 429") {
        // i18n: the Download video window and the browser's quality menu: the video's site answered DDM "too many requests" (HTTP 429); {site} = the site's name (tiktok.com)
        crate::i18n::t(
            "{site} says it was asked too often (HTTP 429 Too Many Requests). Try again in a few minutes. A video playing in your browser can still be saved from the Download video button over it.",
        )
    } else {
        return lookup_error(e, sent, store);
    };
    crate::i18n::fmt(text, &[("site", site.as_str())])
}

/// yt-dlp's reason in plain words where it is one users meet often; otherwise its own text.
/// `sent`: the browser's extension passed the page's cookies; `store`: else, the browser whose
/// cookies yt-dlp read (Options → Sites Logins → Cookies for video sites, #229).
pub(crate) fn lookup_error(
    e: &str,
    sent: bool,
    store: Option<&mdm_tools::proc::BrowserCookies>,
) -> String {
    let lower = e.to_ascii_lowercase();
    let browser = store.map_or("?", |b| browser_label(&b.browser));
    let named = |text: &str| crate::i18n::fmt(crate::i18n::t(text), &[("browser", browser)]);
    // The browser's cookies yt-dlp couldn't read come first: the site's "sign in" that follows
    // is only their result.
    if store.is_some() && mdm_tools::proc::cookie_trouble(&lower) {
        return if lower.contains("could not copy chrome cookie database") {
            // i18n: the Download video window: DDM couldn't read the cookies of the browser chosen in Options (Chrome, Edge...), which holds them while it runs; {browser} = its name
            named(
                "DDM can't read {browser}'s cookies while {browser} is open. Close {browser} and look the page up again, or choose Firefox in Options → Sites Logins.",
            )
        } else if lower.contains("could not find") {
            // i18n: the Download video window: the browser chosen in Options has no cookies on this computer (not installed, or another profile); {browser} = its name
            named(
                "DDM found no cookies of {browser} on this computer. Check the browser and its profile in Options → Sites Logins.",
            )
        } else if cfg!(windows)
            && (lower.contains("decrypt") || lower.contains("unknown cookie version"))
        {
            // i18n: the Download video window: Chrome 127 and later (and Edge, Brave) on Windows encrypt their cookies so only they can read them; {browser} = its name
            named(
                "{browser} keeps its cookies locked to itself on Windows, so DDM can't read them. Choose Firefox in Options → Sites Logins, or use the Download video button over the video in {browser}.",
            )
        } else if ["keyring", "secretstorage", "kwallet", "decrypt"]
            .iter()
            .any(|k| lower.contains(k))
        {
            // i18n: the Download video window (Linux, macOS): the key to the browser's cookies is in the system's keyring (GNOME Keyring, KWallet, the macOS keychain), which didn't give it; {browser} = its name
            named(
                "DDM couldn't get the key to {browser}'s cookies from the system's keyring. Unlock the keyring and look the page up again.",
            )
        } else {
            crate::i18n::fmt(
                // i18n: the Download video window: DDM couldn't read the cookies of the browser chosen in Options; {browser} = its name, {error} = why, in English
                crate::i18n::t("DDM couldn't read {browser}'s cookies: {error}"),
                &[("browser", browser), ("error", &mdm_tools::words::own(e))],
            )
        };
    }
    // Why the site itself won't give this video (YouTube's reasons, the commonest), plainly.
    if let Some(said) = video_reason(&lower, sent || store.is_some()) {
        return said;
    }
    // A site's bot check turned yt-dlp away (#317).
    let plain = if lower.contains("anti-bot") {
        if store.is_some() {
            // i18n: the Download video window: the site's bot check (Cloudflare) turned DDM away though it had the cookies of the browser chosen in Options; {browser} = its name
            return named(
                "The site's bot check (Cloudflare) refused DDM, even with {browser}'s cookies. Use the Download video button over the video in {browser}, or try the page again later.",
            );
        }
        if sent {
            // i18n: the Download video window: the site's bot check (Cloudflare) turned DDM away though the browser's extension passed the page's cookies
            "The site's bot check (Cloudflare) refused DDM, even with your browser's cookies for this page. Try again later, or from another browser."
        } else {
            // i18n: the Download video window: the site's bot check (Cloudflare) turned DDM away and no browser cookies were used
            "The site's bot check (Cloudflare) refused DDM. If the page opens in your browser, choose that browser in Options → Sites Logins → Cookies for video sites and look the page up again, or use the Download video button over the video."
        }
    } else if lower.contains("drm") {
        // i18n: the Download video window: the page's video is copy-protected
        "This video is protected (DRM): no tool can save it."
    } else if lower.contains("unsupported url") {
        // i18n: the Download video window: DDM found no video on the page
        "No video found on this page. Play the video, then use the Download video button over it."
    } else if lower.contains("sign in")
        || lower.contains("login")
        || lower.contains("private video")
    {
        if store.is_some() {
            // i18n: the Download video window: the site asked for a sign-in although DDM had the cookies of the browser chosen in Options; {browser} = its name
            return named(
                "The site wants you signed in, even with {browser}'s cookies. Sign in to it in {browser}, then look the page up again.",
            );
        }
        if sent {
            // i18n: the Download video window: the site asked for a sign-in although the browser's extension passed the page's cookies
            "The site wants you signed in, even with your browser's cookies for this page. Sign in to it in your browser, then try again."
        } else {
            // i18n: the Download video window: the video needs the user to be signed in
            "This video needs you to be signed in. Use the Download video button over it in your browser, which passes your sign-in on, or choose your browser in Options → Sites Logins → Cookies for video sites."
        }
    } else {
        return e.to_owned();
    };
    crate::i18n::t(plain).to_owned()
}

/// Why the site won't give the video, in plain words, from yt-dlp's lowercased error `lower`:
/// removed, private, for members or signed-in adults only, not in this country, not started yet,
/// or the site changed in a way DDM's video tools can't read yet (they update by themselves:
/// [`ytdlp_after_failure`]). `signed_in`: the look-up had the browser's cookies (the extension's,
/// or those of the browser Options names). None for anything else.
pub(crate) fn video_reason(lower: &str, signed_in: bool) -> Option<String> {
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    let text = if has(&[
        "removed by the uploader",
        "has been terminated",
        "violating youtube's terms",
        "violating youtube’s terms",
        "this video has been removed",
        "recording is not available",
    ]) {
        // i18n: the Download video window and the browser's quality menu: the site says the video was removed (by its owner, or the account closed)
        "This video was removed."
    } else if has(&["copyright claim", "copyright grounds"]) {
        // i18n: the Download video window and the browser's quality menu: the site took the video down for copyright
        "This video was taken down for copyright."
    } else if has(&["private video", "this video is private"]) {
        // i18n: the Download video window and the browser's quality menu: the video is private (only people its owner chose may watch it)
        "This video is private. If you have access, sign in in your browser and use the Download video button over it."
    } else if has(&[
        "members-only",
        "join this channel",
        "channel's members",
        "channel’s members",
    ]) {
        // i18n: the Download video window and the browser's quality menu: the video is for the channel's paying members only
        "Members-only video. Sign in with a member's account in your browser and use the Download video button over it."
    } else if has(&[
        "confirm your age",
        "age-restricted",
        "inappropriate for some users",
    ]) {
        if signed_in {
            // i18n: the Download video window and the browser's quality menu: the video is age-restricted and the browser's sign-in that went with the look-up wasn't enough
            "Age-restricted video, and your sign-in wasn't enough. Sign in with an age-verified account."
        } else {
            // i18n: the Download video window and the browser's quality menu: the video is age-restricted; the button over the video passes the browser's sign-in on
            "Age-restricted video. Sign in to the site in your browser and use the Download video button over it."
        }
    } else if has(&[
        "not available in your country",
        "geo restriction",
        "geo-restricted",
        "not available from your location",
        "made this video available in your country",
    ]) {
        // i18n: the Download video window and the browser's quality menu: the site blocks the video in the user's country
        "Not available in your country."
    } else if has(&[
        "premieres in",
        "premiere will begin",
        "live event will begin",
        "this live event will",
        "will begin in a few moments",
        "is_upcoming",
    ]) {
        // i18n: the Download video window and the browser's quality menu: a premiere or a live stream that hasn't started yet
        "This video hasn't started yet. Try again once it plays."
    } else if tools_outdated(lower) {
        // i18n: the Download video window and the browser's quality menu: the site changed and DDM's video tools can't read the video yet, even after updating themselves
        "The site changed and DDM can't read this video yet. Try again later."
    } else if has(&[
        "video unavailable",
        "this video is unavailable",
        "this video is not available",
        "content isn't available",
        "content isn’t available",
    ]) {
        // i18n: the Download video window and the browser's quality menu: the site says only that the video isn't available
        "This video isn't available (removed, private or blocked where you are)."
    } else {
        return None;
    };
    Some(crate::i18n::t(text).to_owned())
}

/// Whether yt-dlp's error `e` says it may be too old for the site now: the site changed how its
/// pages give their videos (YouTube does every few weeks) and yt-dlp's next release reads them
/// again. A look-up that fails so updates yt-dlp and tries once more ([`ytdlp_after_failure`]).
pub(crate) fn tools_outdated(e: &str) -> bool {
    let lower = e.to_ascii_lowercase();
    [
        "unable to extract",
        "signature extraction failed",
        "nsig extraction failed",
        "challenge solving failed",
        "precondition check failed",
        "failed to extract any player response",
        "confirm you are on the latest version",
        "requested format is not available",
        "the page needs to be reloaded",
    ]
    .iter()
    .any(|w| lower.contains(w))
}

/// A choice's label in the user's language: the audio choice's words translated, the rest (a
/// resolution, a type) as they are, kept left to right.
pub(crate) fn choice_label(label: &str) -> String {
    if let Some(kind) = label.strip_prefix(mdm_tools::resolve::AUDIO_ORIGINAL) {
        return crate::i18n::fmt(
            // i18n: a choice in the Download video window: only the sound, the site's own file as it is (not converted); {type} is WEBM, M4A…
            crate::i18n::t("Audio only, original {type}"),
            &[("type", &crate::i18n::ltr(kind.trim()))],
        );
    }
    if let Some(kind) = label.strip_prefix(mdm_tools::resolve::COMPATIBLE) {
        return crate::i18n::fmt(
            // i18n: a choice in the Download video window: the quality that plays where the others may not, on televisions and older phones; {type} is "1080p MP4"
            crate::i18n::t("{type}, plays on TVs and older phones too"),
            &[("type", &crate::i18n::ltr(kind.trim()))],
        );
    }
    if let Some(kind) = label.strip_prefix(mdm_tools::resolve::PICTURE_ONLY) {
        return crate::i18n::fmt(
            // i18n: a choice in the Download video window's list of qualities: the picture alone; {type} is "1080p MP4"
            crate::i18n::t("{type}, without sound"),
            &[("type", &crate::i18n::ltr(kind.trim()))],
        );
    }
    if label == mdm_tools::resolve::SUBTITLES_ONLY {
        // i18n: a choice in the Download video window's list of qualities: no video and no sound, the subtitles ticked below alone
        return crate::i18n::t("Subtitles only").to_owned();
    }
    match label.strip_prefix(mdm_tools::resolve::AUDIO_ONLY) {
        Some(kind) => crate::i18n::fmt(
            // i18n: a choice in the Download video window: only the sound; {type} is MP3, M4A…
            crate::i18n::t("Audio only {type}"),
            &[("type", &crate::i18n::ltr(kind.trim()))],
        ),
        None => crate::i18n::ltr(label),
    }
}
