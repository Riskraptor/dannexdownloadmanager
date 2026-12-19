//! The player's JSON IPC (mpv's `--input-ipc-server`: a named pipe on Windows, a Unix socket
//! elsewhere; one JSON message a line). DDM hears which file plays, where it is in it, the volume
//! and the player's own "keep" key, and tells it what to show.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite};

/// A connection to the player.
pub trait Conn: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Conn for T {}

/// A new name for a player's pipe or socket: random, so two players (or another program) never
/// meet. On Windows a pipe (`\\.\pipe\ddm-player-…`), elsewhere a socket in the temporary folder.
pub fn new_path() -> String {
    let id = hex::encode(rand::random::<[u8; 8]>());
    if cfg!(windows) {
        format!(r"\\.\pipe\ddm-player-{id}")
    } else {
        std::env::temp_dir()
            .join(format!("ddm-player-{id}.sock"))
            .display()
            .to_string()
    }
}

/// Connect to the player's `path` as soon as it listens: tried again while it starts (the pipe
/// isn't there yet), as long as `alive` says it runs, for at most `within`.
pub async fn connect(
    path: &str,
    alive: &mut (dyn FnMut() -> bool + Send),
    within: Duration,
) -> std::io::Result<Box<dyn Conn>> {
    let start = Instant::now();
    loop {
        #[cfg(windows)]
        let got = crate::win32::player_pipe(path).map(|c| Box::new(c) as Box<dyn Conn>);
        #[cfg(unix)]
        let got = crate::unix::player_socket(path)
            .await
            .map(|c| Box::new(c) as Box<dyn Conn>);
        match got {
            Ok(c) => return Ok(c),
            Err(e) if start.elapsed() < within && alive() => {
                tracing::trace!("player: its pipe isn't there yet: {e}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            Err(e) => return Err(e),
        }
    }
}

/// What the player says.
#[derive(Clone, Debug, PartialEq)]
pub enum Msg {
    /// An observed property changed (`observe_property`'s id, its value; null while none).
    Property(u64, Value),
    /// A file starts loading (its playlist entry).
    StartFile,
    /// It is loaded (its tracks known): its subtitle files are added then.
    FileLoaded,
    /// It goes elsewhere in the file (its picture stands until [`Msg::PlaybackRestart`]).
    Seek,
    /// It plays (after loading, and after each seek).
    PlaybackRestart,
    /// A file ended: why ("eof", "stop", "quit", "error", "redirect"), and its error.
    EndFile {
        reason: String,
        error: Option<String>,
    },
    /// `script-message` from a key: its words.
    ClientMessage(Vec<String>),
    /// It is quitting.
    Shutdown,
    /// The answer to request `id`: its data, or its error.
    Reply {
        id: u64,
        data: Result<Value, String>,
    },
    /// Anything else (other events).
    Other,
}

/// One line the player wrote, read; None when it isn't JSON.
pub fn parse(line: &str) -> Option<Msg> {
    let v: Value = serde_json::from_str(line.trim()).ok()?;
    if let Some(event) = v.get("event").and_then(Value::as_str) {
        return Some(match event {
            "property-change" => Msg::Property(
                v.get("id").and_then(Value::as_u64).unwrap_or(0),
                v.get("data").cloned().unwrap_or(Value::Null),
            ),
            "start-file" => Msg::StartFile,
            "file-loaded" => Msg::FileLoaded,
            "seek" => Msg::Seek,
            "playback-restart" => Msg::PlaybackRestart,
            "end-file" => Msg::EndFile {
                reason: v
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                error: v
                    .get("file_error")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            },
            "client-message" => Msg::ClientMessage(
                v.get("args")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|s| s.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default(),
            ),
            "shutdown" => Msg::Shutdown,
            _ => Msg::Other,
        });
    }
    let id = v.get("request_id").and_then(Value::as_u64)?;
    let error = v.get("error").and_then(Value::as_str).unwrap_or("success");
    Some(Msg::Reply {
        id,
        data: if error == "success" {
            Ok(v.get("data").cloned().unwrap_or(Value::Null))
        } else {
            Err(error.to_owned())
        },
    })
}

/// A command line for the player: `args` (its words), answered with `id` when given.
pub fn command(args: &[Value], id: Option<u64>) -> String {
    let mut v = json!({ "command": args });
    if let Some(id) = id {
        v["request_id"] = json!(id);
    }
    let mut s = v.to_string();
    s.push('\n');
    s
}

/// [`command`], done beside what the player is told next: a file it has to wait for (a subtitle
/// file still coming) never holds the orders after it. Answered with `id` once done.
pub fn command_beside(args: &[Value], id: u64) -> String {
    let mut s = json!({ "command": args, "request_id": id, "async": true }).to_string();
    s.push('\n');
    s
}

/// A message to the player's controls (`controls/*.lua`): `name`, then its words.
fn to_controls(name: &str, words: &[&str]) -> String {
    let mut args = vec![json!("script-message"), json!(name)];
    args.extend(words.iter().map(|w| json!(w)));
    command(&args, None)
}

/// Say `text` in the controls' own design for a moment.
pub fn say(text: &str) -> String {
    to_controls("ddm-say", &[text])
}

/// What it waits for (`patience::Cause::word`), how far it is (0 to 1) when that is known, and a
/// line under it: the controls show them in their sign of a wait.
pub fn waits(cause: &str, part: Option<f64>, line: &str) -> String {
    let part = part.map_or(String::new(), |p| format!("{:.3}", p.clamp(0.0, 1.0)));
    to_controls("ddm-wait", &[cause, &part, line])
}

/// Which parts of the file playing are on the disk, each from and to 0..1 of it: the seek bar's
/// lower layer.
pub fn there(parts: &[(f64, f64)]) -> String {
    let list: Vec<String> = parts
        .iter()
        .map(|(a, b)| format!("{a:.4}-{b:.4}"))
        .collect();
    to_controls("ddm-there", &[&list.join(",")])
}

/// The small picture over the seek bar (`peek`): the file it is for and the place, as the controls
/// asked; where it is ("" : none now), and its size.
pub fn peek(turn: &str, key: &str, path: &str, w: u32, h: u32) -> String {
    to_controls(
        "ddm-peek-is",
        &[turn, key, path, &w.to_string(), &h.to_string()],
    )
}

/// A torrent watched without saving it: where Save puts it (its folder as shown).
pub fn unsaved(folder: &str) -> String {
    to_controls("ddm-unsaved", &[folder])
}

/// It is saved now: said, and the controls' Save goes.
pub fn saved(text: &str) -> String {
    to_controls("ddm-saved", &[text])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_player_says_is_read() {
        assert_eq!(
            parse(r#"{"event":"property-change","id":1,"name":"playlist-pos","data":2}"#),
            Some(Msg::Property(1, json!(2)))
        );
        assert_eq!(
            parse(r#"{"event":"property-change","id":4,"name":"volume"}"#),
            Some(Msg::Property(4, Value::Null))
        );
        assert_eq!(
            parse(
                r#"{"event":"end-file","reason":"error","playlist_entry_id":1,"file_error":"loading failed"}"#
            ),
            Some(Msg::EndFile {
                reason: "error".into(),
                error: Some("loading failed".into())
            })
        );
        assert_eq!(
            parse(r#"{"event":"end-file","reason":"eof","playlist_entry_id":1}"#),
            Some(Msg::EndFile {
                reason: "eof".into(),
                error: None
            })
        );
        assert_eq!(
            parse(r#"{"event":"client-message","args":["ddm-keep"]}"#),
            Some(Msg::ClientMessage(vec!["ddm-keep".into()]))
        );
        assert_eq!(parse(r#"{"event":"shutdown"}"#), Some(Msg::Shutdown));
        assert_eq!(
            parse(r#"{"event":"start-file","playlist_entry_id":2}"#),
            Some(Msg::StartFile)
        );
        assert_eq!(parse(r#"{"event":"file-loaded"}"#), Some(Msg::FileLoaded));
        assert_eq!(parse(r#"{"event":"seek"}"#), Some(Msg::Seek));
        assert_eq!(parse(r#"{"event":"idle"}"#), Some(Msg::Other));
        assert_eq!(
            parse(r#"{"data":12.5,"error":"success","request_id":7}"#),
            Some(Msg::Reply {
                id: 7,
                data: Ok(json!(12.5))
            })
        );
        assert_eq!(
            parse(r#"{"error":"property unavailable","request_id":8}"#),
            Some(Msg::Reply {
                id: 8,
                data: Err("property unavailable".into())
            })
        );
        assert_eq!(parse("not json"), None);
        assert_eq!(parse(r#"{"no":"event"}"#), None);
    }

    #[test]
    fn commands_are_one_line_of_json() {
        assert_eq!(
            command(
                &[json!("observe_property"), json!(1), json!("playlist-pos")],
                None
            ),
            "{\"command\":[\"observe_property\",1,\"playlist-pos\"]}\n"
        );
        let c = command(&[json!("get_property"), json!("time-pos")], Some(9));
        let v: Value = serde_json::from_str(c.trim()).unwrap();
        assert_eq!(v["request_id"], 9);
        assert!(c.ends_with('\n') && !c.trim_end().contains('\n'));
        let s = say("Getting the first pieces...\nwait");
        assert!(s.trim_end().lines().count() == 1, "{s}");
        let v: Value =
            serde_json::from_str(command_beside(&[json!("sub-add"), json!("a.srt")], 1001).trim())
                .unwrap();
        assert_eq!(
            (&v["async"], &v["request_id"]),
            (&json!(true), &json!(1001))
        );
        assert_eq!(
            waits("seek", Some(0.25), "1.2 MB/s"),
            "{\"command\":[\"script-message\",\"ddm-wait\",\"seek\",\"0.250\",\"1.2 MB/s\"]}\n"
        );
        assert!(waits("stall", None, "").contains("\"stall\",\"\",\"\""));
        assert!(there(&[(0.0, 0.25), (0.5, 1.0)]).contains("0.0000-0.2500,0.5000-1.0000"));

        assert!(new_path().contains("ddm-player-"));
        assert_ne!(new_path(), new_path());
    }
}
