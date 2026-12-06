//! Two iroh nodes on 127.0.0.1 only (a relay of their own there, nothing on the network): a paired
//! device reaches the DDM through the relay alone, and directly; one that isn't paired is refused
//! before any stream.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use mdm_reach::iroh::SecretKey;
use mdm_reach::{Config, Relays};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn config(relays: Relays, direct: bool) -> Config {
    Config {
        relays,
        direct,
        loopback: true,
        lookup: false,
        relay_tls: Some(mdm_reach::iroh::tls::CaTlsConfig::insecure_skip_verify()),
    }
}

/// A DDM that echoes each stream back, upper-cased, and notes who sent it; `paired` its devices.
async fn ddm(config: Config, paired: Vec<String>) -> (mdm_reach::Reach, Arc<Mutex<Vec<String>>>) {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let log = heard.clone();
    let allowed: mdm_reach::Allowed = Arc::new(move |id: &str| paired.iter().any(|p| p == id));
    let serve: mdm_reach::Serve = Arc::new(move |mut s, who| {
        let log = log.clone();
        Box::pin(async move {
            let mut buf = Vec::new();
            if s.read_to_end(&mut buf).await.is_ok() {
                log.lock().unwrap().push(who);
                let _ = s.write_all(&buf.to_ascii_uppercase()).await;
                let _ = s.shutdown().await;
            }
        })
    });
    let r = mdm_reach::Reach::start(SecretKey::generate(), config, allowed, serve)
        .await
        .unwrap();
    (r, heard)
}

/// Sends `msg` on a new stream to `to` from `client`, and reads the answer.
async fn ask(
    client: &mdm_reach::iroh::Endpoint,
    to: mdm_reach::iroh::EndpointAddr,
    msg: &[u8],
) -> Result<(Vec<u8>, String), String> {
    let (conn, mut s) = mdm_reach::open(client, to).await?;
    s.write_all(msg).await.map_err(|e| e.to_string())?;
    s.shutdown().await.map_err(|e| e.to_string())?;
    let mut back = Vec::new();
    s.read_to_end(&mut back).await.map_err(|e| e.to_string())?;
    Ok((back, mdm_reach::path_of(&conn)))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_paired_device_reaches_it_through_the_relay_alone() {
    let (map, _url, _server) = mdm_reach::iroh::test_utils::run_relay_server()
        .await
        .unwrap();
    let phone_key = SecretKey::generate();
    let phone_id = mdm_reach::node_id(&phone_key.public());
    // No direct path on either side: the relay is the only way.
    let (ddm, heard) = ddm(
        config(Relays::Map(map.clone()), false),
        vec![phone_id.clone()],
    )
    .await;
    assert!(
        ddm.online(Duration::from_secs(10)).await,
        "the DDM reaches its relay"
    );
    let phone = mdm_reach::client(phone_key, &config(Relays::Map(map), false))
        .await
        .unwrap();
    let (back, path) = ask(&phone, ddm.addr(), b"get /api/list").await.unwrap();
    assert_eq!(back, b"GET /API/LIST");
    assert!(path.starts_with("relayed"), "{path}");
    assert_eq!(*heard.lock().unwrap(), vec![phone_id]);
    ddm.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_paired_device_reaches_it_directly() {
    let phone_key = SecretKey::generate();
    let phone_id = mdm_reach::node_id(&phone_key.public());
    let (ddm, _heard) = ddm(config(Relays::Off, true), vec![phone_id]).await;
    let phone = mdm_reach::client(phone_key, &config(Relays::Off, true))
        .await
        .unwrap();
    // Its direct addresses (127.0.0.1 here), no relay at all.
    let mut addr = ddm.addr();
    for _ in 0..100 {
        if !addr.addrs.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        addr = ddm.addr();
    }
    let (back, path) = ask(&phone, addr, b"range bytes=0-9").await.unwrap();
    assert_eq!(back, b"RANGE BYTES=0-9");
    assert!(path.starts_with("direct"), "{path}");
    ddm.close().await;
}

/// What a phone hands iroh decides how it gets through. Told the DDM's whole address (its relay
/// and its direct addresses, as `/api/reach` gives them) it goes straight there from the first
/// packet; told the NodeId and relay only (what n0's address lookup holds, relay only), it starts
/// through the relay and goes direct once a hole is punched; told the NodeId alone (the lookup
/// can't be reached), it can't find the DDM at all. Timings are printed (`--nocapture`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_device_told_the_whole_address_goes_direct_from_the_start() {
    use std::time::Instant;
    let (map, url, _server) = mdm_reach::iroh::test_utils::run_relay_server()
        .await
        .unwrap();
    let phone_key = SecretKey::generate();
    let phone_id = mdm_reach::node_id(&phone_key.public());
    let (ddm, _heard) = ddm(
        config(Relays::Map(map.clone()), true),
        vec![phone_id.clone()],
    )
    .await;
    assert!(ddm.online(Duration::from_secs(10)).await);
    let mut whole = ddm.addr();
    for _ in 0..100 {
        if whole.ip_addrs().next().is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        whole = ddm.addr();
    }
    let id = whole.id;
    // Each way on a phone endpoint of its own (nothing learnt from the one before).
    let dial = async |to: mdm_reach::iroh::EndpointAddr| {
        let phone = mdm_reach::client(phone_key.clone(), &config(Relays::Map(map.clone()), true))
            .await
            .unwrap();
        let since = Instant::now();
        let r = tokio::time::timeout(Duration::from_secs(10), mdm_reach::open(&phone, to)).await;
        let Ok(Ok((conn, _))) = r else {
            phone.close().await;
            return (None, None, String::new());
        };
        let connected = since.elapsed();
        let first = mdm_reach::path_of(&conn);
        let mut direct = None;
        while since.elapsed() < Duration::from_secs(15) {
            if mdm_reach::relayed_now(&conn) == Some(false) {
                direct = Some(since.elapsed());
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        conn.close(0u32.into(), b"done");
        phone.close().await;
        (Some(connected), direct, first)
    };
    let ms = |d: Option<Duration>| d.map_or("never".into(), |d| format!("{} ms", d.as_millis()));
    let relay_only = mdm_reach::iroh::EndpointAddr::new(id).with_relay_url(url.clone());
    let (c1, d1, p1) = dial(relay_only).await;
    let (c2, d2, _) = dial(mdm_reach::iroh::EndpointAddr::new(id)).await;
    let (c3, d3, p3) = dial(whole).await;
    println!(
        "NodeId and relay (the lookup's): connected {}, first path {p1}, direct after {}",
        ms(c1),
        ms(d1)
    );
    println!(
        "NodeId alone (no lookup):         connected {}, direct after {}",
        ms(c2),
        ms(d2)
    );
    println!(
        "the whole address (/api/reach):   connected {}, first path {p3}, direct after {}",
        ms(c3),
        ms(d3)
    );
    assert!(c1.is_some() && p1.starts_with("relayed"), "{p1}");
    assert!(c2.is_none(), "nothing to dial without the lookup");
    assert!(
        p3.starts_with("direct"),
        "direct from the first packet: {p3}"
    );
    ddm.close().await;
}

/// A device that isn't paired (another key) is closed after the handshake: no stream is served.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_unpaired_device_is_refused_before_any_stream() {
    let (map, _url, _server) = mdm_reach::iroh::test_utils::run_relay_server()
        .await
        .unwrap();
    let (ddm, heard) = ddm(
        config(Relays::Map(map.clone()), false),
        vec!["ab".repeat(32)],
    )
    .await;
    assert!(ddm.online(Duration::from_secs(10)).await);
    let stranger = mdm_reach::client(SecretKey::generate(), &config(Relays::Map(map), false))
        .await
        .unwrap();
    let r = tokio::time::timeout(Duration::from_secs(15), ask(&stranger, ddm.addr(), b"x"))
        .await
        .expect("an answer in time");
    assert!(r.is_err(), "refused: {r:?}");
    assert!(heard.lock().unwrap().is_empty(), "nothing served");
    ddm.close().await;
}

/// The key is made once and kept: the same NodeId at the next start.
#[test]
fn the_key_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("reach").join("node.key");
    let a = mdm_reach::load_key(&path);
    let b = mdm_reach::load_key(&path);
    assert_eq!(a.public(), b.public());
    assert_eq!(std::fs::read(&path).unwrap().len(), 32);
}
