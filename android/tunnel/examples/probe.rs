//! Whether a DDM's iroh endpoint can be reached by its NodeId alone, from this computer:
//!
//!     cargo run --example probe -- <NodeId>
//!
//! An unpaired id (this probe's) is refused by DDM right after the handshake (403, not-paired):
//! that refusal proves the NodeId was found and reached; a timeout says it wasn't.

use std::time::{Duration, Instant};

use iroh::endpoint::presets;
use iroh::{Endpoint, EndpointAddr, EndpointId};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let node: EndpointId = std::env::args().nth(1).expect("a NodeId").parse()?;
    let endpoint = Endpoint::bind(presets::N0).await?;
    let started = Instant::now();
    let result = tokio::time::timeout(Duration::from_secs(30), endpoint.connect(EndpointAddr::new(node), ddm_tunnel::ALPN)).await;
    match result {
        Err(_) => println!("timeout after {:?}: not found or not reached", started.elapsed()),
        Ok(Err(e)) => println!("connect failed after {:?}: {e:#}", started.elapsed()),
        Ok(Ok(conn)) => {
            println!("connected after {:?}", started.elapsed());
            let why = tokio::time::timeout(Duration::from_secs(10), conn.closed()).await;
            println!("then: {why:?}");
        }
    }
    endpoint.close().await;
    Ok(())
}
