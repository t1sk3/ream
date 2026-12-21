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

const ALPN: &[u8] = b"ream/node/1";
const CODE_PREFIX: &str = "ream-server-";
const PLACE_PREFIX: &str = "ream-place-";
/// Files of sealed projects are as large as those in sessions.
const MAX_WORDS: usize = crate::wire::MAX_MESSAGE;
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
    /// About a sealed project, which the server keeps but cannot read.
    Sealed {
        project: ProjectId,
        /// Comes from the key of the project. Those who have it may read and
        /// add.
        access: Secret,
        op: Sealed,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sealed {
    /// Only with the server's code. `owner` is for later decisions.
    Create {
        owner: Secret,
    },
    Changes,
    ReadChange(String),
    AddChange(String, Vec<u8>),
    ReadBlob(String),
    HasBlob(String),
    AddBlob(String, Vec<u8>),
    /// Lets in those with a new key, and no one else.
    Rotate {
        owner: Secret,
        access: Secret,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reply {
    Kept(Kept),
    Projects(Vec<Kept>),
    Forgotten,
    Names(Vec<String>),
    Bytes(Option<Vec<u8>>),
    Yes(bool),
    Done,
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
    /// The server's, for its owner.
    secret: Option<Secret>,
    request: Request,
}

/// Where a server is, without the right to use it.
pub fn place_of(code: &str) -> Result<String> {
    let code = Invite::parse(code, CODE_PREFIX)?;
    let place = Invite {
        host: code.host,
        secret: [0; 16],
    };
    place.to_text(PLACE_PREFIX)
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
        let connection = connection.context(tr!("The server cannot be reached"))?;
        let (mut send, mut recv) = connection.open_bi().await?;
        let asked = Asked {
            secret: Some(code.secret),
            request,
        };
        wire::write(&mut send, &asked).await?;
        send.finish()?;
        let reply = timeout(PATIENCE, wire::read(&mut recv, MAX_WORDS)).await?;
        match reply.context(tr!("The server gave no answer. Is its code still right?"))? {
            Reply::Failed(reason) => bail!(tr!("The server says: {reason}", reason = reason)),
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

    /// Tells those who are connected, so that they do not wait.
    pub async fn close(self) {
        self.endpoint.close().await;
    }

    fn address(&self) -> EndpointAddr {
        self.endpoint.addr()
    }

    /// Answers until the endpoint closes. `answer` may block, and learns
    /// whether the server's owner asks.
    pub async fn work(&self, answer: impl Fn(Request, bool) -> Reply + Send + Sync + 'static) {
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
    answer: Arc<impl Fn(Request, bool) -> Reply + Send + Sync + 'static>,
) -> Result<()> {
    let connection = timeout(Duration::from_secs(20), incoming).await??;
    // One question for each stream, as long as the other side wants.
    loop {
        let (mut send, mut recv) = connection.accept_bi().await?;
        let answer = answer.clone();
        tokio::spawn(async move {
            let asked = timeout(
                Duration::from_secs(600),
                wire::read::<Asked>(&mut recv, MAX_WORDS),
            );
            let Ok(Ok(asked)) = asked.await else { return };
            let is_owner = asked.secret.is_some_and(|it| is_same_secret(&secret, &it));
            let reply = if is_owner || matches!(asked.request, Request::Sealed { .. }) {
                let request = asked.request;
                let work = tokio::task::spawn_blocking(move || answer(request, is_owner));
                work.await
                    .unwrap_or_else(|_| Reply::Failed("the server failed".into()))
            } else {
                Reply::Failed("this code is not valid".into())
            };
            if wire::write(&mut send, &reply).await.is_ok() && send.finish().is_ok() {
                timeout(Duration::from_secs(5), send.stopped()).await.ok();
            }
        });
    }
}

/// A sealed project on a server, as a place to keep its changes. Keeps one
/// connection, on a thread of its own.
pub struct NodeStore {
    project: ProjectId,
    access: Secret,
    asking: tokio::sync::mpsc::UnboundedSender<(Asked, std::sync::mpsc::Sender<Result<Reply>>)>,
}

impl NodeStore {
    /// `place` is what [`place_of`] gave, `code` the server's code if we
    /// have it.
    pub fn new(place: &str, project: ProjectId, access: Secret, reach: Reach) -> Result<Self> {
        let place =
            Invite::parse(place, PLACE_PREFIX).or_else(|_| Invite::parse(place, CODE_PREFIX))?;
        let (asking, mut questions) = tokio::sync::mpsc::unbounded_channel::<(
            Asked,
            std::sync::mpsc::Sender<Result<Reply>>,
        )>();
        thread::spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            runtime.block_on(async move {
                let reach = reach_of(&place.host, reach);
                let mut endpoint = None;
                let mut connection: Option<iroh::endpoint::Connection> = None;
                while let Some((asked, reply)) = questions.recv().await {
                    let mut result = Err(anyhow::anyhow!("not asked"));
                    // A second time with a new connection: the server may have
                    // restarted.
                    for _ in 0..2 {
                        result = async {
                            if endpoint.is_none() {
                                let me = Identity::take(None).await?;
                                endpoint = Some(bind_for(ALPN, reach.clone(), &me, false).await?);
                            }
                            let endpoint = endpoint.as_ref().expect("bound");
                            if connection
                                .as_ref()
                                .is_none_or(|it| it.close_reason().is_some())
                            {
                                let connecting = endpoint.connect(place.host.clone(), ALPN);
                                let found = timeout(Duration::from_secs(40), connecting).await;
                                let found = found.ok().and_then(Result::ok);
                                connection =
                                    Some(found.context(tr!("The server cannot be reached"))?);
                            }
                            let connection = connection.as_ref().expect("connected");
                            let (mut send, mut recv) = connection.open_bi().await?;
                            wire::write(&mut send, &asked).await?;
                            send.finish()?;
                            let answer =
                                timeout(PATIENCE, wire::read(&mut recv, MAX_WORDS)).await?;
                            match answer.context(tr!("The server gave no answer"))? {
                                Reply::Failed(reason) => {
                                    bail!(tr!("The server says: {reason}", reason = reason))
                                }
                                reply => Ok(reply),
                            }
                        }
                        .await;
                        if result.is_ok() {
                            break;
                        }
                        connection = None;
                    }
                    reply.send(result).ok();
                }
                if let Some(endpoint) = endpoint {
                    endpoint.close().await;
                }
            });
        });
        Ok(Self {
            project,
            access,
            asking,
        })
    }

    fn ask(&self, op: Sealed, secret: Option<Secret>) -> Result<Reply> {
        let (reply, answer) = std::sync::mpsc::channel();
        let request = Request::Sealed {
            project: self.project,
            access: self.access,
            op,
        };
        let asked = Asked { secret, request };
        self.asking
            .send((asked, reply))
            .map_err(|_| anyhow::anyhow!("not connected"))?;
        answer.recv().context("not connected")?
    }

    /// Puts a new sealed project on the server, with its code.
    pub fn create(&self, code: &str, owner: Secret) -> Result<()> {
        let code = Invite::parse(code, CODE_PREFIX)?;
        self.ask(Sealed::Create { owner }, Some(code.secret))
            .map(drop)
    }

    /// From now on, only those with the new key get in.
    pub fn rotate(&self, owner: Secret, access: Secret) -> Result<()> {
        self.ask(Sealed::Rotate { owner, access }, None).map(drop)
    }
}

impl crate::vault::Store for NodeStore {
    fn changes(&self) -> Result<Vec<String>> {
        match self.ask(Sealed::Changes, None)? {
            Reply::Names(names) => Ok(names),
            _ => bail!("unexpected answer"),
        }
    }

    fn read_change(&self, name: &str) -> Result<Vec<u8>> {
        match self.ask(Sealed::ReadChange(name.into()), None)? {
            Reply::Bytes(Some(bytes)) => Ok(bytes),
            _ => bail!("no such change"),
        }
    }

    fn add_change(&self, name: &str, sealed: &[u8]) -> Result<()> {
        self.ask(Sealed::AddChange(name.into(), sealed.to_vec()), None)
            .map(drop)
    }

    fn read_blob(&self, name: &str) -> Result<Option<Vec<u8>>> {
        match self.ask(Sealed::ReadBlob(name.into()), None)? {
            Reply::Bytes(bytes) => Ok(bytes),
            _ => bail!("unexpected answer"),
        }
    }

    fn has_blob(&self, name: &str) -> Result<bool> {
        match self.ask(Sealed::HasBlob(name.into()), None)? {
            Reply::Yes(yes) => Ok(yes),
            _ => bail!("unexpected answer"),
        }
    }

    fn add_blob(&self, name: &str, sealed: &[u8]) -> Result<()> {
        self.ask(Sealed::AddBlob(name.into(), sealed.to_vec()), None)
            .map(drop)
    }
}
