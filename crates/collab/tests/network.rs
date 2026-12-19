use std::time::Duration;

use anyhow::Result;
use iroh::{Endpoint, EndpointAddr, RelayMode, TransportAddr, endpoint::presets};
use rustex_collab::{ALPN, SharedText, accept_sync, sync_with};
use rustex_project::TextEdit;

async fn sync(host_endpoint: Endpoint, guest_endpoint: Endpoint, addr: EndpointAddr) {
    let mut host = SharedText::new("shared").unwrap();
    let mut guest = SharedText::from_snapshot(&host.snapshot().unwrap()).unwrap();
    // Large enough that both sides must read and write at the same time.
    let long = "é".repeat(400_000);
    host.apply_local(&[TextEdit::new(0..0, format!("host{long} "))])
        .unwrap();
    guest
        .apply_local(&[TextEdit::new(6..6, format!(" {long}guest"))])
        .unwrap();

    let server = tokio::spawn(async move {
        let connection = host_endpoint.accept().await.unwrap().await.unwrap();
        let version = host.version();
        let update = accept_sync(&connection, version, async |theirs| -> Result<_> {
            host.updates_since(&theirs)
        })
        .await
        .unwrap();
        host.import(&update).unwrap();
        host.text()
    });
    let update = tokio::time::timeout(
        Duration::from_secs(30),
        sync_with(&guest_endpoint, addr, guest.version(), async |theirs| {
            guest.updates_since(&theirs)
        }),
    )
    .await
    .expect("sync timed out")
    .unwrap();
    guest.import(&update).unwrap();

    assert_eq!(guest.text(), format!("host{long} shared {long}guest"));
    assert_eq!(server.await.unwrap(), guest.text());
}

/// Two endpoints on this machine, without relays, discovery or internet.
#[tokio::test]
async fn endpoints_sync_both_ways_directly() {
    let bind = || async {
        Endpoint::builder(presets::Minimal)
            .relay_mode(RelayMode::Disabled)
            .alpns(vec![ALPN.to_vec()])
            .bind()
            .await
            .unwrap()
    };
    let (host, guest) = (bind().await, bind().await);
    let addr = host.addr();
    sync(host, guest, addr).await;
}

/// The path peers use when no direct connection is possible. Run by hand:
/// `cargo test -p rustex-collab --test network -- --ignored`
#[tokio::test]
#[ignore = "needs internet and the public iroh relays"]
async fn endpoints_sync_through_a_relay() {
    let bind = || async {
        let endpoint = Endpoint::builder(presets::N0)
            .alpns(vec![ALPN.to_vec()])
            .clear_ip_transports()
            .bind()
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(20), endpoint.online())
            .await
            .expect("no relay reachable");
        endpoint
    };
    let (host, guest) = (bind().await, bind().await);
    let addr = host.addr();
    assert!(
        addr.addrs
            .iter()
            .all(|addr| matches!(addr, TransportAddr::Relay(_)))
    );
    sync(host, guest, addr).await;
}
