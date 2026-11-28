//! The lab server over HTTPS: each connection's ClientHello read first (a browser's or not), then
//! served as over HTTP.

use super::*;

/// The lab server over HTTPS (`Config::tls`): each connection's ClientHello is read first, and
/// whether it is a browser's noted for `browser_only` (`LogEntry::browser_tls`), then its
/// requests are served as over HTTP (HTTP/1.1).
pub(super) async fn serve_tls(
    listener: TcpListener,
    app: Router,
    config: Arc<tokio_rustls::rustls::ServerConfig>,
    shared: Arc<Shared>,
    conn_rate: Option<u64>,
) {
    use hyper_util::rt::{TokioExecutor, TokioIo};
    loop {
        let Ok((tcp, peer)) = listener.accept().await else {
            continue;
        };
        let (app, config, shared) = (app.clone(), config.clone(), shared.clone());
        tokio::spawn(async move {
            let accepting = tokio_rustls::LazyConfigAcceptor::new(
                tokio_rustls::rustls::server::Acceptor::default(),
                tcp,
            );
            let Ok(start) = accepting.await else {
                return;
            };
            let grease = start
                .client_hello()
                .cipher_suites()
                .iter()
                .any(|c| is_grease(u16::from(*c)));
            shared.browser_tls.lock().unwrap().insert(peer, grease);
            let Ok(tls) = start.into_stream(config).await else {
                return;
            };
            let svc = app.layer(axum::Extension(ConnectInfo(peer)));
            let svc = hyper_util::service::TowerToHyperService::new(svc);
            // HTTP/1.1, or HTTP/2 when the handshake chose it (`Config::h2`).
            let _ = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new())
                .serve_connection(TokioIo::new(crate::paced::Paced::new(tls, conn_rate)), svc)
                .await;
        });
    }
}

/// A GREASE value (RFC 8701: 0x0A0A, 0x1A1A … 0xFAFA), which Chrome's TLS puts among its
/// cipher suites and extensions so that servers keep tolerating unknown ones.
fn is_grease(v: u16) -> bool {
    v & 0x0f0f == 0x0a0a && v >> 8 == v & 0xff
}
