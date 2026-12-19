//! What a YouTube watch page knew as it played (`mdm_ipc::page::YouTubeFacts`), given to yt-dlp's
//! look-up of that video through its YouTube extractor's arguments. They are read from yt-dlp's
//! standard input (`--config-locations -`): a token or the visitor data never goes on a command
//! line, which other programs can read, nor into a file.
//!
//! Two ways, each yt-dlp's documented one:
//! - a signed-out page's own session ([`session_config`]): its visitor data in place of its
//!   cookies (yt-dlp takes one or the other), the watch page and the clients' configurations not
//!   read again (the page had them), the page's player version, and its tokens;
//! - with the browser's cookies (a signed-in page, or the session's way failing,
//!   [`token_config`]): the tokens alone.
//!
//! The tokens are for the client the page plays as (`web` on a computer). A web page's media
//! token serves the mobile site's client as well, whose formats need one and aren't only offered
//! through YouTube's own streaming protocol (SABR) as the web client's often are: that client is
//! asked too then. A page playing as another client yt-dlp doesn't ask by default (the mobile
//! site's, YouTube Music's) has it asked, for its tokens to count.

use mdm_ipc::page::YouTubeFacts;

/// The YouTube video `url` names, as its watch, Shorts, live, embedded and short addresses do.
pub fn youtube_video_of(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    let host = u.host_str()?.to_ascii_lowercase();
    let host = host
        .strip_prefix("www.")
        .or_else(|| host.strip_prefix("m."))
        .or_else(|| host.strip_prefix("music."))
        .unwrap_or(&host);
    let mut path = u.path_segments()?;
    let id = match (host, path.next()) {
        ("youtu.be", Some(id)) => id.to_owned(),
        ("youtube.com" | "youtube-nocookie.com", Some("watch")) => u
            .query_pairs()
            .find(|(k, _)| k == "v")
            .map(|(_, v)| v.into_owned())?,
        ("youtube.com" | "youtube-nocookie.com", Some("shorts" | "live" | "embed" | "v")) => {
            path.next()?.to_owned()
        }
        _ => return None,
    };
    (id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
    .then_some(id)
}

/// The facts, when they are about the video `url` names.
pub fn youtube_facts_for<'a>(f: Option<&'a YouTubeFacts>, url: &str) -> Option<&'a YouTubeFacts> {
    f.filter(|f| youtube_video_of(url).is_some_and(|id| id == f.video))
}

/// The page's tokens as yt-dlp's `po_token` takes them, and the clients asked besides the
/// usual ones (`player_client`), for runs with and without cookies.
fn tokens(f: &YouTubeFacts) -> Vec<String> {
    let Some(client) = f.ytdlp_client() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let gvs = f.tokens.iter().any(|t| t.context == "gvs");
    let clients: &[&str] = if client == "web" && gvs {
        &["web", "mweb"]
    } else {
        &[client]
    };
    for c in clients {
        for t in &f.tokens {
            // The player request's token is the web client's own session's.
            if t.context == "player" && *c != client {
                continue;
            }
            out.push(format!("{c}.{}+{}", t.context, t.token));
        }
    }
    if out.is_empty() {
        return Vec::new();
    }
    let mut args = vec![format!("po_token={}", out.join(","))];
    // yt-dlp asks the web client by default, not the others: a token counts only for a client
    // it asks.
    let more: Vec<&str> = clients.iter().copied().filter(|c| *c != "web").collect();
    if !more.is_empty() {
        args.push(format!("player_client=default,{}", more.join(",")));
    }
    args
}

/// A configuration file's text giving yt-dlp `args` (the YouTube extractor's), each value made
/// only of the characters `YouTubeFacts::checked` let through (no quote, no line break).
fn config(args: &[String]) -> Option<String> {
    if args.is_empty()
        || args
            .iter()
            .any(|a| a.contains(['"', '\\', '\r', '\n', ';']))
    {
        return None;
    }
    Some(format!(
        "--extractor-args\n\"youtube:{}\"\n",
        args.join(";")
    ))
}

/// For a run without the browser's cookies: a signed-out page's own session (its visitor data,
/// the watch page and the clients' configurations not read again, its player's version), and
/// its tokens. None when the page was signed in, or said nothing of its session.
pub fn session_config(f: &YouTubeFacts) -> Option<String> {
    let visitor = f.visitor_data.as_deref()?;
    if f.signed_in != Some(false) {
        return None;
    }
    let mut args = vec![
        format!("visitor_data={visitor}"),
        "player_skip=webpage,configs".to_owned(),
    ];
    if let Some(p) = &f.player {
        args.push(format!("player_js_version={}@{}", p.sts, p.hash));
    }
    args.extend(tokens(f));
    config(&args)
}

/// For a run with the browser's cookies: the page's tokens. None without any.
pub fn token_config(f: &YouTubeFacts) -> Option<String> {
    config(&tokens(f))
}

/// `ours` with yt-dlp told to read more options from its standard input.
pub(super) fn reading_input(ours: &[String]) -> Vec<String> {
    let mut args = ours.to_vec();
    args.extend(["--config-locations".to_owned(), "-".to_owned()]);
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use mdm_ipc::page::{PlayerScript, PoToken};

    fn facts() -> YouTubeFacts {
        YouTubeFacts {
            video: "aqz-KE-bpKQ".into(),
            visitor_data: Some("Cgt2aXNpdG9y%3D%3D".into()),
            signed_in: Some(false),
            client: Some("WEB".into()),
            tokens: vec![
                PoToken {
                    context: "gvs".into(),
                    token: "MnGvs-_=".into(),
                },
                PoToken {
                    context: "player".into(),
                    token: "MnPlayer".into(),
                },
            ],
            player: Some(PlayerScript {
                sts: 20412,
                hash: "0004de42".into(),
            }),
            sabr: false,
            captions: None,
        }
    }

    #[test]
    fn video_ids_from_every_kind_of_address() {
        let id = Some("aqz-KE-bpKQ".to_owned());
        for url in [
            "https://www.youtube.com/watch?v=aqz-KE-bpKQ&t=3",
            "https://m.youtube.com/watch?feature=x&v=aqz-KE-bpKQ",
            "https://music.youtube.com/watch?v=aqz-KE-bpKQ",
            "https://www.youtube.com/shorts/aqz-KE-bpKQ",
            "https://www.youtube.com/live/aqz-KE-bpKQ?si=1",
            "https://www.youtube-nocookie.com/embed/aqz-KE-bpKQ",
            "https://youtu.be/aqz-KE-bpKQ?t=1",
        ] {
            assert_eq!(youtube_video_of(url), id, "{url}");
        }
        for url in [
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/@channel",
            "https://vimeo.com/123",
            "https://youtu.be/aqz-KE-bp%KQ",
            "not an address",
        ] {
            assert_eq!(youtube_video_of(url), None, "{url}");
        }
    }

    #[test]
    fn facts_only_for_the_video_they_were_read_on() {
        let f = facts();
        let url = "https://www.youtube.com/watch?v=aqz-KE-bpKQ";
        assert!(youtube_facts_for(Some(&f), url).is_some());
        let other = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
        assert!(youtube_facts_for(Some(&f), other).is_none());
        assert!(youtube_facts_for(None, url).is_none());
    }

    #[test]
    fn a_signed_out_page_lends_its_session() {
        let text = session_config(&facts()).unwrap();
        assert_eq!(
            text,
            "--extractor-args\n\"youtube:visitor_data=Cgt2aXNpdG9y%3D%3D;\
             player_skip=webpage,configs;player_js_version=20412@0004de42;\
             po_token=web.gvs+MnGvs-_=,web.player+MnPlayer,mweb.gvs+MnGvs-_=;\
             player_client=default,mweb\"\n"
        );
        // With the cookies: the tokens alone.
        let text = token_config(&facts()).unwrap();
        assert!(!text.contains("visitor_data") && text.contains("po_token=web.gvs+MnGvs-_="));
    }

    #[test]
    fn a_signed_in_or_unknown_page_keeps_its_cookies() {
        let mut f = facts();
        f.signed_in = Some(true);
        assert_eq!(session_config(&f), None);
        f.signed_in = None;
        assert_eq!(session_config(&f), None);
        f.signed_in = Some(false);
        f.visitor_data = None;
        assert_eq!(session_config(&f), None);
        assert!(token_config(&f).is_some());
    }

    #[test]
    fn tokens_only_for_a_client_yt_dlp_knows() {
        let mut f = facts();
        f.client = Some("TVHTML5".into());
        assert_eq!(token_config(&f), None);
        // The mobile site's page: its own client, which yt-dlp doesn't ask unless told.
        f.client = Some("MWEB".into());
        let text = token_config(&f).unwrap();
        assert!(
            text.contains("po_token=mweb.gvs+MnGvs-_=,mweb.player+MnPlayer;")
                && text.ends_with("player_client=default,mweb\"\n"),
            "{text}"
        );
        // A web page with no media token: the web client alone, asked by default.
        f.client = Some("WEB".into());
        f.tokens.retain(|t| t.context == "player");
        let text = token_config(&f).unwrap();
        assert!(
            !text.contains("player_client") && !text.contains("mweb"),
            "{text}"
        );
        f.tokens.clear();
        assert_eq!(token_config(&f), None);
    }

    #[test]
    fn nothing_that_could_break_out_of_the_config() {
        let mut f = facts();
        f.tokens[0].token = "a\"b".into();
        assert_eq!(token_config(&f), None);
        f.tokens[0].token = "a;b".into();
        assert_eq!(token_config(&f), None);
        f.tokens[0].token = "a\nb".into();
        assert_eq!(token_config(&f), None);
        let args = reading_input(&["-J".to_owned()]);
        assert_eq!(args, ["-J", "--config-locations", "-"]);
    }
}
