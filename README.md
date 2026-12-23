# Ream

An editor for LaTeX and Typst documents that runs on your own computer: Linux, macOS and Windows. Free, open source, and without an account.

Ream is for students who write a paper or a thesis and cannot pay for services such as Overleaf, and for everyone who simply wants a LaTeX and Typst editor that works on their own machine, also without internet.

## What it does

- **Write with the document beside you.** Typst documents follow your typing; LaTeX is built when you save. Double-click in the preview to get to the text, and back. Errors are marked in the text.
- **LaTeX without installing LaTeX.** Ream uses the TeX on your computer if there is one, or downloads Tectonic or TeX Live for you, along with the packages and fonts a document needs.
- **The help a long document needs:** completion, an outline, spelling and grammar, citations from your bibliography or Zotero, tables, symbols, templates for papers, theses, letters and slides, and Vim keys for those who want them.
- **Work together, straight between computers,** like in a game with friends: send an invite, and others edit with you live, with their own carets and a chat. No account and no company server in between. A server of your own, even a Raspberry Pi, can keep a project available, encrypted if you like; so can a shared folder in Nextcloud, Syncthing or Dropbox.
- **Never lose work:** unsaved text survives a crash, the history keeps named versions of the whole project, and Git is built in for those who use it.
- **AI agents if you want them,** such as Claude, Codex or Devin, through the [Agent Client Protocol](https://agentclientprotocol.com). Their changes are shown to you before they are made, unless you let them go ahead. Nothing about AI runs unless you install an agent.

## Install

Ream has packages for Fedora and RHEL, Ubuntu and Debian, Arch Linux (AUR), an AppImage for other Linux systems, a disk image for macOS and an installer for Windows. The [user guide](docs/guide.md) explains how to install them and how to use Ream, and the [how-to guides](docs/how-to/README.md) help step by step with LaTeX, moving from Overleaf, working together, your own server, AI agents and Git.

The programs are not signed with a paid certificate, so macOS and Windows warn before opening them the first time; the guide shows how to open them anyway.

## How Ream is made

Ream exists because its author wanted, and needed, an editor like this. Anyone is free to use it.

It is written with [Claude Code](https://claude.com/claude-code), Anthropic's AI for programming. The author decides what Ream should be and do, and tries it on their own computers. Every feature comes with tests, nearly 300 of them, which run on Linux, macOS and Windows, and the larger features are also tried by hand in real windows.

That still means: please report what does not work, under *Help → Report a Problem…* in Ream, or as an issue here.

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
cargo run                                                       # the start page
cargo run -- crates/typeset/tests/fixtures/sample.typ           # opens a file
cargo run -- path/to/project                                    # opens a folder
cargo test --workspace
scripts/check-ignoring-case.sh                                  # sharing, on a disk like those of macOS and Windows
cargo test --workspace --test latex -- --ignored                 # needs latexmk
cargo test --workspace --test download -- --ignored              # downloads 120 MB
cargo test -p ream-collab --test session -- --ignored           # needs internet
cargo test -p ream downloaded_agents -- --ignored              # downloads real agents and says hello
```

The first build compiles several hundred crates and takes a while. In RustRover, open the folder and use the shared run configurations: Ream, Ream (Typst sample), Tests and Clippy.

Opening a `.tex` file builds it. Ream chooses between pdfLaTeX, XeLaTeX and LuaLaTeX by itself; `% !TEX program = lualatex` at the top of the main file decides it. It does not run `latexmkrc` files and turns shell escape off, because both can run programs; from a `latexmkrc` it only reads which of the three to use. If a document needs either, as minted needs shell escape, allow it in *Settings → Running programs*, apart for your own projects and for shared ones. The status bar then says so after each build.

## Builds

Every push to GitHub that changes more than documents runs the tests and builds Ream and `ream-node` for Linux (x86-64, from RHEL 9, Ubuntu 22.04 and Debian 12 on), macOS (Intel and Apple chips) and Windows (x86-64). The programs and the Linux packages are under "Artifacts" on the page of the run, for 14 days. The Linux packages are installed on clean Fedora, Rocky Linux 9, Ubuntu 22.04, Debian 12 and Arch Linux systems first, to see that they start. They are not signed, so macOS and Windows warn before opening them.

## Code layout

| Crate | Contents |
| --- | --- |
| `crates/app` | The window, editor and preview. The only crate that knows about the interface toolkit, GPUI. |
| `crates/project` | Files on disk and the `TextEdit` type that every change is expressed in. |
| `crates/typeset` | Typst compiler, LaTeX builds through latexmk or Tectonic, and PDF rendering. |
| `crates/language` | Language server client for completion and hover. |
| `crates/agents` | Client for AI agents that speak the Agent Client Protocol. |
| `crates/toolchain` | Finds, downloads and removes the programs Ream uses. |
| `crates/collab` | Mergeable documents (Loro) and peer-to-peer sync (iroh). |
| `crates/node` | `ream-node`, the server that keeps projects available. |
| `crates/creators` | Visual editors that write Typst or LaTeX, such as tables: their models, the code in both languages, and the packages they need, kept in one place. |
| `crates/i18n` | Translations of the interface: the `tr!` macros and the `.po` files. |

## Translating

Ream speaks English and Dutch; choose with *Language of Ream* in the settings, or it follows your system. Every text of the interface can be translated, with Poedit or any other program for `.po` files. [docs/translating.md](docs/translating.md) explains how.

## Licence

Ream is free software under the [GNU General Public License](LICENSE), version 3 or any later version.
