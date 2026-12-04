//! aria2's JSON-RPC methods, written from aria2's public documentation of its RPC interface, each
//! answered from DDM's own list and actions: a request becomes an [`mdm_ipc::Command`] marked
//! `aria2`, answered by the app as the automation API is ([`Backend`]). A download's GID is its
//! DDM id in 16 hexadecimal digits; its numbers are strings, as aria2 gives them.

use mdm_ipc::Command;
use mdm_ipc::api::{AddAnswer, DownloadInfo, ErrorAnswer, ListAnswer};
use serde_json::{Map, Value, json};

/// Where the requests go: the app's command channel ([`mdm_ipc::Sink`]), or a test's.
pub trait Backend: Send + Sync {
    /// `cmd`'s one-line JSON answer; None when the app didn't answer.
    fn ask(&self, cmd: Command) -> Option<String>;
}

impl Backend for mdm_ipc::Sink {
    fn ask(&self, cmd: Command) -> Option<String> {
        mdm_ipc::Sink::ask(self, cmd, std::time::Duration::from_secs(5))
    }
}

/// aria2's version these answers follow (its RPC as documented for it).
pub const ARIA2_VERSION: &str = "1.37.0";

/// The methods answered, as `system.listMethods` lists them.
pub const METHODS: [&str; 29] = [
    "aria2.addUri",
    "aria2.addTorrent",
    "aria2.remove",
    "aria2.forceRemove",
    "aria2.pause",
    "aria2.forcePause",
    "aria2.pauseAll",
    "aria2.forcePauseAll",
    "aria2.unpause",
    "aria2.unpauseAll",
    "aria2.tellStatus",
    "aria2.getUris",
    "aria2.getFiles",
    "aria2.getPeers",
    "aria2.getServers",
    "aria2.tellActive",
    "aria2.tellWaiting",
    "aria2.tellStopped",
    "aria2.getOption",
    "aria2.getGlobalOption",
    "aria2.getGlobalStat",
    "aria2.purgeDownloadResult",
    "aria2.removeDownloadResult",
    "aria2.getVersion",
    "aria2.getSessionInfo",
    "aria2.saveSession",
    "system.multicall",
    "system.listMethods",
    "system.listNotifications",
];

/// A JSON-RPC error: aria2 answers most with code 1 and words.
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub code: i64,
    pub message: String,
}

impl Fault {
    fn new(code: i64, message: impl Into<String>) -> Fault {
        Fault {
            code,
            message: message.into(),
        }
    }

    fn aria2(message: impl Into<String>) -> Fault {
        Fault::new(1, message)
    }

    fn to_json(&self) -> Value {
        json!({ "code": self.code, "message": self.message })
    }
}

/// The answers to one request (or one batch of them): `secret` is the token clients send first
/// (`token:SECRET`); empty, none is asked for.
pub struct Rpc<'a> {
    pub secret: &'a str,
    pub backend: &'a dyn Backend,
    /// Asking the list again while a removed download stops (a test's is short).
    pub settle: std::time::Duration,
}

impl Rpc<'_> {
    /// The answer to a request's body: one response, or a batch's in an array.
    pub fn handle(&self, body: &[u8]) -> Value {
        let Ok(request) = serde_json::from_slice::<Value>(body) else {
            return error(Value::Null, &Fault::new(-32700, "Parse error."));
        };
        match request {
            Value::Array(batch) if !batch.is_empty() => {
                Value::Array(batch.iter().map(|r| self.one(r)).collect())
            }
            Value::Array(_) => error(Value::Null, &Fault::new(-32600, "Invalid Request.")),
            r => self.one(&r),
        }
    }

    fn one(&self, request: &Value) -> Value {
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let Some(method) = request.get("method").and_then(Value::as_str) else {
            return error(id, &Fault::new(-32600, "Invalid Request."));
        };
        let params = match request.get("params") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(a)) => a.clone(),
            Some(_) => return error(id, &Fault::new(-32602, "Invalid params.")),
        };
        match self.call(method, params) {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(f) => error(id, &f),
        }
    }

    /// One method: the token checked and taken off first (aria2 asks none for the two
    /// `system.list…`, and for `system.multicall` checks each call's own).
    pub fn call(&self, method: &str, mut params: Vec<Value>) -> Result<Value, Fault> {
        match method {
            "system.listMethods" => return Ok(json!(METHODS)),
            "system.listNotifications" => return Ok(json!([])),
            "system.multicall" => return self.multicall(&params),
            _ => {}
        }
        let token = params
            .first()
            .and_then(Value::as_str)
            .and_then(|t| t.strip_prefix("token:"))
            .map(str::to_owned);
        if token.is_some() {
            params.remove(0);
        }
        if !self.secret.is_empty() && !token.as_deref().is_some_and(|t| same(t, self.secret)) {
            return Err(Fault::aria2("Unauthorized"));
        }
        let p = Params(params);
        match method {
            "aria2.addUri" => self.add_uri(&p),
            "aria2.addTorrent" => self.add_torrent(&p),
            "aria2.remove" | "aria2.forceRemove" => self.remove(&p.gid(0)?),
            "aria2.pause" | "aria2.forcePause" => self.act_on("pause", &p.gid(0)?),
            "aria2.unpause" => self.act_on("start", &p.gid(0)?),
            "aria2.pauseAll" | "aria2.forcePauseAll" => self.all("pause", &["active"]),
            "aria2.unpauseAll" => self.all("start", &["paused"]),
            "aria2.purgeDownloadResult" => self.all("remove", &["complete", "error"]),
            "aria2.removeDownloadResult" => self.remove_result(&p.gid(0)?),
            "aria2.tellStatus" => {
                let d = self.find(&p.gid(0)?)?;
                Ok(keys(status(&d), p.keys(1)))
            }
            "aria2.getUris" => Ok(uris(&self.find(&p.gid(0)?)?)),
            "aria2.getFiles" => Ok(files(&self.find(&p.gid(0)?)?)),
            // DDM's peers and servers aren't aria2's to list: none.
            "aria2.getPeers" | "aria2.getServers" => {
                self.find(&p.gid(0)?)?;
                Ok(json!([]))
            }
            "aria2.tellActive" => Ok(self.listed(&["active"], 0, i64::MAX, p.keys(0))?),
            "aria2.tellWaiting" => {
                Ok(self.listed(&["waiting", "paused"], p.int(0)?, p.int(1)?, p.keys(2))?)
            }
            "aria2.tellStopped" => {
                Ok(self.listed(&["complete", "error"], p.int(0)?, p.int(1)?, p.keys(2))?)
            }
            "aria2.getOption" => {
                let d = self.find(&p.gid(0)?)?;
                Ok(json!({ "dir": dir_of(&d), "out": d.file }))
            }
            // DDM's own options (its categories' folders, connections) are its own: none here.
            "aria2.getGlobalOption" => Ok(json!({})),
            "aria2.getGlobalStat" => self.global_stat(),
            "aria2.getVersion" => Ok(json!({
                "version": ARIA2_VERSION,
                "enabledFeatures": ["BitTorrent", "HTTPS", "Metalink"],
                "dannex": env!("CARGO_PKG_VERSION"),
            })),
            "aria2.getSessionInfo" => Ok(json!({ "sessionId": session_id() })),
            // DDM keeps its list itself.
            "aria2.saveSession" => Ok(json!("OK")),
            m => Err(Fault::new(-32601, format!("No such method: {m}"))),
        }
    }

    /// `system.multicall([{methodName, params}, …])`: each call's result in an array of one,
    /// or its fault.
    fn multicall(&self, params: &[Value]) -> Result<Value, Fault> {
        let calls = params
            .first()
            .and_then(Value::as_array)
            .ok_or_else(|| Fault::new(-32602, "Invalid params."))?;
        Ok(Value::Array(
            calls
                .iter()
                .map(|c| {
                    let method = c.get("methodName").and_then(Value::as_str);
                    let params = c
                        .get("params")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    match method {
                        // Not again inside itself.
                        Some("system.multicall") => {
                            Fault::aria2("system.multicall is not allowed inside it").to_json()
                        }
                        Some(m) => match self.call(m, params) {
                            Ok(r) => json!([r]),
                            Err(f) => f.to_json(),
                        },
                        None => Fault::new(-32602, "Invalid params.").to_json(),
                    }
                })
                .collect(),
        ))
    }

    fn ask(&self, cmd: Command) -> Result<String, Fault> {
        let cmd = Command { aria2: true, ..cmd };
        self.backend
            .ask(cmd)
            .ok_or_else(|| Fault::aria2("DDM didn't answer"))
    }

    /// The app's answer as `T`, or its error as a fault.
    fn answer<T: serde::de::DeserializeOwned>(&self, cmd: Command) -> Result<T, Fault> {
        let line = self.ask(cmd)?;
        if let Ok(e) = serde_json::from_str::<ErrorAnswer>(&line)
            && !e.error.is_empty()
        {
            return Err(Fault::aria2(e.error));
        }
        serde_json::from_str(&line).map_err(|e| Fault::aria2(format!("DDM's answer: {e}")))
    }

    fn list(&self) -> Result<ListAnswer, Fault> {
        self.answer(Command {
            query: Some("list".into()),
            ..Default::default()
        })
    }

    fn find(&self, gid: &str) -> Result<DownloadInfo, Fault> {
        let id = id_of(gid).ok_or_else(|| not_found(gid))?;
        self.list()?
            .downloads
            .into_iter()
            .find(|d| d.id == id)
            .ok_or_else(|| not_found(gid))
    }

    /// `aria2.addUri([uri, …], {options}, position)`: the first address (the others are the
    /// same file's mirrors to aria2) added as a link handed to DDM: `dir` and `out` where and
    /// as what it is saved, `header` / `referer` / `user-agent` the request's, `pause` added
    /// without starting.
    fn add_uri(&self, p: &Params) -> Result<Value, Fault> {
        let uris =
            p.0.first()
                .and_then(Value::as_array)
                .ok_or_else(|| Fault::new(-32602, "Invalid params."))?;
        let url = uris
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .find(|u| !u.is_empty())
            .ok_or_else(|| Fault::aria2("No URI to download."))?;
        let cmd = Command {
            url: Some(url.to_owned()),
            ..options(p.0.get(1))
        };
        self.added(cmd)
    }

    /// `aria2.addTorrent(torrent, [uris], {options})`: a .torrent's bytes in base64.
    fn add_torrent(&self, p: &Params) -> Result<Value, Fault> {
        use base64::Engine;
        let text =
            p.0.first()
                .and_then(Value::as_str)
                .ok_or_else(|| Fault::new(-32602, "Invalid params."))?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(text.trim())
            .map_err(|_| Fault::aria2("The torrent isn't base64."))?;
        let cmd = Command {
            torrent_file: Some(bytes),
            ..options(p.0.get(2))
        };
        self.added(cmd)
    }

    fn added(&self, cmd: Command) -> Result<Value, Fault> {
        let a: AddAnswer = self.answer(cmd)?;
        Ok(match a.id {
            Some(id) => json!(gid(id)),
            // A torrent's files looked up first: it joins the list once they are known, under an
            // id not known yet.
            None => json!(PENDING_GID),
        })
    }

    /// `pause` or `start` the download `gid`, answered with its GID; one already so is too.
    fn act_on(&self, action: &str, gid: &str) -> Result<Value, Fault> {
        let id = id_of(gid).ok_or_else(|| not_found(gid))?;
        let done: mdm_ipc::api::ActAnswer = self.answer(Command {
            action: Some(action.into()),
            ids: vec![id],
            ..Default::default()
        })?;
        match done
            .skipped
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.why.as_str())
        {
            Some("no such download") => Err(not_found(gid)),
            Some("complete") => Err(Fault::aria2(format!("GID#{gid} cannot be unpaused now"))),
            _ => Ok(json!(gid)),
        }
    }

    /// `aria2.remove`: off the list, its file kept (as aria2's, which leaves the file); a
    /// running one paused first, then taken off once it has stopped.
    fn remove(&self, gid: &str) -> Result<Value, Fault> {
        let d = self.find(gid)?;
        if d.status == "Downloading" {
            self.act_on("pause", gid)?;
            let end = std::time::Instant::now() + self.settle * 20;
            while self.find(gid)?.status == "Downloading" {
                if std::time::Instant::now() > end {
                    return Err(Fault::aria2(format!("GID#{gid} is still stopping")));
                }
                std::thread::sleep(self.settle);
            }
        }
        self.removed(d.id).map(|_| json!(gid))
    }

    /// `aria2.removeDownloadResult`: a finished (or failed) download off the list.
    fn remove_result(&self, gid: &str) -> Result<Value, Fault> {
        let d = self.find(gid)?;
        if !matches!(state(&d), "complete" | "error") {
            return Err(Fault::aria2(format!(
                "Could not remove download result of GID#{gid}"
            )));
        }
        self.removed(d.id).map(|_| json!("OK"))
    }

    fn removed(&self, id: u64) -> Result<(), Fault> {
        let _: mdm_ipc::api::ActAnswer = self.answer(Command {
            action: Some("remove".into()),
            ids: vec![id],
            ..Default::default()
        })?;
        Ok(())
    }

    /// `action` on every download in one of `states` (aria2's names).
    fn all(&self, action: &str, states: &[&str]) -> Result<Value, Fault> {
        let ids: Vec<u64> = self
            .list()?
            .downloads
            .iter()
            .filter(|d| states.contains(&state(d)))
            .map(|d| d.id)
            .collect();
        if !ids.is_empty() {
            let _: mdm_ipc::api::ActAnswer = self.answer(Command {
                action: Some(action.into()),
                ids,
                ..Default::default()
            })?;
        }
        Ok(json!("OK"))
    }

    /// The downloads in one of `states`, from `offset` (from the end when negative, in reverse
    /// order, as aria2's `tellWaiting` and `tellStopped` take it), at most `num` of them.
    fn listed(
        &self,
        states: &[&str],
        offset: i64,
        num: i64,
        keys: Option<Vec<String>>,
    ) -> Result<Value, Fault> {
        let list: Vec<DownloadInfo> = self
            .list()?
            .downloads
            .into_iter()
            .filter(|d| states.contains(&state(d)))
            .collect();
        let num = usize::try_from(num.max(0)).unwrap_or(usize::MAX);
        let picked: Vec<&DownloadInfo> = if offset >= 0 {
            list.iter().skip(offset as usize).take(num).collect()
        } else {
            let from = list.len() as i64 + offset;
            if from < 0 {
                Vec::new()
            } else {
                list[..=from as usize].iter().rev().take(num).collect()
            }
        };
        Ok(Value::Array(
            picked
                .into_iter()
                .map(|d| keys_ref(status(d), keys.as_deref()))
                .collect(),
        ))
    }

    fn global_stat(&self) -> Result<Value, Fault> {
        let list = self.list()?;
        let count = |states: &[&str]| {
            list.downloads
                .iter()
                .filter(|d| states.contains(&state(d)))
                .count()
                .to_string()
        };
        let stopped = count(&["complete", "error"]);
        Ok(json!({
            "downloadSpeed": list.speed.to_string(),
            "uploadSpeed": "0",
            "numActive": count(&["active"]),
            "numWaiting": count(&["waiting", "paused"]),
            "numStopped": stopped,
            "numStoppedTotal": stopped,
        }))
    }
}

/// The GID answered for a torrent whose files DDM is still looking up.
pub const PENDING_GID: &str = "0000000000000000";

/// A method's parameters, the token taken off.
struct Params(Vec<Value>);

impl Params {
    fn gid(&self, i: usize) -> Result<String, Fault> {
        self.0
            .get(i)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| Fault::new(-32602, "Invalid params."))
    }

    /// A number, as aria2 takes it (a number, or digits in a string).
    fn int(&self, i: usize) -> Result<i64, Fault> {
        match self.0.get(i) {
            Some(Value::Number(n)) => n.as_i64(),
            Some(Value::String(s)) => s.trim().parse().ok(),
            _ => None,
        }
        .ok_or_else(|| Fault::new(-32602, "Invalid params."))
    }

    /// The keys asked for (all when none).
    fn keys(&self, i: usize) -> Option<Vec<String>> {
        self.0.get(i).and_then(Value::as_array).map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
    }
}

/// aria2's options as a command's: where, as what, the request's headers, added paused.
fn options(o: Option<&Value>) -> Command {
    let mut cmd = Command::default();
    let Some(o) = o.and_then(Value::as_object) else {
        return cmd;
    };
    let text = |k: &str| {
        o.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    cmd.dir = text("dir");
    cmd.name = text("out");
    cmd.referer = text("referer");
    cmd.user_agent = text("user-agent");
    cmd.later = text("pause").is_some_and(|p| p == "true");
    // `header`: one "Name: value" or a list of them.
    let headers: Vec<String> = match o.get("header") {
        Some(Value::String(h)) => vec![h.clone()],
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    };
    for h in headers {
        let Some((name, value)) = h.split_once(':') else {
            continue;
        };
        let value = value.trim().to_owned();
        match name.trim().to_ascii_lowercase().as_str() {
            "cookie" => cmd.cookies = Some(value),
            "referer" => cmd.referer = Some(value),
            "user-agent" => cmd.user_agent = Some(value),
            _ => {}
        }
    }
    cmd
}

/// A download's GID: its id in 16 hexadecimal digits.
pub fn gid(id: u64) -> String {
    format!("{id:016x}")
}

/// The id a GID stands for (aria2 also takes a GID's unambiguous start; DDM's whole ones only).
pub fn id_of(gid: &str) -> Option<u64> {
    (gid.len() == 16)
        .then(|| u64::from_str_radix(gid, 16).ok())
        .flatten()
}

fn not_found(gid: &str) -> Fault {
    Fault::aria2(format!("GID {gid} is not found"))
}

/// A download's state in aria2's words.
fn state(d: &DownloadInfo) -> &'static str {
    match d.status.as_str() {
        "Downloading" => "active",
        "Queued" => "waiting",
        "Complete" => "complete",
        "Error" => "error",
        _ => "paused",
    }
}

fn dir_of(d: &DownloadInfo) -> String {
    std::path::Path::new(&d.path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn files(d: &DownloadInfo) -> Value {
    json!([{
        "index": "1",
        "path": d.path,
        "length": d.size.unwrap_or(0).to_string(),
        "completedLength": d.downloaded.to_string(),
        "selected": "true",
        "uris": uris(d),
    }])
}

fn uris(d: &DownloadInfo) -> Value {
    json!([{ "uri": d.url, "status": "used" }])
}

/// `aria2.tellStatus`'s answer for a download, every key.
fn status(d: &DownloadInfo) -> Value {
    let state = state(d);
    let mut s = json!({
        "gid": gid(d.id),
        "status": state,
        "totalLength": d.size.unwrap_or(0).to_string(),
        "completedLength": d.downloaded.to_string(),
        "uploadLength": "0",
        "downloadSpeed": d.speed.to_string(),
        "uploadSpeed": "0",
        "connections": if state == "active" { "1" } else { "0" },
        "dir": dir_of(d),
        "files": files(d),
    });
    match state {
        "error" => {
            s["errorCode"] = json!("1");
            s["errorMessage"] = json!(d.error.clone().unwrap_or_default());
        }
        "complete" => s["errorCode"] = json!("0"),
        _ => {}
    }
    s
}

/// `s` with only the keys asked for (all when none).
fn keys(s: Value, keys: Option<Vec<String>>) -> Value {
    keys_ref(s, keys.as_deref())
}

fn keys_ref(s: Value, keys: Option<&[String]>) -> Value {
    match (s, keys) {
        (Value::Object(o), Some(k)) if !k.is_empty() => Value::Object(
            o.into_iter()
                .filter(|(name, _)| k.iter().any(|w| w == name))
                .collect::<Map<String, Value>>(),
        ),
        (s, _) => s,
    }
}

fn error(id: Value, f: &Fault) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": f.to_json() })
}

/// The same secret, compared in a time that doesn't tell how much of it matched.
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// This run's session id (aria2's `getSessionInfo`): random, made once.
fn session_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| hex::encode(crate::devices::random(20)))
}
