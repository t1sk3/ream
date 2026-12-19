use std::future::Future;

use anyhow::{Context as _, Result, ensure};
use iroh::{
    Endpoint, EndpointAddr,
    endpoint::{Connection, RecvStream, SendStream},
};
use loro::VersionVector;

/// Protocol name and version, agreed while connecting.
pub const ALPN: &[u8] = b"rustex/sync/0";

/// Peers are not trusted to send sane lengths.
pub const MAX_MESSAGE: usize = 64 * 1024 * 1024;

/// Connects to a peer and exchanges everything either side is missing.
///
/// Returns the peer's update for [`SharedText::import`]. The document stays
/// with its owner, which is the UI thread: merging here would let the user
/// type between the merge and the moment the editor shows it.
///
/// [`SharedText::import`]: crate::SharedText::import
pub async fn sync_with<F>(
    endpoint: &Endpoint,
    peer: impl Into<EndpointAddr>,
    version: VersionVector,
    updates_since: impl FnOnce(VersionVector) -> F,
) -> Result<Vec<u8>>
where
    F: Future<Output = Result<Vec<u8>>>,
{
    let connection = endpoint.connect(peer, ALPN).await?;
    let (mut send, mut recv) = connection.open_bi().await?;
    let update = exchange(&mut send, &mut recv, version, updates_since).await?;
    // The other side closes once it has read our last message.
    send.stopped().await?;
    connection.close(0u32.into(), b"done");
    Ok(update)
}

/// The answering half of [`sync_with`]. The caller decides beforehand whether
/// `connection.remote_id()` is allowed to join.
pub async fn accept_sync<F>(
    connection: &Connection,
    version: VersionVector,
    updates_since: impl FnOnce(VersionVector) -> F,
) -> Result<Vec<u8>>
where
    F: Future<Output = Result<Vec<u8>>>,
{
    let (mut send, mut recv) = connection.accept_bi().await?;
    let update = exchange(&mut send, &mut recv, version, updates_since).await?;
    connection.closed().await;
    Ok(update)
}

async fn exchange<F>(
    send: &mut SendStream,
    recv: &mut RecvStream,
    version: VersionVector,
    updates_since: impl FnOnce(VersionVector) -> F,
) -> Result<Vec<u8>>
where
    F: Future<Output = Result<Vec<u8>>>,
{
    write_message(send, &version.encode()).await?;
    let theirs = VersionVector::decode(&read_message(recv).await?)
        .context("the peer sent an unreadable version")?;
    // Read while writing, so two large updates cannot block each other.
    let missing = updates_since(theirs).await?;
    let (_, update) = tokio::try_join!(
        async {
            write_message(send, &missing).await?;
            send.finish()?;
            Ok(())
        },
        read_message(recv)
    )?;
    Ok(update)
}

async fn write_message(send: &mut SendStream, bytes: &[u8]) -> Result<()> {
    ensure!(bytes.len() <= MAX_MESSAGE, "the document is too large");
    send.write_all(&(bytes.len() as u32).to_be_bytes()).await?;
    send.write_all(bytes).await?;
    Ok(())
}

async fn read_message(recv: &mut RecvStream) -> Result<Vec<u8>> {
    let mut len = [0; 4];
    recv.read_exact(&mut len).await?;
    let len = u32::from_be_bytes(len) as usize;
    ensure!(len <= MAX_MESSAGE, "the peer sent an oversized message");
    let mut bytes = vec![0; len];
    recv.read_exact(&mut bytes).await?;
    Ok(bytes)
}
