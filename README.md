# Rustex

A desktop editor for LaTeX and Typst, written in Rust, for Linux, macOS and Windows.

**Early development.** Today you can open one `.typ` file, edit it with a live preview, and save it. LaTeX files open and save, but are not compiled yet.

Planned, in this order:

- LaTeX compilation, project folders, completion and error lists
- a download manager for LaTeX and Typst tools
- AI chat with Claude Code, Devin and other agents over the [Agent Client Protocol](https://agentclientprotocol.com)
- serverless collaboration by invite, with an optional self-hosted node that keeps a project available

[PLAN.md](PLAN.md) has the full plan, and [PROGRESS.md](PROGRESS.md) shows what is done and what went wrong.

## Build and run

Install Rust with [rustup](https://rustup.rs). It fetches the version pinned in `rust-toolchain.toml` by itself. On Linux, also install these libraries:

```sh
# Fedora, RHEL
sudo dnf install gcc fontconfig-devel libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel wayland-devel
# Ubuntu, Debian
sudo apt install build-essential libfontconfig-dev libwayland-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev
# Arch
sudo pacman -S base-devel fontconfig libxcb libxkbcommon libxkbcommon-x11 wayland
```

Then:

```sh
cargo run                                                       # opens a sample text
cargo run -- crates/typeset/tests/fixtures/sample.typ           # opens a file
cargo test --workspace
```

The first build compiles several hundred crates and takes a while. In RustRover, open the folder and use the shared run configurations: Rustex, Rustex (Typst sample), Tests and Clippy.

Only Fedora has been tried so far.

## Code layout

| Crate | Contents |
| --- | --- |
| `crates/app` | The window, editor and preview. The only crate that knows about the interface toolkit, GPUI. |
| `crates/project` | Files on disk and the `TextEdit` type that every change is expressed in. |
| `crates/typeset` | Typst compiler and PDF rendering. |
| `crates/collab` | Mergeable documents (Loro) and peer-to-peer sync (iroh). |
