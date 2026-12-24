//! Which Ream the other side has, when the two cannot work together. The
//! protocols of sharing change their names when they change, and a Ream
//! that does not know a name refuses the connection, so that alone says
//! nothing about which version is needed. Every Ream since 0.8.1 also
//! answers this protocol, whose name stays.

use std::time::Duration;

use anyhow::Result;
use iroh::{
    Endpoint, EndpointAddr,
    endpoint::{Connection, VarInt},
};
use semver::Version;
use serde::{Deserialize, Serialize};
use tokio::time::timeout;

use crate::wire;

pub(crate) const ALPN: &[u8] = b"ream/version/1";

/// This Ream's version.
pub const THIS: &str = env!("CARGO_PKG_VERSION");

#[derive(Serialize, Deserialize)]
struct About {
    ream: String,
}

/// Says which Ream this is to someone who asks, and gives theirs.
pub(crate) async fn answer(connection: &Connection) -> Result<String> {
    let talk = async {
        let (mut send, mut recv) = connection.accept_bi().await?;
        let theirs: About = wire::read(&mut recv, 1024).await?;
        wire::write(&mut send, &About { ream: THIS.into() }).await?;
        send.finish()?;
        anyhow::Ok(theirs.ream)
    };
    let theirs = timeout(Duration::from_secs(10), talk).await??;
    // Until they have read it.
    timeout(Duration::from_secs(5), connection.closed())
        .await
        .ok();
    Ok(theirs)
}

/// Which Ream is at `address`, if it says; one from before 0.8.1 does not.
pub(crate) async fn ask(endpoint: &Endpoint, address: EndpointAddr) -> Option<String> {
    let talk = async {
        let connection = endpoint.connect(address, ALPN).await?;
        let (mut send, mut recv) = connection.open_bi().await?;
        wire::write(&mut send, &About { ream: THIS.into() }).await?;
        send.finish()?;
        let theirs: About = wire::read(&mut recv, 1024).await?;
        connection.close(VarInt::from_u32(0), b"thanks");
        anyhow::Ok(theirs.ream)
    };
    timeout(Duration::from_secs(5), talk).await.ok()?.ok()
}

/// Whether `theirs` is newer than this Ream, so that this one needs an
/// update rather than the other.
pub(crate) fn is_theirs_newer(theirs: &str) -> bool {
    match (Version::parse(theirs), Version::parse(THIS)) {
        (Ok(theirs), Ok(mine)) => theirs > mine,
        _ => false,
    }
}
