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

> **Ream is a beta.** 0.8.0 is its first public version, and few people have used it yet. Keep backups of your work, for example with Git or a copy elsewhere. Working together live and sealed projects (through a shared folder or a server) are new; the protocol of sealed projects has not been reviewed by anyone independent. See [docs/security.md](docs/security.md).

**New to Ream?** Start with [your first document](docs/how-to/first-document.md), ten minutes from an empty page to a PDF. The [how-to guides](docs/how-to/README.md) then take you through a thesis, tables, diagrams, plots, figures and sources step by step, and the [user guide](docs/guide.md) describes every part.

[Features](#what-it-does) · [Make things without code](#make-it-without-writing-the-code) · [Install](#install) · [How Ream is made](#how-ream-is-made) · [Build it yourself](#build-it-yourself)

## What it does

| | |
|---|---|
| ✍️ **Write with the document beside you** | Typst follows your typing; LaTeX builds when you save. Ctrl+click (⌘+click on macOS) in the text to see that place in the preview, and double-click in the preview to go to the text. Errors are marked in the text. |
| 📦 **LaTeX without installing LaTeX** | Ream uses the TeX on your computer if there is one, or downloads Tectonic or TeX Live for you, with the packages and fonts a document needs. |
| 📝 **Lecture notes that keep up** | A notebook with a folder per course, a new note with two keys, short codes for formulas, and blocks for definitions, questions and to-dos. [Taking notes in a lecture](docs/how-to/taking-notes.md) shows how. |
| 🧭 **Help for long documents** | Completion, an outline, spelling and grammar in many languages, citations from your bibliography or Zotero, symbols, and templates for papers, theses, lecture notes, letters and slides. Vim keys for those who want them. |
| 🤝 **Work together, straight between computers** | Like a game with friends: send an invite, and others edit with you live, with their own carets and a chat. No account and no company server in between. A server of your own, even a Raspberry Pi, can keep a project available. |
| 💾 **Never lose work** | Unsaved text survives a crash, the history keeps named versions of the whole project, and Git is built in for those who use it. |
| 🤖 **AI agents, only if you want them** | Claude, Codex, Devin and others, through the [Agent Client Protocol](https://agentclientprotocol.com). They can read the finished PDF, and you see each change before it is made. Nothing about AI runs unless you install an agent. |
| 🌍 **In your language** | English and Dutch so far, and every text can be translated. |

## Make it without writing the code

Tables, diagrams, plots and figures have their own editors. Ream writes the LaTeX or Typst code for you, adds the packages it needs, and opens it again in the same editor when you want to change it.

- **Tables:** merge, colour and line up cells, or import a CSV file or a sheet of Excel or LibreOffice that stays linked.
- **Diagrams:** flowcharts, trees and mind maps on an endless canvas.
- **Plots:** from a formula or your data, with the marks and lines you choose.
- **Code and algorithms:** code with line numbers and marked lines, and algorithms in steps.
- **Slides:** a talk with points that come up one at a time, pictures and notes, without Beamer code, given full screen with your notes beside it.
- **Page design:** paper, margins, fonts, headers and footers, headings and a title page, without touching the preamble.
- **Equations, figures and sources:** build equations from buttons. Put pictures side by side, crop them, and draw arrows and text on them. Paste a DOI, ISBN or arXiv number to add a source to your bibliography and cite it.

## Install

| System | Get |
|---|---|
| **Fedora, RHEL 9 and up** | `dnf`, or the `.rpm` |
| **Ubuntu 22.04, Debian 12 and up** | `apt`, or the `.deb` |
| **Arch Linux** | `PKGBUILD` (not on the AUR yet) |
| **Other Linux** | AppImage or `.tar.gz` |
| **macOS** (Intel and Apple chips) | `brew install --cask t1sk3/tap/ream`, or the `.dmg` |
| **Windows** | installer `.exe` or `.zip` |

The [user guide](docs/guide.md#installing) has the lines for `apt` and `dnf`. All files are on the [latest release](https://github.com/t1sk3/ream/releases/latest), for x86-64 and, on Linux and Windows, for ARM too. The [user guide](docs/guide.md) shows how to install and use Ream, and the [how-to guides](docs/how-to/README.md) help step by step: a first document, a thesis, tables, diagrams, plots, figures, code and algorithms, slides, page design, sources, tables and graphs from Stata and Excel, LaTeX, moving from Overleaf, working together, your own server, AI agents and Git.

The programs are not signed with a paid certificate, so macOS and Windows warn before opening them the first time. The guide shows how to open them anyway.

## How Ream is made

Ream exists because its author wanted, and needed, an editor like this. Anyone is free to use it.

It is written with [Claude Code](https://claude.com/claude-code), Anthropic's AI for programming. The author decides what Ream should be and do, and tries it on their own computers. Every feature comes with tests, which run on Linux, macOS and Windows. Many features have also been tried by hand in real windows, but not all of them yet.

That still means: please report what does not work, under *Help → Report a Problem…* in Ream, or as an [issue](https://github.com/t1sk3/ream/issues).

## Build it yourself

[docs/building.md](docs/building.md) shows how to build and test Ream, how CI builds it, and where the code is.

## Translating

Ream speaks English and Dutch; choose with *Language of Ream* in the settings, or it follows your system. Every text of the interface can be translated, with Poedit or any other program for `.po` files. [docs/translating.md](docs/translating.md) explains how.

## Licence

Ream is free software under the [GNU General Public License](LICENSE), version 3 or any later version.
