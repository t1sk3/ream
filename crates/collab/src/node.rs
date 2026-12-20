//! Talks to a server that keeps projects for someone, about which ones. The
//! work on a project itself happens in a session, which the server hosts.

use std::{path::PathBuf, sync::Arc, thread, time::Duration};

use anyhow::{Context as _, Result, bail, ensure};
use futures_channel::oneshot;
use iroh::{Endpoint, EndpointAddr, endpoint::Incoming};
use serde::{Deserialize, Serialize};
use tokio::time::timeout;

use crate::{
    ProjectId, Reach, Secret,
    identity::Identity,
    network::{Invite, bind_for, is_same_secret, reach_of, wait_until_reachable},
    wire,
};

const ALPN: &[u8] = b"rustex/node/1";
const CODE_PREFIX: &str = "rustex-server-";
/// Lists of projects and invites are short.
const MAX_WORDS: usize = 1024 * 1024;
/// A large project takes a while to copy.
const PATIENCE: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    /// Join the session with this invite, and keep a copy of the project.
    Keep {
        invite: String,
    },
    List,
    Forget(ProjectId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reply {
    Kept(Kept),
    Projects(Vec<Kept>),
    Forgotten,
    Failed(String),
}

/// A project on a server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    pub id: ProjectId,
    pub name: String,
    /// For the owner. Whoever has it may also decide about others.
    pub invite: String,
}

#[derive(Serialize, Deserialize)]
struct Asked {
    secret: Secret,
    request: Request,
}

/// Whether this looks like the code of a server.
pub fn is_code(text: &str) -> bool {
    Invite::parse(text, CODE_PREFIX).is_ok()
}

/// Asks the server with this code for something. Runs on a thread of its own,
/// so that callers need no runtime.
pub fn ask(code: &str, request: Request, reach: Reach) -> oneshot::Receiver<Result<Reply>> {
    let (answer, receiver) = oneshot::channel();
    let code = Invite::parse(code, CODE_PREFIX);
    thread::spawn(move || {
        let result = code.and_then(|it| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            runtime.block_on(ask_for(it, request, reach))
        });
        answer.send(result).ok();
    });
    receiver
}

async fn ask_for(code: Invite, request: Request, reach: Reach) -> Result<Reply> {
    let reach = reach_of(&code.host, reach);
    let me = Identity::take(None).await?;
    let endpoint = bind_for(ALPN, reach, &me, false).await?;
    let result = async {
        let connecting = endpoint.connect(code.host, ALPN);
        let connection = timeout(Duration::from_secs(40), connecting).await;
        let connection = connection.ok().and_then(Result::ok);
        let connection = connection.context("The server cannot be reached")?;
        let (mut send, mut recv) = connection.open_bi().await?;
        let asked = Asked {
            secret: code.secret,
            request,
        };
        wire::write(&mut send, &asked).await?;
        send.finish()?;
        let reply = timeout(PATIENCE, wire::read(&mut recv, MAX_WORDS)).await?;
        match reply.context("The server gave no answer. Is its code still right?")? {
            Reply::Failed(reason) => bail!("The server says: {reason}"),
            reply => Ok(reply),
        }
    };
    let result = result.await;
    endpoint.close().await;
    result
}

/// The side of a server that answers questions.
pub struct Desk {
    endpoint: Endpoint,
    secret: Secret,
    /// Nobody else may use the key meanwhile.
    _me: Identity,
}

impl Desk {
    /// `identity` has the key by which others find the server.
    pub async fn open(reach: Reach, identity: PathBuf, secret: Secret) -> Result<Self> {
        let me = Identity::take(Some(&identity)).await?;
        ensure!(
            me.is_lasting(),
            "{} is in use. Is the server running already?",
            identity.display()
        );
        let endpoint = bind_for(ALPN, reach.clone(), &me, true).await?;
        wait_until_reachable(&endpoint, &reach).await?;
        Ok(Self {
            endpoint,
            secret,
            _me: me,
        })
    }

    /// Lets its owner use the server.
    pub fn code(&self) -> Result<String> {
        let code = Invite {
            host: self.address(),
            secret: self.secret,
        };
        code.to_text(CODE_PREFIX)
    }

    fn address(&self) -> EndpointAddr {
        self.endpoint.addr()
    }

    /// Answers until the endpoint closes. `answer` may block.
    pub async fn work(self, answer: impl Fn(Request) -> Reply + Send + Sync + 'static) {
        let answer = Arc::new(answer);
        while let Some(incoming) = self.endpoint.accept().await {
            let (secret, answer) = (self.secret, answer.clone());
            tokio::spawn(async move {
                // Whatever goes wrong here concerns only this one.
                serve(incoming, secret, answer).await.ok();
            });
        }
    }
}

async fn serve(
    incoming: Incoming,
    secret: Secret,
    answer: Arc<impl Fn(Request) -> Reply + Send + Sync + 'static>,
) -> Result<()> {
    let asking = async {
        let connection = incoming.await?;
        let (send, mut recv) = connection.accept_bi().await?;
        let asked: Asked = wire::read(&mut recv, MAX_WORDS).await?;
        anyhow::Ok((connection, send, asked))
    };
    let (_connection, mut send, asked) = timeout(Duration::from_secs(20), asking).await??;
    let reply = if is_same_secret(&secret, &asked.secret) {
        tokio::task::spawn_blocking(move || answer(asked.request)).await?
    } else {
        Reply::Failed("this code is not valid".into())
    };
    wire::write(&mut send, &reply).await?;
    send.finish()?;
    timeout(Duration::from_secs(5), send.stopped()).await.ok();
    Ok(())
}
