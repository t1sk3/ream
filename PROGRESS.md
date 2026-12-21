# Progress

<!-- progress -->
```text
Everything   ████████████████████████████░░  96%  86 of 89 steps

0 █████████████████░░░  6/7  foundation and risk checks
1 ████████████████████ 21/21 MVP
2 ████████████████████  5/5  full download manager
3 ████████████████████  7/7  AI chat over ACP
4 ████████████████████ 11/11 serverless collaboration
5 ████████████████████  5/5  always available
6 ████████████████████ 26/26 complete writing environment
7 ██████████████░░░░░░  5/7  packaging and 1.0
```
<!-- /progress -->

Steps differ in size, so this is a count and not a forecast. `scripts/progress.sh` redraws the bars from the checklists below and from the plan.

Follows the milestones in [PLAN.md](PLAN.md). Last updated 2026-12-20.

## Now

Milestone 0 is done except for the items marked open. All steps of milestone 1, the MVP, are done; the user has tried it on their own machines and reports that everything works. Milestone 4, working together, is done. Milestone 6, the writing environment, is done. Milestone 5, projects that stay available, is done. Milestone 7, packaging and 1.0, has begun: packages for Linux, macOS and Windows are made in CI. Milestone 2, the download manager, is done. Milestone 3, AI chat, is done, and will be looked at again before 1.0.

## Milestone 0: foundation and risk checks

- [x] Workspace, pinned toolchain, rustfmt, clippy, RustRover run configurations
- [x] README, progress log, first commits
- [ ] CI on Linux, macOS and Windows. Each push also builds programs for all three, to download from the run's page on GitHub. The Linux build passes in the same container here and fits RHEL 9. On GitHub, Linux and macOS are green. Windows failed on a missing import, which is fixed; its next run has to show that. `scripts/check-windows.sh` finds such errors on Linux.
- [x] Spike 1, editor: remote edits, remote carets and undo work, including during input method composition
- [x] Spike 2, PDF: hayro is good enough
- [x] Spike 3, network: sync works directly and through a public relay. The user has also tried it with the steps for two machines in the test guide and reports that it works.
- [x] Decision: **stay with GPUI**, no need for the Tauri fallback

## Milestone 1: MVP

- [x] Live Typst preview; the last good page stays when there are errors
- [x] A menu bar with all commands, including new files, saving under another name and building on request. Not yet seen on macOS, where the system draws it.
- [x] The preview fits its pane at any window size and can be zoomed. Only pages near the visible part are drawn and kept in memory.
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
- [x] Completion and hover with tinymist and texlab. Completion was tried with the real ones, hover only with a stand-in.
- [x] Jump between source and preview, with typst-ide for Typst and our own SyncTeX reader for LaTeX
- [x] Download Tectonic, tinymist and texlab, with progress, cancelling and checksums. Tried in the app with an empty `PATH`: download, LaTeX build, completion and jumping all work. LaTeX builds use an installed LaTeX if there is one, else Tectonic.
- [x] PDF export
- [x] Icon, drawn as a vector from one of the user's designs. Inside the window its leg shows the state: purple when calm, pulsing blue while something is being built or an agent works, red when the document has errors. The icon in the taskbar stays the same, as no toolkit function changes it. macOS shows none until there is an app bundle.

## Milestone 2: full download manager

- [x] Update Tectonic and the language servers, and bind a project to versions of them and of Typst, in `rustex.toml`. Another Typst than the built-in one builds on saving and has no jumps between text and page.
- [x] TeX Live in the user's folder, without administrator rights, in three sizes; it can be extended and removed. The installer's signature is checked with a key that is part of Rustex. The user tried it on their machines.
- [x] A missing LaTeX package can be installed from its error message, if Rustex installed the TeX Live
- [x] Search Typst Universe and import packages; a list of fonts, and a `fonts` folder that travels with the project. The saved list and used packages also work without a network, which was tried. XeLaTeX and LuaLaTeX use the folder too, tried on Linux; completion does not know it yet.
- [x] Biber that fits biblatex. TeX Live brings the right one. For Tectonic, Rustex offers Biber 2.17 in the Programs dialog and beside the error. Tried on Fedora with the real programs; on macOS and Windows only the downloads were checked. On Fedora it needs the package libxcrypt-compat, which Rustex says. The musl build was tried and does not start without musl.

## Milestone 3: AI chat over ACP

- [x] Chat panel: several conversations at once, each with an agent process of its own; streaming, the agent's plan, tool calls, questions, stopping, starting over, and continuing earlier conversations if the agent keeps them. Whole conversations have **been tested with a stand-in, and briefly by hand with a real agent**. Of the real agents, Devin opens a session in the app; Claude and Codex have only said hello in a test. None of them was logged in.
- [x] Install, update and remove agents from the ACP registry, in "AI Agents…" in the Tools menu or from the chat. Installing and removing were tried in the app, updating was not. Agents on the `PATH` are found too, and others can be added under `agents` in the settings file.
- [x] Find or download Node for agents that need it. Tried with Codex on a `PATH` without Node.
- [x] Changes appear as a diff to accept or reject, or are accepted without asking if the user wants that for a project; commands and files outside of the project ask first
- [x] Give agents compile errors and rendered pages, through two tools that Rustex offers them
- [x] Logins stay with the agent; Rustex stores no keys
- [x] Agents can read all compiler messages and the full logs of LaTeX, Biber and Typst, in parts or by searching, for every document of the project. Tested with latexmk and BibTeX; not with a real agent. Typst that is part of Rustex has no log, only messages.

## Milestone 4: serverless collaboration

- [x] Share the open folder by invite, decide who joins, remove people, stop. Tried in the app with two windows on one computer, connected over the network.
- [x] Live text with named carets and selections. Files that nobody has open are kept up to date on disk as well.
- [x] Guests get a copy of all files, which stays when the session ends. Paths from others cannot leave the project, and hidden files are never sent or accepted.
- [x] Shared file changes: everyone can add, rename and delete files and replace images. Deleted files go to each person's trash. When two people do this at once, the host's order counts and no work is lost. Checked with random histories, and tried in the app.
- [x] Continue a session later: joining again uses the copy from last time and merges what was changed apart. After a crash, files that differ are kept in both versions. Tried in the app.
- [x] People who only view: the host decides when letting them in and can change it later. The host's program ignores their changes, whatever theirs does. Tried in the app.
- [x] Follow someone through the files, until the user types, clicks or scrolls in the text. Tried in the app.
- [x] Session chat, with a mark for new messages. It is not saved. Tried in the app.
- [x] Friends list: people who added each other can ask to join without an invite, and the host sees that it is really them. Tried in the app. It does not show which friends are sharing right now, and only the host and a guest can add each other, not two guests.
- [x] Comments in the text, with answers, resolving and deleting. They are kept in `.rustex/comments.json` in the project, so they can be read without a session, and they follow their text. People who only view can comment too. Tried in the app.
- [x] A setting for an own relay, in the dialog for working together. Guests take it over from the invite, and no public service is asked. Tested with a real iroh relay on this computer, not with one on a server.

## Milestone 5: always available

- [x] `rustex-node`, a server for a Raspberry Pi, NAS or rented server, as one program, a container file and a systemd service. It takes part like the host of a session, with the same code. In Rustex, paste its code once, then "Keep on your server" copies the open project there. The owner gets invites to edit and to view, which work at any time; people with an invite come in without approval and are recognized next time. Opening the folder joins again, and a lost connection is tried again, at first after 5 seconds, then less often. The owner can let people only view, remove them, which makes the old invites useless, or take the project off the server. Viewers now go on with their old copy instead of getting a new one; files they changed meanwhile stay under another name. Tested end to end with two people and a restarted server, and tried in two windows over the internet. The container was built and run here too: 122 MB, it prints its code and stops cleanly.
- [x] Blind mode: "Keep it sealed" puts a project on the user's server, which keeps only encrypted changes (ChaCha20-Poly1305) and cannot read them. There is no host: file names are kept in a mergeable document too, so every copy works out the same names, whatever order changes arrive in; when two files want one name, the older keeps it. Members get in with a secret that comes from the key, which the server never learns. What is saved reaches the others within seconds; it is not live typing, and there are no carets or chat. Tested with three copies and 400 random series of changes, through the server and its restart, and tried in two windows over the internet. The container was also built and started here.
- [x] Sharing through a folder that a sync program keeps the same everywhere (Nextcloud, Syncthing, Dropbox), with the same sealed changes. WebDAV and S3 are not spoken directly; their sync programs do that. The system's folder dialog could not be shown here, so this was only tested without a window.
- [x] A new key shuts people out: "Change the key…" seals everything again, and on a server only the new key gets in. Those who stay need the new invite; pasting it adds the key to their copy. People are not listed in a sealed project, so there is nobody to pick: whoever does not get the new invite is out. They keep what they had.
- [x] History: versions of the whole project with a name, kept in `.rustex/history` with each content stored once. Compare with now, with the changes of a text file shown; bring back one file or the whole project, after keeping how it was. A version is kept by itself when a project that changed more than a day ago is opened; 30 automatic ones are kept. "Export Backup…" writes the project and its comments into a zip file. Tried in a window: keep, change, compare, show, restore.

## Milestone 6: complete writing environment

- [x] Viewers for images (PNG, JPEG, GIF, WebP, SVG, BMP, TIFF) and PDF figures, with zoom, size and reloading when the file changes. For other files their kind and size, and a button for the system's program. Tried in the app with SVG, PDF and a video file.
- [x] Insert a picture from its viewer into the document, with the right code and path for Typst or LaTeX. Tried in the app with Typst.
- [x] Shortcuts for comments (Ctrl+/), lines, several carets, bold, italic, underline, formulas, tabs, going to a line and to problems. Enter after `\begin{…}` adds the `\end{…}`. Ctrl+/ was also tried in the app with a Belgian keyboard, where `/` needs Shift; not on macOS and Windows.
- [x] Completion without a language server: commands, environments, packages, labels, sources and files of the project
- [x] Comments float beside their text when the mouse is on it, with buttons to answer and resolve, and are in the right-click menu. The panel stays. Tried in the app.
- [x] A start page with the logo, a button for a new document and the recent projects
- [x] Missing fonts: a button at the message downloads them from Google Fonts into the project's `fonts` folder, or a free one like it. Tried in the app with Typst and XeLaTeX on Linux; on macOS and Windows XeLaTeX does not find them by name, so a hint says what to do.
- [x] Completion that puts the caret where something has to be filled in, with Tab to the next place and Shift+Tab back; a button that offers the language server when it is missing. Suggestions were tried in the app with and without texlab and tinymist; the download button was seen but not clicked
- [x] Viewers for tables (CSV, TSV), fonts and EPS figures. Tables can be put into the document and edited as text. EPS needs Ghostscript on the computer; Rustex does not download it. Tried in the app on Linux, inserting a table with Typst only
- [x] Video and sound: the length, and a still picture of videos. The picture needs ffmpeg, except on macOS, where the system should make it; that was not tried. Playing happens in the system's program.
- [x] Insert files by dragging them in, copy those from outside, convert what the compiler cannot read (SVG and EPS to PDF, others to PNG, videos to a still picture with a link). Dragging from the file list was tried in the app on Linux; dragging from another program only in a test
- [x] Outline below the files, across all files of a document, and lists to insert citations and references or to go to a heading. LaTeX parts find the main file that includes them by themselves. Inserting a picture adds `graphicx` to a main file that lacks it.
- [x] Cite from a running Zotero, and import BibTeX files. Sources go into the project's bibliography, without duplicates; a document that has none gets one. Tried with a stand-in for Zotero that follows its documentation, not with Zotero itself.
- [x] Renaming labels and sources across all LaTeX, Typst and BibTeX files of a project (F2)
- [x] Formatting LaTeX, Typst and BibTeX with built-in formatters (tex-fmt and typstyle). Lines inside paragraphs stay as they are.
- [x] Spelling in 42 languages, with dictionaries that Rustex downloads. It follows the language that the document states, leaves out commands, formulas and code, and suggests words in the right-click menu. All 42 dictionaries were read once.
- [x] Word count of the whole document, the file and the selection
- [x] Grammar in English, checked on the computer itself with Harper, with corrections in the right-click menu and the reason beside the mouse. On 55,000 words of the LaTeX manuals it made about 20 remarks, most of them from a rule that is now off.
- [x] Symbols and parts of formulas from a list that can be searched, tables by size, and numbered equations, with places to fill in. LaTeX documents get the packages that these need. Typst and pdfLaTeX compiled every symbol.
- [x] Pasting pictures and files: a copy goes into the project, and the code into the text.
- [x] Templates for papers, theses, slides and letters, each in LaTeX and Typst, and all templates on Typst Universe. Ours compile with Typst, pdfLaTeX, XeLaTeX and LuaLaTeX; not tried with Tectonic. Choosing the place in the system's own dialog was not tried.
- [x] Git: a panel with the changed files and their differences, commit, push and pull, through the installed `git`. Conflicts are solved in the editor by hand. Tried in a window on Linux with a repository on the same computer, not with GitHub or a password
- [x] Export the pages as PNG and SVG, for both Typst and LaTeX. Choosing the place in the system's own dialog is untried
- [x] Settings window with nine more colour themes (two of them with high contrast), sizes and the font of the text, and own shortcuts. A list of all commands to search in, with Ctrl+Shift+P
- [x] Vim mode, as a setting: normal, insert and visual mode, counts, motions, text objects (also for formulas and environments), registers, repeating with `.`, searching, and commands such as `:w`, `:wq` and `:%s/a/b/g`
- [x] Accessibility: everything can be reached with the keyboard, F6 goes around the parts of the window, and everything has a name for screen readers, which also hear the status. A test looks for things without a name. Not tried with a real screen reader

## Milestone 7: packaging and 1.0

- [ ] Linux packages, made by the scripts in `packaging/linux` and `packaging/arch` from programs built on RHEL 9 (AlmaLinux 9). Tried here with x86-64: the `.rpm` installs and starts on Rocky Linux 9 and Fedora, the `.deb` on Debian 12 and Ubuntu 22.04, the AUR package builds and starts on Arch Linux, and the stripped program from the tarball opens its window and shows the preview. The packages are 45 to 80 MB; the program itself is 154 MB unpacked. The AppImage is made only in CI, because making it downloads appimagetool, which was not run here. ARM builds run only once the repository is public, because GitHub has ARM computers for public repositories only. CI has not been seen to pass yet.
- [x] Tried with the release program from the packages, in a GNOME session without a screen: on Wayland and on X11 (through Xwayland), with the graphics card (NVIDIA, Vulkan), with Mesa's software Vulkan (lavapipe), and with no Vulkan at all, where it draws with OpenGL through EGL. The packages of Rocky Linux 9 (Mesa 26.1) and Ubuntu 22.04 (Mesa 23.2) were installed in containers that drew into that session, without a graphics device; both open the project and show the preview. Not tried: other desktops than GNOME, and real older graphics cards.
- [x] macOS: `Rustex.app` in a `.dmg`, with its own icon, and `.tex`, `.typ` and folders open in it from the Finder. The user made it on their Mac with `packaging/macos/bundle.sh` and it works. Windows: an installer that needs no administrator rights, with a Start menu entry and "Open with" for `.tex` and `.typ`. The user tried the Windows installer too, and it works. Both unsigned. winget needs a public release first. CI makes both, but has no minutes left until the repository is public.
- [x] Updates, crash reports that are only sent when the user agrees, and a user guide.
  - Crash reports: a crash writes a report into Rustex's data folder, with the home folder replaced by `~`. The next start offers in the status bar to report it, which opens a new GitHub issue with the report for the user to read over and send; nothing is sent by Rustex. Tried with a real crash in a window.
  - Updates: Rustex asks GitHub at each start whether a newer release is out and shows it in the status bar, with its page; "×" skips that version. Installs from `/usr` are left to the package manager. A setting turns it off. Rustex does not download and install the update itself; for 1.0 the notice is enough, and installing by itself, with signed updates, comes after. Not tried against a real release, since the repository is private.
  - The guide is `docs/guide.md`: installing, first steps, all of using Rustex, and what to do when something does not work. *Help* opens it and the issues on GitHub.
- [x] Rewrite the README for visitors: what Rustex does, for whom, how to install it, and that it is made with Claude Code because its author wanted and needed it. Building it yourself and the code layout come after that. `SECURITY.md` says how to report a weakness privately, and `docs/security.md` explains for reviewers how shared projects are protected and what they are not protected against. While writing it, sealed projects got a key of their own for each use, derived from the project key, instead of the project key itself for encrypting; sealed projects from before cannot be opened anymore, which matters nobody yet. Writing it also showed that an invite could not be taken back during a session: "New invite" in the sharing panel now replaces it, and the old one is refused (`a_new_invite_retires_the_old_one`). Tried in a window: the panel then says that the invite is new. Comments now also travel through shared folders and sealed servers, inside the sealed changes (`comments_travel_too`); the vault hands them to the editor, which alone writes `comments.json`. `docs/how-to/` has step-by-step guides for getting LaTeX to build, moving from Overleaf, live sessions, synced folders, your own server, AI agents, and Git with GitHub; the names of menus and buttons in them were checked against the code. Projects shared through a folder can also connect straight to the others who have them open, if each person turns it on for their copy: a sealed note in the folder says how to reach them, and saved changes then go to them directly within seconds (`those_who_have_it_open_pass_changes_straight_on`, `changes_go_straight_to_those_who_have_it_open`). They are the same sealed changes as in the folder, so nothing is merged twice. Carets and chat are not part of it yet, and it has not been tried in a window or with a real sync program.
- [x] Printing, with *File → Print…* or Ctrl+P: printer, copies, pages and both sides. Linux and macOS print through CUPS (`lp`), Windows hands the PDF to the program that prints PDFs, or opens it in the PDF reader. Tried in a window up to the dialog, with a wrong page range refused before anything reaches a printer; the commands are tested with stand-ins, so no test prints. Not yet printed on paper, and not tried on macOS or Windows.
- [x] Security, as the user decided: no external review. People share only with those they trust, and Rustex says so where invites are made and in `docs/security.md`. Easy checks guard the rest of the computer against mistakes and broken copies: names stay in the project, nothing is written through links (now also in sealed projects, `links_lead_nowhere`), sizes are limited, and nothing that arrives is run. `SECURITY.md` makes no promise about answers.
- [ ] Take `PLAN.md` and `PROGRESS.md` out of the repository, but keep them here.
- [x] A thesis-size project stays responsive. `scripts/big-thesis.py` writes a made-up thesis in Typst and in LaTeX: 12 chapters, 70,000 words, 36 figures, 200 sources, 135 pages. Measured with release builds:
  - Typst, as chapters: the first build takes 1 s; each key then rebuilds in about 250 ms (layout 165 ms, PDF 85 ms) in the background, and a page draws in 7 to 12 ms. `crates/typeset/tests/big.rs`.
  - One 420 KB file: a key with its frame takes 7 ms in Typst and 8 ms in LaTeX. Spelling, grammar and the outline wait for a pause and run in the background. `typing_in_a_thesis` in the app's tests.
  - LaTeX first took 42 ms a key, because the list of problems below the editor made a row for each of the hundreds of warnings at every frame. It now only makes the rows in sight.
  - Chapters of a Typst thesis showed errors for every citation, because they were built on their own. Rustex now finds the Typst main file that includes them, as it did for LaTeX.

## Findings

**Editor.** gpui-component reports every edit exactly and accepts edits from code. Remote carets are painted over it.

**PDF.** Compared with Poppler on 697 pages from five LaTeX manuals by a blurred pixel score. All pages scored close, and the worst one looks the same by eye. A 314-page manual renders in 1.1 s at 72 dpi. hayro does not draw link borders, which is fine for a preview. PDFium is not needed.

**Typst.** The first compile takes about 2.3 s in a debug build, mostly font scanning; repeating an unchanged one takes 3 ms.

**Network.** The relay test took 9 s in total, including connecting both endpoints to the public relays.

**SyncTeX.** Compared with the `synctex` program on 31 pages built by pdfTeX and by Tectonic, our reader finds the same line for 78% of points and one within three lines for 95%.

**Tectonic.** The first build of a small article took 100 s, nearly all of it downloading. Later ones take well under a second. It stops at the first error.

## Decisions

- Every document is a Loro document, also when working alone. That gives one undo implementation, and it never undoes a collaborator's typing.
- The interface thread owns the document; the network code only passes updates along. Merging elsewhere would let someone type between the merge and the editor showing it.
- Crates from the plan are added when they have content. `node` does not exist yet. `language`, the language server client, was added to the list.

- Autosave is off by default, because each save starts a LaTeX build.
- Each running Rustex locks its own recovery folder. An unlocked one was left by a crash, so two windows never take each other's text.

- Language servers get the whole text after each change. That is simple and cannot drift; sending only the edits can come later if large files need it.
- Errors come from the compilers, so errors reported by language servers are ignored.

- Deleting moves to the system trash through the `trash` crate. It works on all three systems, but its author has stopped maintaining it, so it may need replacing.

- An approved change is refused if the file has changed since the question was asked, so it never replaces text the user has not seen compared.
- The chat loads no images from an agent's answer and opens only web links. Text in a project could otherwise trick an agent into sending data out through an image address.

- The checksums of the recommended versions are part of Rustex. For other versions Rustex uses the checksums that GitHub publishes, which show damage but not a break-in at the project itself. Versions from before mid-2025 have none and are marked.
- "Accept edits" does not cover hidden files. A file in `.git/hooks`, for example, is a program that runs by itself.
- TeX Live checks signatures of its packages only if `gpg` is on the system, which Windows and macOS usually lack. Without it, packages are protected by the encrypted connection to the mirror and checksums from that same mirror.

## What went wrong

- **Documents with fontspec failed.** Rustex used pdfLaTeX unless a comment named another program, so an existing project of the user did not build. Rustex now follows the project's latexmk settings, without running them, and changes to XeLaTeX or LuaLaTeX when an error asks for it.
- **Versions changed in another tab.** Only the visible document was built again after a change to `rustex.toml`. A test caught it.
- **A broken mirror.** TeX Live comes from a random mirror each time. One of them failed at the last step, and Rustex threw away the finished installation. It now tries others and keeps what is there.
- **The error that stayed.** After the missing package was installed, latexmk repeated the old error because the document had not changed. Rustex now forces a fresh build after a failure. Both were only found by clicking through the real thing.
- **A test build used up the memory.** The release build ran 20 compilers at once, beside other builds and with its files in `/tmp`, which is memory here. Such builds now use 4 at a time and the disk.
- **Whole-document edits.** After composing a character such as é, the editor reports that the entire text was replaced. Passed on, that would have scrambled simultaneous edits by others. Edits are now trimmed to what changed.
- **Merging too early.** An update held back during composition was merged just before the composed character arrived, which put text in the wrong place. A test caught it; the merge now waits its turn.
- **Crash at startup.** An invalid key binding stopped the app from opening while all tests passed. Tests now run the same setup as the app.
- **Rust version.** GPUI 0.3 does not compile with Rust 1.95, so the project pins 1.100.1.
- **Broken toolchain install.** The first pinned toolchain installed without cargo, probably because RustRover and the terminal installed it at the same time. Reinstalling fixed it.
- **A hang that was none.** The LaTeX tests seemed to freeze. Testing one crate alone recompiled Typst with other features, and the time limit cut it off. Use `--workspace`.

- **Blank buttons.** The toolkit ships only some of its icons and draws nothing for the rest. The missing ones are now embedded, and a test checks every icon in use.

- **An approved change was not saved.** The editor passes new text on a moment later, so saving right after changing it wrote the old text. A test caught it; the file is now written first.

- **The random sharing test failed on GitHub** where `a.tex` and `A.tex` are the same file. The test renamed `a.tex` by calling it `A.tex`, so Rustex did not know which file was meant. The app takes names from the folder itself and was not affected. The test now does the same, and `scripts/check-ignoring-case.sh` runs these tests on such a disk on Linux. That showed that Linux ignores renames that only change case there; Rustex now goes through another name.
- **No close button on GNOME.** GNOME leaves the title bar to each application, and the window was only ever tried under X11, where the desktop draws one. Rustex now draws its own where needed. Windows are also tried in a headless GNOME session from now on.
- **Rustex crashed on systems without fonts.** The theme of the interface looks for a font among a list of common ones and stops without any. Found with Ubuntu 22.04 in a container; a desktop always has some, but an Arch Linux with only a window manager might not. The packages now require the DejaVu fonts. Adding Typst's own font to the program did not help, because the interface also needs one from that list, and calling Typst's list of fonts a second time had put all of its fonts into the program twice, 10 MB more.
- **Two versions in one millisecond had the same name**, so the second replaced the first. It only showed when the test of the history ran together with all others. Names now count up when one is taken.
- **The history window read the workspace while the workspace was opening it**, which ends the program. A test caught it before it was tried by hand.
- **Shortcuts died.** With no document open, or with the chat open before an agent ran, nothing had the focus and no shortcut worked, not even saving. Now the window itself takes the focus when nothing else has it.

## Known gaps

- Grammar is only checked in English. LanguageTool knows more languages, but needs Java or sends the text to a server.
- A document is checked in one language. Parts in another, such as `\foreignlanguage`, are skipped in LaTeX and marked as mistakes in Typst.
- Citing from Zotero has not been tried with a real Zotero.
- The outline, the lists and renaming do not know commands that a document defines itself, such as an own command for references.
- Agents that need uv (two in the registry) are not offered. Seven agents, Devin and Cursor among them, publish no checksum; the list says so.
- Rustex's own Node has a fixed version, which has to be raised by hand for security updates. An installed Node 22 or newer with npm is used if there is one.
- The document tools for agents were tried with a stand-in agent only.
- The questions cover what an agent does through Rustex. An agent is a program with the user's rights, and one that uses its own tools decides itself when to ask. It may also read files directly and then misses unsaved text.
- An agent may only offer a login that needs a terminal. Rustex cannot show that and says so.

- Tectonic cannot run LuaLaTeX; Rustex warns and it uses XeLaTeX. Its biblatex 3.17 refuses the Biber of current systems (tried with 2.22). There is no Biber 2.17 for Linux and Windows on ARM. Tectonic cannot use Biber if the name of the main file has spaces, which Rustex says.
- Tectonic's own package downloads show no progress, only a note that the first build takes long.
- A shortcut is one key with Ctrl, Alt and the like, or a function key; not several after each other. Themes of the user's own cannot be loaded.
- Vim mode has no macros, marks, block selection or replace mode, and reads no vimrc. A search is for plain text, not a pattern.
- Screen readers get the source text and everything around it. The preview is a picture to them; its pages are only counted. No real screen reader has been tried, on any system.
- Git has no history view, branches or undo in Rustex. Documents have to be saved before their changes show in the panel.
- An edit that was accepted without asking can be undone only in an open document.
- Extra edits of a chosen completion, such as added imports, are dropped.
- In Typst, a double-click has to hit the text itself; LaTeX picks the nearest line.
- The host cannot hand a session over. It ends when the host leaves.
- Files renamed or deleted by other programs during a session stay under their old name for the others. Rename and delete in Rustex instead.
- Empty folders are not shared.
- Opening a file that another program changed at that moment, or editing a shared file outside of Rustex, is noticed only when the window gets the focus.
- A collaborator's edit above the visible part shifts the text on screen.
- Edits from others are not shown in a read-only editor, which the viewer role will need.
- Typst packages are downloaded when a document imports them, but cannot be removed in Rustex.
- An error that a Typst package only finds during layout has no line in the project; Rustex names the package instead.
- A crash loses at most the last second of typing. The copies are plain text in the user's data folder, readable only by that user on Linux and macOS.
- Files cannot be dragged to another folder in the tree. It refreshes when the window gets focus or a file is saved.
- LaTeX builds use the saved files, so other tabs with unsaved changes are not in the result. Nor does a change by another program start a build.
- File and folder dialogs have not been tried by hand, nor has the system theme changing while Rustex runs.
- A LaTeX build that never ends keeps running if Rustex is closed meanwhile, and the temporary build folder may stay behind.
- LaTeX builds are tested on Linux only. The Windows code for stopping a build compiles, but has never run in a test.

## Decisions

- The licence is GPL-3.0-or-later.
- No paid signing for macOS and Windows for now. These systems warn when Rustex is opened for the first time.
