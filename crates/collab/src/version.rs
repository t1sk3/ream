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
        tidy(&theirs.ream)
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
        tidy(&theirs.ream)
    };
    timeout(Duration::from_secs(5), talk).await.ok()?.ok()
}

/// Anyone can answer or ask, and what they say appears in the interface, so
/// only the numbers of it count.
pub(crate) fn tidy(theirs: &str) -> Result<String> {
    let it = Version::parse(theirs)?;
    Ok(format!("{}.{}.{}", it.major, it.minor, it.patch))
}

/// Whether `theirs` is newer than this Ream, so that this one needs an
/// update rather than the other.
pub(crate) fn is_theirs_newer(theirs: &str) -> bool {
    is_newer(theirs, THIS)
}

pub(crate) fn is_newer(one: &str, other: &str) -> bool {
    match (Version::parse(one), Version::parse(other)) {
        (Ok(one), Ok(other)) => one > other,
        _ => false,
    }
}

/// For a host, when someone with the version `theirs` could not join.
pub fn tried_to_join(theirs: &str) -> String {
    if is_theirs_newer(theirs) {
        tr!(
            "Someone with Ream {theirs} tried to join, which cannot share with this Ream {mine}. Install Ream {theirs} to let them in.",
            theirs = theirs,
            mine = THIS
        )
    } else {
        tr!(
            "Someone with Ream {theirs} tried to join. This session needs Ream {mine}.",
            theirs = theirs,
            mine = THIS
        )
    }
    .to_string()
}

/// For whoever runs a server, when someone with the version `theirs` could
/// not use it.
pub(crate) fn tried_to_use_server(theirs: &str) -> String {
    let who = if is_theirs_newer(theirs) {
        format!("This server needs Ream {theirs}")
    } else {
        format!("They need Ream {THIS}")
    };
    format!(
        "Someone with Ream {theirs} tried to use this server, which has Ream {THIS}. The two cannot work together. {who}."
    )
}

/// For someone who gets changes from a newer Ream, through a folder or a
/// server, that this one cannot read.
pub fn cannot_read(theirs: &str) -> String {
    tr!(
        "Someone has Ream {theirs}, and this Ream {mine} cannot read what they changed. Install Ream {theirs} to get it.",
        theirs = theirs,
        mine = THIS
    )
    .to_string()
}

/// For two who have the same shared folder open, and cannot connect.
pub fn cannot_connect(theirs: &str) -> String {
    if is_theirs_newer(theirs) {
        tr!(
            "Someone with Ream {theirs} has the project open too, but cannot connect to this Ream {mine}. Install Ream {theirs} to see each other.",
            theirs = theirs,
            mine = THIS
        )
    } else {
        tr!(
            "Someone with Ream {theirs} has the project open too, but cannot connect to this Ream {mine}. They need Ream {mine} to see each other.",
            theirs = theirs,
            mine = THIS
        )
    }
    .to_string()
}

#[cfg(test)]
pub(crate) mod tests;
