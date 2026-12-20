use std::{path::PathBuf, process::ExitCode};

use anyhow::{Context as _, Result, bail};
use rustex_collab::{Reach, relay_address};
use rustex_node::{Server, code_file};

const HELP: &str = "\
Keeps Rustex projects available when nobody is online.

rustex-node [--data FOLDER] [--relay ADDRESS]
    Runs the server. The first time, it prints a code to paste into Rustex.
rustex-node code [--data FOLDER]
    Prints that code again. Keep it to yourself: whoever has it can use the
    server and change all projects on it.

--data FOLDER      Where everything is kept. Usually rustex-node-data in this
                   folder, or what RUSTEX_NODE_DATA says.
--relay ADDRESS    Your own iroh relay, instead of the public ones. Also
                   RUSTEX_NODE_RELAY.
--local            Only for the same network, without any relay.
";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rustex-node: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let env = |name| std::env::var(name).ok().filter(|it| !it.is_empty());
    let mut data = PathBuf::from(env("RUSTEX_NODE_DATA").unwrap_or("rustex-node-data".into()));
    let mut relay = env("RUSTEX_NODE_RELAY");
    let (mut is_local, mut wants_code) = (false, false);
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let mut value = || {
            let value = arguments.next();
            value.with_context(|| format!("{argument} needs a value"))
        };
        match argument.as_str() {
            "--data" => data = value()?.into(),
            "--relay" => relay = Some(value()?),
            "--local" => is_local = true,
            "code" => wants_code = true,
            "-h" | "--help" | "help" => {
                print!("{HELP}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("rustex-node {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            _ => bail!("unknown option {argument}\n\n{HELP}"),
        }
    }
    if wants_code {
        let code = std::fs::read_to_string(code_file(&data));
        println!("{}", code.context("the server has not run here yet")?);
        return Ok(());
    }
    let reach = match relay {
        _ if is_local => Reach::LocalNetwork,
        Some(relay) => Reach::Relay(relay_address(&relay)?),
        None => Reach::Internet,
    };
    let is_first = !code_file(&data).exists();
    let ready = |code: &str| {
        println!("Rustex server, with its data in {}", data.display());
        if is_first {
            println!("Paste this code into Rustex, and keep it to yourself:\n\n{code}\n");
        } else {
            println!("\"rustex-node code\" prints the code for Rustex.");
        }
    };
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(Server::run(&data, reach, ready, stopped()))
}

/// Containers and systemd ask politely first.
async fn stopped() {
    let interrupt = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = interrupt => {}
                _ = terminate.recv() => {}
            }
            return;
        }
    }
    interrupt.await.ok();
}
