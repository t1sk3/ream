# Rustex: plan from empty crate to finished LaTeX and Typst IDE

I read "typist" as Typst. Each milestone ends in a usable app and a point where you can change direction. [PROGRESS.md](PROGRESS.md) tracks what is done; "(done)" below marks finished steps.

As you work you should make logical commits at logical snapshots of the project.

## Main choices
- **Interface: GPUI with gpui-component.** It is native Rust and includes a code editor with Tree-sitter and LSP support. Milestone 0 confirmed it, so the Tauri fallback is dropped. The risks left are a young API, pinned to an exact version, and the need for working GPU drivers.
- **Typst:** embed the compiler for instant preview. Projects pinned to another version use that version's downloaded binary.
- **LaTeX:** an installed TeX Live or MiKTeX is used through latexmk, which works today. Tectonic becomes the small default download for everyone else.
- **Language help:** run tinymist (Typst) and texlab (LaTeX) as managed background programs.
- **PDF view:** hayro (pure Rust). It matched Poppler closely on 697 pages, so PDFium is not needed.
- **Collaboration:** every document is a Loro document, also when working alone. Loro merges edits and owns undo; iroh makes encrypted peer-to-peer connections.
- **AI:** Rustex is an ACP client, so one integration covers every ACP agent.

## Code layout
- Cargo workspace, with each crate added once it has content: `app` (UI), `project` (files, buffers), `typeset` (compile, errors, sync), `toolchain` (downloads), `agents` (ACP), `collab`, `node` (headless peer).
- Only `app` depends on GPUI, so changing the interface leaves the rest intact.
- Every edit, whether typed, from an agent or from a peer, goes through one buffer transaction API. This avoids rewriting the editor for collaboration.

## Milestone 0: foundation and risk checks
- (done) Set up the workspace, shared RustRover run configurations, rustfmt, clippy, a pinned toolchain and a first commit.
- Run CI builds and tests on Linux, macOS and Windows. The workflow is written; it needs a remote to run.
- (done) Spike 1: the editor accepts remote edits and draws remote cursors without breaking undo or input methods.
- (done) Spike 2: hayro renders a set of real LaTeX and Typst PDFs correctly and quickly.
- Spike 3: two machines on different networks sync one Loro document over iroh. Works between two endpoints on one computer; two networks are still to be tried.
- (done) **Decided:** keep GPUI.

## Milestone 1: MVP
- (done) Open one file, edit and save it. Saving replaces the file in one step and keeps its line endings.
- (done) Open a folder; file tree and tabs.
- (done) Autosave, crash recovery, find and replace.
- (done) Ask before closing with unsaved changes.
- (done) Light and dark mode: a toggle in the window and a shortcut, following the system until the user picks one, and remembered after a restart. It covers the interface and syntax colours. Preview pages stay white, as they print, with an optional dimmed view.
- (done) Highlighting, completion and hover for `.tex`, `.typ` and `.bib`; inline errors for `.tex` and `.typ`.
- (done) Side-by-side preview: live for Typst, on save for LaTeX, keeping the last good page when a build fails.
- (done) Jump from source to preview and back (SyncTeX for LaTeX, compiler spans for Typst).
- (done) Readable error list, with the raw LaTeX log one click away.
- (done) Let the user choose the main file, so a chapter opened on its own builds the whole document.
- (done) Minimal downloader: Tectonic, tinymist and texlab, with progress and checksum checks.
- **Done when:** on a clean machine of each OS, you can install, open a sample of each format, edit it, see it and export a PDF.

## Milestone 2: full download manager
- Install, update, remove and pin versions of Typst, Tectonic and the language servers, per project.
- Install TeX Live into the user's folder without admin rights, with small, medium and full choices and disk sizes shown.
- Offer to install a missing LaTeX package straight from its error message (tlmgr).
- Browse and add Typst Universe packages; manage fonts; work offline from the cache.
- Handle biber explicitly: its version must match the biblatex in use, including with Tectonic.

## Milestone 3: AI chat over ACP
- Chat panel with streaming, plans, tool calls, cancel, history and several sessions.
- Install agents from the ACP registry; allow custom commands. Test Claude Agent and Devin (`devin acp`) first.
- (done) Many agents are npm packages, so the manager must find or download Node.
- (done) Agent edits appear as diffs to accept or reject; commands and outside-project access ask first.
- (done) Give agents compile errors and rendered pages, so they can check their own layout work.
- (done) Logins stay with each agent; Rustex stores no AI keys.
- (done) Give agents everything the compilers say: all errors and warnings with their file, line and hints, the full LaTeX log, the output of Biber/BibTeX and Tectonic, and Typst's complete diagnostics. Long logs can be read in parts or searched, so that they do not fill the agent's context. Works for every document in the project, not only the one in the active tab.

## Milestone 4: serverless collaboration
- Works like a game lobby: host a project, share an invite code, approve who joins, keep a friends list.
- Live text, cursors, names, follow mode, file tree changes, images, session chat and comments.
- Roles: owner, editor, viewer. Invites expire, and people can be removed.
- Everyone has a full copy, so work continues offline or after the host leaves and merges later.
- Same-network sessions need no internet. Otherwise iroh uses a relay to connect peers and as a fallback path.
- Public iroh relays are shared and rate-limited, so a custom relay address is a setting from the start.
- Treat shared projects as untrusted: shell-escape off, project `latexmkrc` ignored, paths confined to the project. Local LaTeX builds already do the first two.

## Milestone 5: always available
- **Recommended: `rustex-node`**, the same sync code as a headless peer for a Raspberry Pi, NAS or VPS, shipped as one binary and a container.
- **Blind mode:** the node stores only encrypted updates, so a friend or rented server can host without reading the work.
- **No-server alternative:** an encrypted mailbox in storage people already have (WebDAV, S3 or a synced folder). It is not live, but nobody needs to be online together.
- Removing a person rotates the project key; they keep whatever they already downloaded.
- History with named versions, compare and restore; backup export.

## Milestone 6: complete writing environment
- Outline, citation and label pickers, Zotero/BibTeX import, rename across files, formatting.
- Spelling and grammar in several languages, word count, symbol picker, table and equation helpers, image paste.
- (done) **Viewers for everything a document can use**, opened from the file list in a tab:
  images (PNG, JPEG, GIF, WebP, SVG) with zoom, size and resolution; PDF figures with their pages; EPS, which needs Ghostscript;
  data (CSV and TSV as a table; JSON, YAML, TOML, XML and plain text in the editor); bibliographies, styles and source code as text;
  fonts (OTF, TTF) with a sample; for anything else its kind and size, and a button to open it in the system's program.
- (done) **Video and audio:** first a still picture, length and size, with playing in the system's player. Playing inside Rustex is decided after a test, because the decoders are large and differ per system. Few PDF readers play embedded video, so inserting one offers a picture with a link.
- (done) **Insert from the viewer or by dragging a file in:** writes the right LaTeX or Typst code with a relative path, copies files from outside into the project, and offers to convert what the compiler cannot read, such as SVG or WebP for LaTeX.
- Templates for papers, theses, slides and letters; multi-file projects with a main-file setting.
- Git status, diff, commit and push; export to PDF and, for Typst, PNG and SVG.
- (done) **Code completion, part of 1.0:** without any download for common commands, environments, labels, sources and files; better with tinymist and texlab, which Rustex offers when they are missing. After a suggestion is taken, the caret goes to the first place to fill in and Tab to the next.
- **Shortcuts as in other editors, part of 1.0:** comments, moving, copying and deleting lines, several carets, bold, italic and formulas, tabs, lines and problems. They are in the menus, and work on keyboards where `/` needs Shift.
- (done) Download fonts that a document asks for from Google Fonts, into the project and without installing them, or a free one with the same widths.
- Settings, more colour themes beyond light and dark, rebindable keys, command palette, optional Vim mode, keyboard and screen-reader review.

## Milestone 7: packaging and 1.0
- Linux: `.rpm` (Fedora, RHEL), `.deb` (Ubuntu, Debian), AUR (Arch) and AppImage for the rest; x86-64 and ARM.
- Build against RHEL 9's older system libraries so one build also runs on newer distributions. Test Wayland, X11 and software rendering.
- macOS: signed and notarized `.dmg` for Apple silicon and Intel. Windows: signed installer and winget.
- Signed auto-updates where no package manager handles them; opt-in crash reports; user guide.
- Before going public, rewrite the README for visitors. It says openly that:
  - the project is made with Claude Code;
  - it was made because its author wants and needs it, and anyone is free to use it;
  - it is meant for students who write papers or a thesis and cannot pay for services such as Overleaf, and for everyone who just wants a LaTeX and Typst editor that works on their own computer.
- Take `PLAN.md` and `PROGRESS.md` out of the repository but keep them on the author's computer: `git rm --cached`, and list them in `.git/info/exclude`. Fix what refers to them, such as the README and `scripts/progress.sh`. Earlier commits still contain both files, so decide before going public whether the history may show them.
- **Done when:** all install paths pass on clean machines, a thesis-size project stays responsive, and an external security review of `collab` has no open serious findings.

## After 1.0: creators
Visual editors that write Typst or LaTeX code, for things that are tedious to type. They are not needed for 1.0 and are not counted in the progress.

**How they all work**
- Every creator writes its result to a file of its own, such as `figures/pipeline.tex` or `tables/results.typ`, and puts the line that includes it at the caret. The folder can be chosen per project.
- The code is clean and readable, so it also works without Rustex. A comment in the file keeps what the creator needs to open it again.
- If someone changed the code by hand, the creator says so and never overwrites it without asking.
- A simple version comes first in each: a few choices and a live preview. The advanced version is a switch in the same window, with every option and the code next to it.
- One model behind both languages, so that a table or diagram can be written as Typst or as LaTeX. What one of them cannot do is shown, not dropped silently.
- Imports are kept in one place, so that several created files never load the same package twice:
  - LaTeX: `\usepackage` and settings such as `\usetikzlibrary` go into the preamble of the main file, never into the created file. The creator first reads what the preamble and the files it loads already have, adds only what is missing, and merges options. It warns if a package is there with options that clash.
  - Typst: a file does not see the imports of the main file, so created files import one shared file, such as `figures/packages.typ`. Only that names each package and its version. If the project already imports a package, its version is used.
  - Each created file lists what it needs in its comment. When one is deleted, Rustex offers to remove imports that it had added and nothing else uses.
  - The change to the main file is shown before it is made, and can be undone. The packages themselves come through the download manager.
- They work in shared projects, and the AI agent can be asked to make a first version to edit on.

**In this order**
- Tables. Simple: a grid to type in, pasting from spreadsheets, CSV import, header row, alignment, caption and label. Advanced: merged cells, lines and colours per cell, number alignment, column widths, notes, tables over several pages, data that stays linked to a CSV file.
- Diagrams, as TikZ for LaTeX and CeTZ or Fletcher for Typst. Simple: boxes, circles, arrows and text on a grid that snap together, with ready-made flowcharts, trees, mind maps and state machines. Advanced: exact coordinates, anchors, curves, layers, styles, loops, formulas in labels, automatic layout.
- Plots, as pgfplots and a Typst plotting package. Simple: lines, points, bars and histograms from a CSV file or a formula. Advanced: several axes, error bars, logarithmic scales, fits, 3D.
- Equations: symbols and templates to click, matrices, aligned steps and cases, with a live preview. Later, recognising a drawn symbol.
- Figures: several images side by side with sub-captions, cropping, and arrows or text on top of an image.
- Bibliography entries: a form per kind of source, filled in from a DOI, ISBN or arXiv number, with a check for duplicates.
- Slides: layouts, columns and the order in which things appear, for Beamer and a Typst slide package.
- Page design: title page, margins, headers and footers, fonts and heading styles, with a preview.
- Algorithms and code listings: indentation, line numbers, highlighted lines, caption.
- For single fields, by demand: circuits, chemical structures and reactions, commutative diagrams, Feynman diagrams, timelines and Gantt charts, proof trees, linguistic trees, music.
- **Done when:** a creator's result compiles in both languages, opens again unchanged, and survives edits by hand; each is tried by someone who does not know the package behind it.

## Testing throughout
- Unit tests per crate, a fixed corpus of documents, and visual comparison of rendered pages.
- Randomized merge tests with dropped connections; a fake ACP agent for repeatable chat tests.

## Decided
- GPUI for the interface.
- AI comes before collaboration, as recommended, unless you say otherwise.
- The code lives on GitHub, private until 1.0.
- Open source under GPL 3 or later. All dependencies allow this.
- RHEL 9 is the oldest supported version.
- No paid signing for now, so macOS and Windows show a warning. Milestone 7 ships unsigned programs unless this changes.

## Sources
- [gpui-component](https://github.com/longbridge/gpui-component), [tinymist preview](https://myriad-dreamin.github.io/tinymist/feature/preview.html)
- [ACP registry](https://agentclientprotocol.com/get-started/registry), [Devin over ACP](https://zed.dev/acp/agent/devin)
- [iroh FAQ](https://docs.iroh.computer/about/faq), [iroh relays](https://docs.iroh.computer/concepts/relays)
