# Rustex

A desktop editor for LaTeX and Typst, written in Rust, for Linux, macOS and Windows.

**Early development.** Today you can open a project folder, edit `.typ` and `.tex` files in tabs with syntax highlighting beside a preview, and see errors marked in the text. Typst previews update while you type. LaTeX is built when you save, with your installed TeX distribution, or with TeX Live or Tectonic, which Rustex can download.

Planned, in this order:

- completion and hover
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
cargo run -- path/to/project                                    # opens a folder
cargo test --workspace
scripts/check-ignoring-case.sh                                  # sharing, on a disk like those of macOS and Windows
cargo test --workspace --test latex -- --ignored                 # needs latexmk
cargo test --workspace --test download -- --ignored              # downloads 120 MB
cargo test -p rustex-collab --test session -- --ignored           # needs internet
cargo test -p rustex downloaded_agents -- --ignored              # downloads real agents and says hello
```

The first build compiles several hundred crates and takes a while. In RustRover, open the folder and use the shared run configurations: Rustex, Rustex (Typst sample), Tests and Clippy.

Only Fedora has been tried so far.

Opening a `.tex` file builds it. Rustex chooses between pdfLaTeX, XeLaTeX and LuaLaTeX by itself; `% !TEX program = lualatex` at the top of the main file decides it. It never runs `latexmkrc` files and turns shell escape off, because both can run programs. From a `latexmkrc` it only reads which of the three to use.

## Using Rustex

The [user guide](docs/guide.md) explains how to install Rustex, write and build documents, work together, and what to do when something does not work.

## Builds

Every push to GitHub that changes more than documents runs the tests and builds Rustex and `rustex-node` for Linux (x86-64, from RHEL 9, Ubuntu 22.04 and Debian 12 on), macOS (Intel and Apple chips) and Windows (x86-64). The programs and the Linux packages are under "Artifacts" on the page of the run, for 14 days. The Linux packages are installed on clean Fedora, Rocky Linux 9, Ubuntu 22.04, Debian 12 and Arch Linux systems first, to see that they start. They are not signed, so macOS and Windows warn before opening them.

## Code layout

| Crate | Contents |
| --- | --- |
| `crates/app` | The window, editor and preview. The only crate that knows about the interface toolkit, GPUI. |
| `crates/project` | Files on disk and the `TextEdit` type that every change is expressed in. |
| `crates/typeset` | Typst compiler, LaTeX builds through latexmk or Tectonic, and PDF rendering. |
| `crates/language` | Language server client for completion and hover. |
| `crates/agents` | Client for AI agents that speak the Agent Client Protocol. |
| `crates/toolchain` | Finds, downloads and removes the programs Rustex uses. |
| `crates/collab` | Mergeable documents (Loro) and peer-to-peer sync (iroh). |
| `crates/node` | `rustex-node`, the server that keeps projects available. |

## Licence

Rustex is free software under the [GNU General Public License](LICENSE), version 3 or any later version.
