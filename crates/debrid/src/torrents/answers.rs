//! What each service's answers about a torrent mean.

use mdm_engine::ServiceFault;
use serde::Deserialize;

use super::{RemoteFile, Status};

/// Real-Debrid's `torrents/info/{id}`.
#[derive(Debug, Deserialize)]
pub(crate) struct RdInfo {
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub progress: f64,
    #[serde(default)]
    pub files: Vec<RdFile>,
    #[serde(default)]
    pub links: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RdFile {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub selected: i64,
}

/// What Real-Debrid's answer means. `waiting_files_selection` is answered by the caller.
pub(crate) fn rd_status(i: RdInfo) -> Status {
    use ServiceFault as F;
    match i.status.as_str() {
        "downloaded" => {
            let chosen: Vec<&RdFile> = i.files.iter().filter(|f| f.selected == 1).collect();
            // One link per chosen file, in order; otherwise (packed in an archive) the service
            // names each link's file itself.
            let files = if chosen.len() == i.links.len() {
                chosen
                    .iter()
                    .zip(&i.links)
                    .map(|(f, l)| RemoteFile {
                        path: f.path.clone(),
                        size: f.bytes,
                        link: l.clone(),
                    })
                    .collect()
            } else {
                i.links
                    .iter()
                    .map(|l| RemoteFile {
                        path: String::new(),
                        size: 0,
                        link: l.clone(),
                    })
                    .collect()
            };
            Status::Ready {
                name: i.filename,
                files,
            }
        }
        "magnet_error" | "dead" => Status::Failed(F::TorrentUnavailable),
        "virus" => Status::Failed(F::FileRefused),
        "error" => Status::Failed(F::ServiceDown),
        what => Status::Working {
            progress: Some((i.progress / 100.0) as f32),
            what: what.replace('_', " "),
        },
    }
}

/// AllDebrid's `magnet/status` entry (v4.1).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AdMagnet {
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub status_code: i64,
    #[serde(default)]
    pub downloaded: u64,
}

/// What AllDebrid's `statusCode` means (Ready is completed by `magnet/files`).
pub(crate) fn ad_status(m: &AdMagnet) -> Option<Status> {
    use ServiceFault as F;
    match m.status_code {
        0..=3 => Some(Status::Working {
            progress: (m.size > 0).then(|| m.downloaded as f32 / m.size as f32),
            what: m.status.to_lowercase(),
        }),
        4 => None,
        11 => Some(Status::Failed(F::FileUnavailable)),
        15 => Some(Status::Failed(F::TorrentUnavailable)),
        _ => Some(Status::Failed(F::Other(if m.status.is_empty() {
            format!("error {}", m.status_code)
        } else {
            m.status.clone()
        }))),
    }
}

/// AllDebrid's `magnet/files` tree: a folder (`n`, `e`) or a file (`n`, `s`, `l`).
#[derive(Debug, Deserialize)]
pub(crate) struct AdNode {
    #[serde(default)]
    pub n: String,
    #[serde(default)]
    pub s: u64,
    pub l: Option<String>,
    #[serde(default)]
    pub e: Vec<AdNode>,
}

pub(crate) fn ad_flatten(nodes: &[AdNode], prefix: &str, out: &mut Vec<RemoteFile>) {
    for n in nodes {
        let path = if prefix.is_empty() {
            n.n.clone()
        } else {
            format!("{prefix}/{}", n.n)
        };
        match &n.l {
            Some(l) => out.push(RemoteFile {
                path,
                size: n.s,
                link: l.clone(),
            }),
            None => ad_flatten(&n.e, &path, out),
        }
    }
}

/// Premiumize's `transfer/list` entry.
#[derive(Debug, Deserialize)]
pub(crate) struct PmTransfer {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub progress: Option<f64>,
    #[serde(default)]
    pub message: Option<String>,
    pub folder_id: Option<String>,
    pub file_id: Option<String>,
}

pub(crate) fn pm_working(t: &PmTransfer) -> Option<Status> {
    match t.status.as_str() {
        "finished" | "seeding" => None,
        "error" | "deleted" | "banned" | "timeout" => Some(Status::Failed(ServiceFault::Other(
            t.message
                .clone()
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| t.status.clone()),
        ))),
        what => Some(Status::Working {
            progress: t.progress.map(|p| p as f32),
            what: what.to_owned(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_debrids_documented_states() {
        let ready: RdInfo = serde_json::from_str(
            r#"{"id":"T","filename":"Show","hash":"h","bytes":3,"original_bytes":4,"host":"real-debrid.com",
            "split":2000,"progress":100,"status":"downloaded","added":"2026-11-06T00:00:00.000Z",
            "files":[{"id":1,"path":"/Show/a.mkv","bytes":2,"selected":1},{"id":2,"path":"/Show/x.nfo","bytes":1,"selected":0},
            {"id":3,"path":"/Show/b.mkv","bytes":1,"selected":1}],
            "links":["https://real-debrid.com/d/A","https://real-debrid.com/d/B"],"ended":"2026-11-06T00:00:00.000Z"}"#,
        )
        .unwrap();
        let Status::Ready { name, files } = rd_status(ready) else {
            panic!("ready")
        };
        assert_eq!(name, "Show");
        assert_eq!(
            files
                .iter()
                .map(|f| (f.path.as_str(), f.link.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("/Show/a.mkv", "https://real-debrid.com/d/A"),
                ("/Show/b.mkv", "https://real-debrid.com/d/B")
            ]
        );
        let busy: RdInfo = serde_json::from_str(
            r#"{"status":"downloading","progress":42.5,"files":[],"links":[]}"#,
        )
        .unwrap();
        assert_eq!(
            rd_status(busy),
            Status::Working {
                progress: Some(0.425),
                what: "downloading".into()
            }
        );
        let dead: RdInfo = serde_json::from_str(r#"{"status":"dead"}"#).unwrap();
        assert_eq!(
            rd_status(dead),
            Status::Failed(ServiceFault::TorrentUnavailable)
        );
    }

    #[test]
    fn alldebrids_documented_codes_and_tree() {
        let m = |code, status: &str| AdMagnet {
            filename: "x".into(),
            size: 100,
            status: status.into(),
            status_code: code,
            downloaded: 25,
        };
        assert_eq!(
            ad_status(&m(1, "Downloading")),
            Some(Status::Working {
                progress: Some(0.25),
                what: "downloading".into()
            })
        );
        assert_eq!(ad_status(&m(4, "Ready")), None);
        assert_eq!(
            ad_status(&m(15, "File not available - no peer")),
            Some(Status::Failed(ServiceFault::TorrentUnavailable))
        );
        let tree: Vec<AdNode> = serde_json::from_str(
            r#"[{"n":"Show","e":[{"n":"a.mkv","s":2,"l":"https://alldebrid.com/f/A"},{"n":"Sub","e":[{"n":"b.srt","s":1,"l":"https://alldebrid.com/f/B"}]}]}]"#,
        )
        .unwrap();
        let mut files = Vec::new();
        ad_flatten(&tree, "", &mut files);
        assert_eq!(
            files
                .iter()
                .map(|f| (f.path.as_str(), f.size))
                .collect::<Vec<_>>(),
            vec![("Show/a.mkv", 2), ("Show/Sub/b.srt", 1)]
        );
    }
}
