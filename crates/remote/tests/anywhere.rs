//! Reach from anywhere, end to end on 127.0.0.1 only: a paired phone dials DDM's NodeId through a
//! relay of the test's own (no direct path), opens a stream, speaks TLS pinned to DDM's authority
//! inside it (server name `localhost`), and uses the same API: the list, a range of a download's
//! file, the events. A device whose NodeId isn't paired is refused; a paired NodeId with another
//! device's token gets nothing.

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt, Empty};
use mdm_reach::iroh::SecretKey;

mod common;
use common::{client, paired, start_answering};

fn config(map: mdm_reach::iroh::RelayMap) -> mdm_reach::Config {
    mdm_reach::Config {
        relays: mdm_reach::Relays::Map(map),
        direct: false,
        loopback: true,
        lookup: false,
        relay_tls: Some(mdm_reach::iroh::tls::CaTlsConfig::insecure_skip_verify()),
    }
}

/// A phone's request over a stream to DDM's node: TLS pinned to `ca`, one HTTP/1.1 request.
async fn ask(
    phone: &mdm_reach::iroh::Endpoint,
    to: mdm_reach::iroh::EndpointAddr,
    ca: &[u8],
    req: http::Request<Empty<Bytes>>,
) -> Result<(http::StatusCode, http::HeaderMap, Vec<u8>), String> {
    let (_conn, stream) = mdm_reach::open(phone, to).await?;
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(rustls::pki_types::CertificateDer::from(ca.to_vec()))
        .map_err(|e| e.to_string())?;
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|e| e.to_string())?
    .with_root_certificates(roots)
    .with_no_client_auth();
    let name = rustls::pki_types::ServerName::try_from("localhost").unwrap();
    let tls = tokio_rustls::TlsConnector::from(Arc::new(tls))
        .connect(name, stream)
        .await
        .map_err(|e| e.to_string())?;
    let (mut send, conn) = hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(tls))
        .await
        .map_err(|e| e.to_string())?;
    tokio::spawn(conn);
    let res = send.send_request(req).await.map_err(|e| e.to_string())?;
    let (parts, body) = res.into_parts();
    let body = if parts
        .headers
        .get("content-type")
        .is_some_and(|t| t == "text/event-stream")
    {
        // Events: the first one only.
        let mut b = body;
        match tokio::time::timeout(Duration::from_secs(10), b.frame()).await {
            Ok(Some(Ok(f))) => f.into_data().map(|d| d.to_vec()).unwrap_or_default(),
            _ => Vec::new(),
        }
    } else {
        body.collect()
            .await
            .map_err(|e| e.to_string())?
            .to_bytes()
            .to_vec()
    };
    Ok((parts.status, parts.headers, body))
}

fn get(path: &str, token: &str, range: Option<&str>) -> http::Request<Empty<Bytes>> {
    let mut b = http::Request::get(path)
        .header("host", "localhost")
        .header("authorization", format!("Bearer {token}"));
    if let Some(r) = range {
        b = b.header("range", r);
    }
    b.body(Empty::new()).unwrap()
}

#[test]
fn a_paired_phone_uses_the_api_from_anywhere() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("film.mp4");
    std::fs::write(
        &file,
        (0..100_000u32)
            .map(|i| (i % 251) as u8)
            .collect::<Vec<u8>>(),
    )
    .unwrap();
    let path = file.to_string_lossy().into_owned();
    let answers: common::Answers =
        Arc::new(move |cmd: &mdm_ipc::Command| match cmd.query.as_deref() {
            Some("file") => Some(
                serde_json::to_string(&mdm_ipc::api::FileAnswer {
                    file: "film.mp4".into(),
                    path: Some(path.clone()),
                    part: None,
                    size: Some(100_000),
                })
                .unwrap(),
            ),
            _ => None,
        });
    let (remote, base, _seen, _d) = start_answering(&rt, answers);
    rt.block_on(async {
        let (map, url, _relay) = mdm_reach::iroh::test_utils::run_relay_server()
            .await
            .unwrap();
        remote.set_reach(mdm_remote::reach::Settings {
            on: true,
            config: config(map.clone()),
        });
        assert!(
            remote.reach_online(Duration::from_secs(15)).await,
            "reach runs"
        );
        let node = remote.node_id().unwrap();
        assert_eq!(node.len(), 64);
        // The pairing QR code carries it beside the pin.
        assert!(
            remote
                .pairing_link(&base, "12345678")
                .ends_with(&format!("&node={node}"))
        );
        // Paired on the home network, with its NodeId.
        let phone_key = SecretKey::generate();
        let phone_node = mdm_reach::node_id(&phone_key.public());
        let c = client();
        let code = remote.start_pairing();
        tokio::time::sleep(mdm_remote::pairing::PACE).await;
        let r: serde_json::Value = c
            .post(format!("{base}api/pair"))
            .json(&serde_json::json!({ "code": code, "name": "Pixel", "node": phone_node }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(r["node"], node, "the pairing's answer names DDM's node");
        let token = r["token"].as_str().unwrap().to_owned();
        let ca = remote.authority().unwrap();
        // Where DDM is found now, told to the paired phone itself (no lookup needed to dial).
        let where_: serde_json::Value = c
            .get(format!("{base}api/reach"))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(where_["node"], node);
        assert_eq!(where_["relay"], url.to_string());
        assert!(
            where_["addrs"].is_array() && where_["home"].is_array(),
            "{where_}"
        );
        let anyone = c.get(format!("{base}api/reach")).send().await.unwrap();
        assert_eq!(anyone.status(), 401, "paired devices only");
        // Away: through the relay alone.
        let phone = mdm_reach::client(phone_key, &config(map.clone()))
            .await
            .unwrap();
        let to = remote.reach_addr().unwrap();
        let (status, _, body) = ask(&phone, to.clone(), &ca, get("/api/list", &token, None))
            .await
            .unwrap();
        assert_eq!(status, 200);
        assert!(String::from_utf8_lossy(&body).contains("\"seen\":\"list\""));
        let (status, h, body) = ask(
            &phone,
            to.clone(),
            &ca,
            get("/api/file/1", &token, Some("bytes=1000-1999")),
        )
        .await
        .unwrap();
        assert_eq!(status, 206);
        assert_eq!(h["content-range"], "bytes 1000-1999/100000");
        assert_eq!(
            body,
            (1000..2000u32)
                .map(|i| (i % 251) as u8)
                .collect::<Vec<u8>>()
        );
        let (status, _, body) = ask(&phone, to.clone(), &ca, get("/api/events", &token, None))
            .await
            .unwrap();
        assert_eq!(status, 200);
        assert!(
            String::from_utf8_lossy(&body).starts_with("event: outbox"),
            "{}",
            String::from_utf8_lossy(&body)
        );
        // Another paired device's token over this phone's node: nothing.
        let other = paired(&remote, &base, &c).await;
        let (status, _, _) = ask(&phone, to.clone(), &ca, get("/api/list", &other, None))
            .await
            .unwrap();
        assert_eq!(status, 401);
        // A NodeId no device has: refused before any HTTP.
        let stranger = mdm_reach::client(SecretKey::generate(), &config(map))
            .await
            .unwrap();
        let r = tokio::time::timeout(
            Duration::from_secs(15),
            ask(&stranger, to, &ca, get("/api/list", &token, None)),
        )
        .await;
        assert!(matches!(r, Ok(Err(_))), "refused: {r:?}");
    });
    remote.stop();
}
