# Progress

Follows the milestones in [PLAN.md](PLAN.md). Last updated 2026-12-19.

## Now

Milestone 0 is done except for the items marked open. Milestone 1, the MVP, is in progress. Next: project folders with a file tree and tabs.

## Milestone 0: foundation and risk checks

- [x] Workspace, pinned toolchain, rustfmt, clippy, RustRover run configurations
- [x] README, progress log, first commits
- [ ] CI on Linux, macOS and Windows. The workflow is written but has never run, because there is no remote yet. **macOS and Windows are therefore untested.**
- [x] Spike 1, editor: remote edits, remote carets and undo work, including during input method composition
- [x] Spike 2, PDF: hayro is good enough
- [ ] Spike 3, network: sync works directly and through a public relay, but only between two endpoints on one computer. Two computers on different networks are still to be tried.
- [x] Decision: **stay with GPUI**, no need for the Tauri fallback

## Milestone 1: MVP

- [x] Live Typst preview; the last good page stays when there are errors
- [x] LaTeX build on open and save with an installed latexmk: bibliography, engine comment (`% !TEX program = xelatex`), cancelling. Intermediate files stay out of the project.
- [x] Highlighting for `.tex` and `.typ`
- [x] Save in one step, line endings preserved
- [ ] Error list: errors are parsed with file and line, but only the first shows, in the status bar. Inline marks and the raw log are missing.
- [ ] Project folder, file tree, tabs, autosave, crash recovery
- [ ] Ask before closing with unsaved changes
- [ ] Light and dark mode toggle that starts from the system setting and is remembered
- [ ] Choose the main file of a LaTeX project
- [ ] Find and replace: the editor component has it; not checked yet
- [ ] Highlighting for `.bib`
- [ ] Completion and hover through tinymist and texlab
- [ ] Jump between source and preview (LaTeX builds already write SyncTeX data)
- [ ] Download Tectonic, tinymist and texlab
- [ ] PDF export

## Findings

**Editor.** gpui-component reports every edit exactly and accepts edits from code. Remote carets are painted over it.

**PDF.** Compared with Poppler on 697 pages from five LaTeX manuals by a blurred pixel score. All pages scored close, and the worst one looks the same by eye. A 314-page manual renders in 1.1 s at 72 dpi. hayro does not draw link borders, which is fine for a preview. PDFium is not needed.

**Typst.** The first compile takes about 2.3 s in a debug build, mostly font scanning; repeating an unchanged one takes 3 ms.

**Network.** The relay test took 9 s in total, including connecting both endpoints to the public relays.

## Decisions

- Every document is a Loro document, also when working alone. That gives one undo implementation, and it never undoes a collaborator's typing.
- The interface thread owns the document; the network code only passes updates along. Merging elsewhere would let someone type between the merge and the editor showing it.
- Crates from the plan are added when they have content. `toolchain`, `agents` and `node` do not exist yet.

## What went wrong

- **Whole-document edits.** After composing a character such as é, the editor reports that the entire text was replaced. Passed on, that would have scrambled simultaneous edits by others. Edits are now trimmed to what changed.
- **Merging too early.** An update held back during composition was merged just before the composed character arrived, which put text in the wrong place. A test caught it; the merge now waits its turn.
- **Crash at startup.** An invalid key binding stopped the app from opening while all tests passed. Tests now run the same setup as the app.
- **Rust version.** GPUI 0.3 does not compile with Rust 1.95, so the project pins 1.100.1.
- **Broken toolchain install.** The first pinned toolchain installed without cargo, probably because RustRover and the terminal installed it at the same time. Reinstalling fixed it.
- **A hang that was none.** The LaTeX tests seemed to freeze. Testing one crate alone recompiled Typst with other features, and the time limit cut it off. Use `--workspace`.

## Known gaps

- Building on this computer needs `sudo dnf install libxkbcommon-x11-devel`. Until then linking fails with "unable to find -lxkbcommon-x11".
- A collaborator's edit above the visible part shifts the text on screen.
- Edits from others are not shown in a read-only editor, which the viewer role will need.
- Typst packages are refused until the download manager exists.
- Closing the window discards unsaved changes without asking.
- A LaTeX build that never ends keeps running if Rustex is closed meanwhile, and the temporary build folder may stay behind.
- LaTeX builds always treat the open file as the main file.
- LaTeX builds are tested on Linux only. The Windows code for stopping a build has never been compiled.

## Waiting for a decision

- Where the remote will live.
- Licence. All main dependencies so far are MIT or Apache-2.0, so both open and closed source remain possible.
- Is RHEL 9 the oldest supported version?
- Paid signing for macOS and Windows.
