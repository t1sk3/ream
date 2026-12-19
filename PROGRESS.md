# Progress

<!-- progress -->
```text
Everything   ███████████░░░░░░░░░░░░░░░░░░░  36%  21 of 57 steps

0 ██████████████░░░░░░  5/7  foundation and risk checks
1 █████████████████░░░ 16/18 MVP
2 ░░░░░░░░░░░░░░░░░░░░  0/5  full download manager
3 ░░░░░░░░░░░░░░░░░░░░  0/6  AI chat over ACP
4 ░░░░░░░░░░░░░░░░░░░░  0/7  serverless collaboration
5 ░░░░░░░░░░░░░░░░░░░░  0/5  always available
6 ░░░░░░░░░░░░░░░░░░░░  0/5  complete writing environment
7 ░░░░░░░░░░░░░░░░░░░░  0/4  packaging and 1.0
```
<!-- /progress -->

Steps differ in size, so this is a count and not a forecast. `scripts/progress.sh` redraws the bars from the checklists below and from the plan.

Follows the milestones in [PLAN.md](PLAN.md). Last updated 2026-12-19.

## Now

Milestone 0 is done except for the items marked open. Milestone 1, the MVP, is in progress. Next: the downloader for Tectonic, tinymist and texlab, and trying completion with the real servers.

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
- [x] Error list under the editor, with a click to the line, and marks in the text
- [x] Raw LaTeX log, behind the Log button in the status bar
- [x] Project folder, file tree and tabs; creating, renaming and trashing files. Typst previews use unsaved text from every open tab.
- [x] Ask before closing with unsaved changes, and before overwriting a change made by another program
- [x] Light and dark mode toggle that starts from the system setting and is remembered, with optional dimmed pages
- [x] Choose the main file, in the file tree or with `% !TEX root`
- [x] Crash recovery: unsaved text is copied every second and comes back at the next start
- [x] Autosave, off by default. It never overwrites a change made by another program.
- [x] Find and replace, from the editor component. Replacing has not been tried.
- [x] Highlighting for `.bib`, with a small highlighter of our own because the only grammar on crates.io is abandoned
- [ ] Completion and hover. The client works against a stand-in server, in tests and in the app. **The real tinymist and texlab have not been tried.** They are used if they are installed on the system.
- [x] Jump between source and preview, with typst-ide for Typst and the `synctex` tool for LaTeX
- [ ] Download Tectonic, tinymist and texlab
- [x] PDF export

## Findings

**Editor.** gpui-component reports every edit exactly and accepts edits from code. Remote carets are painted over it.

**PDF.** Compared with Poppler on 697 pages from five LaTeX manuals by a blurred pixel score. All pages scored close, and the worst one looks the same by eye. A 314-page manual renders in 1.1 s at 72 dpi. hayro does not draw link borders, which is fine for a preview. PDFium is not needed.

**Typst.** The first compile takes about 2.3 s in a debug build, mostly font scanning; repeating an unchanged one takes 3 ms.

**Network.** The relay test took 9 s in total, including connecting both endpoints to the public relays.

## Decisions

- Every document is a Loro document, also when working alone. That gives one undo implementation, and it never undoes a collaborator's typing.
- The interface thread owns the document; the network code only passes updates along. Merging elsewhere would let someone type between the merge and the editor showing it.
- Crates from the plan are added when they have content. `toolchain`, `agents` and `node` do not exist yet. `language`, the language server client, was added to the list.

- Autosave is off by default, because each save starts a LaTeX build.
- Each running Rustex locks its own recovery folder. An unlocked one was left by a crash, so two windows never take each other's text.

- Language servers get the whole text after each change. That is simple and cannot drift; sending only the edits can come later if large files need it.
- Errors come from the compilers, so errors reported by language servers are ignored.

- Deleting moves to the system trash through the `trash` crate. It works on all three systems, but its author has stopped maintaining it, so it may need replacing.

## What went wrong

- **Whole-document edits.** After composing a character such as é, the editor reports that the entire text was replaced. Passed on, that would have scrambled simultaneous edits by others. Edits are now trimmed to what changed.
- **Merging too early.** An update held back during composition was merged just before the composed character arrived, which put text in the wrong place. A test caught it; the merge now waits its turn.
- **Crash at startup.** An invalid key binding stopped the app from opening while all tests passed. Tests now run the same setup as the app.
- **Rust version.** GPUI 0.3 does not compile with Rust 1.95, so the project pins 1.100.1.
- **Broken toolchain install.** The first pinned toolchain installed without cargo, probably because RustRover and the terminal installed it at the same time. Reinstalling fixed it.
- **A hang that was none.** The LaTeX tests seemed to freeze. Testing one crate alone recompiled Typst with other features, and the time limit cut it off. Use `--workspace`.

- **Blank buttons.** The toolkit ships only some of its icons and draws nothing for the rest. The missing ones are now embedded, and a test checks every icon in use.

## Known gaps

- LaTeX jumps need the `synctex` program that comes with TeX Live. Tectonic does not include it, so reading SyncTeX files ourselves will be needed then.
- A chosen completion inserts plain text; there are no placeholders to jump through, and extra edits such as added imports are dropped.
- In Typst, a double-click has to hit the text itself; LaTeX picks the nearest line.
- A collaborator's edit above the visible part shifts the text on screen.
- Edits from others are not shown in a read-only editor, which the viewer role will need.
- Typst packages are refused until the download manager exists.
- A crash loses at most the last second of typing. The copies are plain text in the user's data folder, readable only by that user on Linux and macOS.
- Files cannot be dragged to another folder in the tree. It refreshes when the window gets focus or a file is saved.
- LaTeX builds use the saved files, so other tabs with unsaved changes are not in the result. Nor does a change by another program start a build.
- File and folder dialogs have not been tried by hand, nor has the system theme changing while Rustex runs.
- A LaTeX build that never ends keeps running if Rustex is closed meanwhile, and the temporary build folder may stay behind.
- LaTeX builds are tested on Linux only. The Windows code for stopping a build has never been compiled.

## Waiting for a decision

- Where the remote will live.
- Licence. All main dependencies so far are MIT or Apache-2.0, so both open and closed source remain possible.
- Is RHEL 9 the oldest supported version?
- Paid signing for macOS and Windows.
