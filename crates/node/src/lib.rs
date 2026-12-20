//! A server that keeps projects available when nobody is online. It takes part
//! in a project like the host of a session does.

mod keeper;
mod record;
mod sealed;

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use anyhow::{Context as _, Result};
use rustex_collab::{
    ProjectId, Reach, Secret, new_secret,
    node::{Desk, Kept, Reply, Request},
};

use crate::{keeper::Keeper, record::Place, sealed::Shelf};

pub struct Server {
    data: PathBuf,
    reach: Reach,
    projects: Mutex<BTreeMap<ProjectId, Keeper>>,
    shelf: Shelf,
    /// One project is added or removed at a time.
    changing: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where a running server writes its code.
pub fn code_file(data: &Path) -> PathBuf {
    data.join("code.txt")
}

impl Server {
    /// Runs until `stop` is done. `ready` gets the code.
    pub async fn run(
        data: &Path,
        reach: Reach,
        ready: impl FnOnce(&str),
        stop: impl Future<Output = ()>,
    ) -> Result<()> {
        let this = Arc::new(Self {
            data: data.to_path_buf(),
            reach: reach.clone(),
            projects: Mutex::default(),
            shelf: Shelf::new(data.join("sealed")),
            changing: Mutex::default(),
        });
        fs::create_dir_all(this.folder())
            .with_context(|| format!("cannot use {}", data.display()))?;
        let desk = Desk::open(reach, data.join("identity"), secret_in(data)?).await?;
        let code = desk.code()?;
        record::write_secret(&code_file(data), code.as_bytes())?;
        let starting = this.clone();
        tokio::task::spawn_blocking(move || starting.start_missing()).await??;
        ready(&code);
        let answering = this.clone();
        let work = desk.work(move |request, is_owner| answering.answer(request, is_owner));
        let looking_after = async {
            loop {
                tokio::time::sleep(Duration::from_secs(30)).await;
                let this = this.clone();
                let start = move || this.start_missing();
                if let Ok(Err(error)) = tokio::task::spawn_blocking(start).await {
                    eprintln!("{error:#}");
                }
            }
        };
        tokio::select! {
            () = work => {}
            () = looking_after => {}
            () = stop => {}
        }
        desk.close().await;
        // Writes everything.
        lock(&this.projects).clear();
        Ok(())
    }

    fn folder(&self) -> PathBuf {
        self.data.join("projects")
    }

    /// Hosts all projects that are not hosted, such as after an error.
    fn start_missing(&self) -> Result<()> {
        let _changing = lock(&self.changing);
        lock(&self.projects).retain(|_, it| !it.has_ended());
        for (id, place) in Place::all(&self.folder())? {
            if lock(&self.projects).contains_key(&id) {
                continue;
            }
            // Others may still work. This one is tried again later.
            match Keeper::start(place, self.reach.clone()) {
                Ok(keeper) => {
                    println!("{}: ready", keeper.name);
                    lock(&self.projects).insert(id, keeper);
                }
                Err(error) => eprintln!("A project did not start: {error:#}"),
            }
        }
        Ok(())
    }

    fn answer(&self, request: Request, is_owner: bool) -> Reply {
        let result = match request {
            Request::Sealed {
                project,
                access,
                op,
            } => self.shelf.answer(project, access, op, is_owner),
            _ if !is_owner => Ok(Reply::Failed("this code is not valid".into())),
            Request::Keep { invite } => self.keep(&invite).map(Reply::Kept),
            Request::List => Ok(Reply::Projects(
                lock(&self.projects)
                    .iter()
                    .map(|(id, it)| describe(*id, it))
                    .collect(),
            )),
            Request::Forget(id) => self.forget(id).map(|()| Reply::Forgotten),
        };
        result.unwrap_or_else(|error| Reply::Failed(format!("{error:#}")))
    }

    fn keep(&self, invite: &str) -> Result<Kept> {
        let _changing = lock(&self.changing);
        let (id, place) = keeper::copy(invite, &self.folder(), self.reach.clone())?;
        if let Some(keeper) = lock(&self.projects).get(&id) {
            return Ok(describe(id, keeper));
        }
        let keeper = Keeper::start(place, self.reach.clone())?;
        println!("{}: new here", keeper.name);
        let kept = describe(id, &keeper);
        lock(&self.projects).insert(id, keeper);
        Ok(kept)
    }

    fn forget(&self, id: ProjectId) -> Result<()> {
        let _changing = lock(&self.changing);
        if self.shelf.forget(id)? {
            return Ok(());
        }
        let keeper = lock(&self.projects).remove(&id);
        if let Some(keeper) = &keeper {
            println!("{}: removed", keeper.name);
        }
        drop(keeper);
        let place = Place::new(&self.folder(), id);
        if place.path().exists() {
            fs::remove_dir_all(place.path())?;
        }
        Ok(())
    }
}

fn describe(id: ProjectId, keeper: &Keeper) -> Kept {
    Kept {
        id,
        name: keeper.name.clone(),
        invite: keeper.invite.clone(),
    }
}

/// The same each time, so that the code stays valid.
fn secret_in(data: &Path) -> Result<Secret> {
    let path = data.join("secret");
    if let Ok(secret) = fs::read(&path).map(Secret::try_from)
        && let Ok(secret) = secret
    {
        return Ok(secret);
    }
    let secret = new_secret()?;
    record::write_secret(&path, &secret)?;
    Ok(secret)
}
