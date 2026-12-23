<p align="center">
  <img src="crates/app/icon/ream.svg" alt="Ream logo" width="96" height="96">
</p>

<h1 align="center">Ream</h1>

<p align="center"><strong>LaTeX and Typst, on your own computer.</strong><br>A free editor for papers, theses and slides. No account, no subscription, no internet needed.</p>

<p align="center">
  <a href="https://github.com/t1sk3/ream/releases/latest"><strong>Download</strong></a> ·
  <a href="docs/guide.md">User guide</a> ·
  <a href="docs/how-to/README.md">How-to guides</a> ·
  <a href="https://github.com/t1sk3/ream/issues">Report a problem</a>
</p>

<p align="center">
  <a href="https://github.com/t1sk3/ream/releases/latest"><img src="https://img.shields.io/github/v/release/t1sk3/ream?label=Release&color=6b5ca5" alt="Latest release"></a>
  <a href="https://github.com/t1sk3/ream/releases/latest"><img src="https://img.shields.io/badge/Linux_%C2%B7_macOS_%C2%B7_Windows-24292f" alt="Linux, macOS and Windows"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Built_with-Rust-b7410e" alt="Built with Rust"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0-6b5ca5" alt="GPL-3.0 or later"></a>
</p>

Ream is for students who write a paper or a thesis and cannot pay for services such as Overleaf, and for everyone who wants a LaTeX and Typst editor that works on their own machine, also offline. It is written in Rust, starts quickly, and has no browser inside.

<p align="center">
  <img src="docs/images/figure.png" alt="A figure made in Ream: a flowchart and a plot side by side, with a red note and a red arrow drawn on them, each with its own caption" width="760">
</p>
<p align="center"><sub>A figure made in Ream: a flowchart and a plot, both drawn in Ream, put side by side, cropped and marked by hand.</sub></p>

[Features](#what-it-does) · [Make things without code](#make-it-without-writing-the-code) · [Install](#install) · [How Ream is made](#how-ream-is-made) · [Build it yourself](#build-and-run)

## What it does

| | |
|---|---|
| ✍️ **Write with the document beside you** | Typst follows your typing; LaTeX builds when you save. Double-click in the preview to jump to the text, and back. Errors are marked in the text. |
| 📦 **LaTeX without installing LaTeX** | Ream uses the TeX on your computer if there is one, or downloads Tectonic or TeX Live for you, with the packages and fonts a document needs. |
| 🧭 **Help for long documents** | Completion, an outline, spelling and grammar in many languages, citations from your bibliography or Zotero, symbols, and templates for papers, theses, letters and slides. Vim keys for those who want them. |
| 🤝 **Work together, straight between computers** | Like a game with friends: send an invite, and others edit with you live, with their own carets and a chat. No account and no company server in between. A server of your own, even a Raspberry Pi, can keep a project available. |
| 💾 **Never lose work** | Unsaved text survives a crash, the history keeps named versions of the whole project, and Git is built in for those who use it. |
| 🤖 **AI agents, only if you want them** | Claude, Codex, Devin and others, through the [Agent Client Protocol](https://agentclientprotocol.com). They can read the finished PDF, and you see each change before it is made. Nothing about AI runs unless you install an agent. |
| 🌍 **In your language** | English and Dutch so far, and every text can be translated. |

## Make it without writing the code

Tables, diagrams, plots and figures have their own editors. Ream writes the LaTeX or Typst code for you, adds the packages it needs, and opens it again in the same editor when you want to change it.

<table>
  <tr>
    <td width="50%" align="center"><img src="docs/images/table.png" alt="A table with a caption, its numbers lined up on the right"><br><b>Tables</b><br><sub>Merge, colour and line up cells, or import a CSV file that stays linked.</sub></td>
    <td width="50%" align="center"><img src="docs/images/diagram.png" alt="A flowchart from Start to End with a question and a loop back" width="300"><br><b>Diagrams</b><br><sub>Flowcharts, trees and mind maps on an endless canvas.</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center"><img src="docs/images/plot.png" alt="A plot of a solid sine and a dashed half cosine, with a legend"><br><b>Plots</b><br><sub>From a formula or your data, with the marks and lines you choose.</sub></td>
    <td width="50%" align="center"><br><b>Equations, figures and sources</b><br><sub>Build equations from buttons. Put pictures side by side, crop them, and draw arrows and text on them. Paste a DOI, ISBN or arXiv number to add a source to your bibliography and cite it.</sub><br><br></td>
  </tr>
</table>

## Install

| System | Get |
|---|---|
| **Fedora, RHEL 9 and up** | `.rpm` |
| **Ubuntu 22.04, Debian 12 and up** | `.deb` |
| **Arch Linux** | AUR `PKGBUILD` |
| **Other Linux** | AppImage or `.tar.gz` |
| **macOS** (Intel and Apple chips) | `.dmg` |
| **Windows** | installer `.exe` or `.zip` |

Everything is on the [latest release](https://github.com/t1sk3/ream/releases/latest). The [user guide](docs/guide.md) shows how to install and use Ream, and the [how-to guides](docs/how-to/README.md) help step by step with LaTeX, moving from Overleaf, working together, your own server, AI agents and Git.

The programs are not signed with a paid certificate, so macOS and Windows warn before opening them the first time. The guide shows how to open them anyway.

## How Ream is made

Ream exists because its author wanted, and needed, an editor like this. Anyone is free to use it.

It is written with [Claude Code](https://claude.com/claude-code), Anthropic's AI for programming. The author decides what Ream should be and do, and tries it on their own computers. Every feature comes with tests, over 400 of them, which run on Linux, macOS and Windows, and the larger features are also tried by hand in real windows.

That still means: please report what does not work, under *Help → Report a Problem…* in Ream, or as an [issue](https://github.com/t1sk3/ream/issues).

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

Opening a `.tex` file builds it. Ream chooses between pdfLaTeX, XeLaTeX and LuaLaTeX by itself; `% !TEX program = lualatex` at the top of the main file decides it. It does not run `latexmkrc` files and turns shell escape off, because both can run programs; from a `latexmkrc` it only reads which of the three to use. If a document needs either, as minted needs shell escape, allow it in *Settings → Running programs*, apart for your own projects and for shared ones. The status bar then says so after each build. LuaLaTeX lets a document read and write any of your files, and Tectonic lets it write them, so shared projects do not build with either unless you allow that there too; your own projects do, and a project you downloaded counts as your own. [docs/security.md](docs/security.md) has the details.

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
