//! A stand-in for the desktop's side of "from anywhere", for testing the phone before DDM itself
//! answers over iroh: an endpoint (n0's lookup and relays, as the phone's) that hands each
//! `ddm/remote/1` stream to DDM's remote control on this computer.
//!
//!     cargo run --example testpeer -- 8463
//!
//! It prints its id: give it to the phone in the pairing link (`&node=<id>`).

use iroh::endpoint::{Connection, presets};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::Endpoint;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

#[derive(Debug, Clone)]
struct ToRemoteControl(u16);

impl ProtocolHandler for ToRemoteControl {
    async fn accept(&self, connection: Connection) -> Result<(), AcceptError> {
        eprintln!("phone connected: {}", connection.remote_id().fmt_short());
        while let Ok((mut send, mut recv)) = connection.accept_bi().await {
            let port = self.0;
            tokio::spawn(async move {
                let Ok(tcp) = TcpStream::connect(("127.0.0.1", port)).await else { return };
                let (mut r, mut w) = tcp.into_split();
                let up = async {
                    tokio::io::copy(&mut recv, &mut w).await.ok();
                    w.shutdown().await.ok();
                };
                let down = async {
                    tokio::io::copy(&mut r, &mut send).await.ok();
                    send.finish().ok();
                };
                tokio::join!(up, down);
            });
        }
        Ok(())
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let port: u16 = std::env::args().nth(1).and_then(|p| p.parse().ok()).unwrap_or(8463);
    let endpoint = Endpoint::bind(presets::N0).await?;
    let _router = Router::builder(endpoint.clone()).accept(ddm_tunnel::ALPN, ToRemoteControl(port)).spawn();
    endpoint.online().await;
    println!("node={}", endpoint.id());
    tokio::signal::ctrl_c().await?;
    Ok(())
}
