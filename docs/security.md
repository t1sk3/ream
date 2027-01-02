# How Ream keeps shared projects safe

**Nobody independent has reviewed Ream's security**, including the protocol of sealed projects described below. This page explains the design so that it can be checked; it is not the result of such a check.

**Share a project only with people you trust.** Everyone you let in can read and change every file of the project, and Ream does not protect you from them. What it does protect against is everyone else: people without the invite, the relays and sync services in between, and a server that keeps a sealed project.

Some easy checks still apply to everything that others send, so that a mistake or a broken copy cannot reach the rest of your computer:

- File names stay inside the project: no `..`, no absolute paths, no hidden files or folders such as `.git`, and no names that Windows reserves.
- When someone renames a folder, files in it that are not shared, such as hidden ones, go along on each computer, as they would if its owner renamed it. The others only hear the two names of the folder and which shared files moved, never what else is in it. Ream moves such files only if shared files really moved that way, only between two folders of the project, never through a link, and never over a file that is there. The last 100 renames are remembered with the project for people who were away, so someone who joins later can learn earlier names of its folders.
- Nothing is written through a link, which could lead out of the project.
- Files have a size limit, and so does every message.
- Spreadsheets of Excel and LibreOffice are only read, never written, and only if they are at most 50 MB, and 400 MB once unpacked. Ream reads the values of their cells; it runs no macros and calculates no formulas.
- Builds of shared projects do not run what arrives and stay in the project: LaTeX builds without shell escape, the project's `latexmkrc` is only read for which engine to use and its `biber.conf` is ignored, with TeX Live, TeX writes only into the project and Ream's build folder (MiKTeX follows its own setting for this), and Typst cannot run programs.
- **A sandbox of the system** keeps LaTeX builds in as a second layer, under TeX's own rules: on Linux with Landlock (Linux 5.13 or newer, all of it from 6.7), on macOS with `sandbox-exec`. A build writes only into the project, Ream's build folder for it and TeX's own folders for caches and settings, whatever the document or TeX's configuration asks. In shared projects it also reads nothing of your home folder except the project, TeX, its packages and your fonts, cannot read Ream's temporary files of other projects, and, from Linux 6.7 and on macOS, cannot use the network, except Tectonic, which downloads its packages. In your own projects a build may read the rest of your home folder, such as a picture elsewhere, but still writes nowhere else. *Settings → Running programs* says whether builds run in a sandbox on your computer. There is none on Windows yet, and none for a build with shell escape or a `latexmkrc` allowed, as the programs they start may need more. Setting `REAM_NO_SANDBOX=1` before starting Ream turns it off, for a TeX that it stops; tell us if that is needed.
- **LuaLaTeX and Tectonic are the exception** where there is no such sandbox. The Lua of LuaLaTeX can read and write any file that you can, also without shell escape, and Tectonic writes the files that a document opens wherever their names point. Either way a document could change your files or, by changing a file that starts programs, run one. Without a sandbox, shared projects therefore do not build with LuaLaTeX or Tectonic: Ream says "LuaLaTeX is not allowed for this project" or "Tectonic is not allowed for this project" and starts nothing. An installed LaTeX, such as TeX Live, still builds them, unless the project asks for a version of Tectonic; removing that version under *Tools → Versions for This Project…* lets TeX Live build it. Allowing Tectonic for a shared project also allows LuaLaTeX there. Before 0.8.0, Ream did build them with both; do not use earlier versions. Where the sandbox keeps the files in (Linux 6.2 or newer, macOS), Tectonic builds shared projects without asking; where it also keeps out the network (Linux 6.7 or newer, macOS), so does LuaLaTeX, as the sandbox stops what they could do to your files.
- *Settings → Running programs* can allow shell escape, `latexmkrc` or LuaLaTeX and Tectonic for shared projects too. That lets everyone who can change the project run programs on your computer or read and write your files, so all three are off again when you open a shared project, when a new session starts, and when Ream by itself finds the host or server of a project again, unless you keep them for that project. That happens before anything of the others arrives, and a build that still runs with more than is allowed then is stopped first. Looking for a host who is not there changes nothing. A file inside a project cannot switch them on. An allowed `latexmkrc` is a program that can do anything, also start LuaLaTeX when LuaLaTeX itself is not allowed.
- A project counts as shared once it was in a live session (yours or one you joined), on a server or in a shared folder, also after that and without a connection, and so does everything in the folder where joined projects go. If Ream cannot tell where a project came from, it treats it as shared. A copy that you move or copy out of those places yourself counts as your own.
- **A project you downloaded or copied yourself counts as your own.** In your own projects LuaLaTeX and Tectonic are allowed, as they always were, so a downloaded document built with one of them can write your files. Open downloaded projects only from people you trust, or turn LuaLaTeX and Tectonic off for your own projects in *Settings → Running programs*.

The code is in `crates/collab` and `crates/node`. Report weaknesses as described in [SECURITY.md](../SECURITY.md).

Ream shares projects in three ways. They protect against different things.

## 1. Live sessions

People edit together while they are online. One of them, the host, has the project; the others join with an invite.

**Connections.** [iroh](https://iroh.computer) connects the computers directly, or through a relay when they cannot reach each other. Every connection is QUIC with TLS 1.3, between keys (Ed25519) that each computer makes for itself, so relays only pass on what they cannot read. The protocol is named `ream/session/6`. Every Ream since 0.8.1 also answers `ream/version/1`, which only exchanges the version numbers of the two programs, so that two versions that cannot share can say which one is needed. Anyone who knows the network address of a host, a server or a sealed project's open copy can therefore learn which version of Ream runs there, and nothing more. Of what the other side says, Ream shows only the three numbers of a version.

**Getting in.** An invite holds the host's address and a secret of 16 random bytes. Whoever shows a secret that the host knows, compared in constant time, may knock, and so may a friend: someone whose key the user added before. The host is asked about everyone who knocks, except those it let in before (below), the server it hands the project to, and those who follow a session to its new host. Waiting people, names and messages have limits (`MAX_WAITING`, `MAX_NAME`, `MAX_HELLO`, `MAX_MESSAGE` in `network.rs` and `wire.rs`), so that a stranger with the address cannot exhaust the host.

**Sharing again.** A project that was shared is shared again whenever the host opens it, until the host chooses *Stop sharing*. So it can be reached for as long as it is open, also when the host does not think of it; the status bar shows it all that time. *Stop sharing* is written down before the session ends. It can be turned off for one project in the session window and for all in *Settings → Working together*. Nothing starts by itself that was only shared before 0.11, that was copied or moved to another folder or computer, that is open in another copy of Ream, or that has another host: a server, a shared folder, or a person it was handed to or joined from.

**Coming back.** An invite does not end with the session. As long as the host shares the project, now or later, it works, until the host makes a new one or chooses otherwise under *Who can come back later*:

| Choice | The invite | Who comes in without a question |
| --- | --- | --- |
| *Everyone with the invite*, the usual one | stays valid | those whom the host let in before |
| *Only friends* | ends with the session | those whom the host let in before and who are friends |
| *Nobody* | ends with the session | nobody |

- "Let in before" goes by the key, which the connection proves, never by the name or by the invite alone. They get the role that they had last: if the host changed it, the changed one. Whoever has no lasting key, because another session on their computer has it, is always asked about.
- *Remove* also stops someone from coming back: Ream refuses their key without asking, until the host makes a new invite. After that the host is asked about them. This also works for people who are not there at the moment. A removed person can make a new key and knock with the old invite, but is a stranger then: the host is asked.
- *New invite* makes the old one useless for good. Those who came with it are still known, but need the new invite to knock, unless they are friends.
- **What a leaked invite allows:** to knock whenever the project is shared, to learn the network address of the host, and to see that the host is online. Whoever had the project before can also see whether it is this one or another that is shared now. It does not let anyone in without the host agreeing. *New invite* stops it.
- The secret, the choice, whether the project is to be shared again and through which relay, and the names, keys and roles of those who were let in are in a file for each project in Ream's data folder (`hosting` in `~/.local/share/ream`, `~/Library/Application Support/ream` or `%LOCALAPPDATA%\ream`), not in the project, so they do not travel with it. On Linux and macOS only the user can read it; on Windows it is as private as the user's profile. It is written before a decision is carried out. It belongs to one folder: a copy of the project, or another folder put in its place, starts with a new invite and knows nobody. On Windows, Ream can miss this if the other folder gets the name within moments after the first one lost it, as Windows then gives it the same date. The same goes if the file is damaged. If it cannot be written, Ream says so and deletes it, so that it does not allow more than what was decided.
- Handing the project over, to someone else or to a server, deletes it.

**Going on as a guest.** To find the host again, a guest's Ream keeps the invite, or the key of the friend whom they joined, in a file for each copy (`joined`, next to `hosting`, and as private). It belongs to one folder too, and holds no more than what the guest was sent. While the copy is open, Ream knocks at that host only, after pauses that grow to about five minutes and are partly random. So the host can see when the guest has the project open, and a relay sees that the two look for each other. The guest's Ream names the project it comes for, after the host's identity is proven, and takes no other in its place: it never makes a new folder or changes another one by itself. When the host refuses, removes the guest, stops sharing or has a new invite, the file is deleted and the knocking ends. *Leave* does the same from the guest's side, and *Go on with this project when I open it* turns it off. As with any session, whoever has the host's key can answer in their name.

**Roles.** The host decides who edits and who only views, and drops changes from viewers. Someone who was just made a viewer has a few seconds in which their last changes still count.

**What it does not protect against.** Everyone in a session sees the whole project. The host can see and change everything, and guests trust what the host sends: a dishonest host can change their text. Someone who had the invite and was removed keeps what they already received. Whoever has an invite can pass it on, until the host makes a new one; the host still has to let in whoever they give it to. Whoever can read the files of the host's or a guest's account can take their key and pass for them.

## 2. A server of one's own, readable

`ream-node` joins like a guest, keeps a copy of the project, and then hosts it, so that it stays available. Everything about live sessions applies; the server is the host.

**Server.** It has a code made of its address and a secret. Only that code can put projects on it or take them off. It never runs anything from a project.

**People.** Each project has three secrets: for the owner, for editors and for viewers. People are recognized by their key afterwards. Removing someone blocks their key and changes the secrets for editors and viewers, so that the invites they had stop working; the owner secret stays, because owners cannot lock each other out. The server keeps the project in plain text: whoever runs the server can read it.

## 3. Sealed projects: on a server or in a shared folder

The server, or a folder that a sync service such as Nextcloud, Syncthing or Dropbox keeps the same everywhere, only stores and passes on what it cannot read. There is no host: every copy merges the changes by itself.

**Keys.** A project has a key of 32 random bytes and an 8-byte id. From the key, HMAC-SHA256 derives a separate key for each purpose: encryption, names of contents, and access to a server. The key is only in the invite (`ream-sealed-…`) and on the computers of the people in the project. The invite must be passed on privately.

**Encryption.** Every change and every file content is sealed with ChaCha20-Poly1305 (from `ring`), with a random 96-bit nonce, and with the key's id as associated data. What is stored is the id, the nonce and the sealed bytes. Changes are mergeable documents (Loro); file names are kept in one of them as well, so the storage never sees a name. Behind each change, inside the seal, stands the version of Ream that wrote it, so that an older one can say which version it needs.

**Names in storage.** Changes are called `{writer}-{count}-{mark}`: a random number for each copy, a counter, and an HMAC of what is in the change, so that no two different changes get the same name. Before 0.11 there was no mark. File contents are named by an HMAC of their SHA-256, so that equal contents are stored once without revealing what they are.

**Server access.** The server learns a 16-byte value derived from the key, and lets in those who show it. It cannot derive the key from it. Only the server's code can put a sealed project on it; only the project's owner secret can change its access value. It refuses to overwrite a change that exists.

**A new key.** "Change the key…" makes a new key, seals everything again with it, and, on a server, replaces the access value. Whoever does not get the new invite can no longer read or write what comes after. They keep what they had.

**Connecting to those who have it open.** This is optional, per project and per person. A note in `here/` holds the writer number, network address and time, sealed with the project key; it is written again every minute and removed on closing. Those who read it connect over iroh (QUIC, TLS 1.3, protocol `ream/nearby/2`) and both first send a hello sealed with the key, with a label of its own so that a note copied from storage is no hello. Only then are changes passed on: the same sealed changes that go into storage, which merge the same way however often they arrive. Storage then also learns that someone has the project open, and when.

**What storage and others can still learn or do.** It sees how many copies write (the writer numbers), when, how much, how many files there are, and how large they are, roughly. It can delete or hold back changes and contents, which the others then do not get; it cannot change them unnoticed. Replaying old changes does nothing, because merging the same change again changes nothing. Everyone with the key can write and can pretend to be another writer: there is no signature per person. Old keys stay on the computers of those in the project, so that older changes can still be opened. A change under a key that a copy does not have is kept in mind, and read once the new invite is pasted.

## Updates

Ream updates itself only with files that are signed with its own key: a [minisign](https://jedisct1.github.io/minisign/) key of Ed25519, whose public half is part of Ream (`PUBLIC_KEY` in `crates/toolchain/src/self_update.rs`) and whose secret half is a secret of the repository, used only by the job that drafts a release. Each file of a release has a `.minisig` beside it, whose trusted comment names the file, version included, so that an older or another file cannot pass for the one asked for. Ream downloads only from the releases of `t1sk3/ream` on GitHub, checks the size and the signature before anything is written in place, and leaves everything as it was when either does not match. This takes the place of the paid certificates of macOS and Windows, which Ream does not have: those systems still warn about an unknown publisher the first time, and the signature only protects updates. Whoever gets the secret key, or the GitHub account that runs the releases, can sign a version that every Ream installs when asked; Ream never updates without being asked.

**Package managers.** What comes from `apt`, `dnf`, Homebrew or winget is made from the files of the same release. The [workflow](../.github/workflows/package-managers.yml) that publishes them checks the checksum and the minisign signature of each file before it uses it, and uses each key only in the step that needs it.

- `apt` and `dnf` check a GPG key of their own, since they cannot use minisign. Its secret half is a secret of the repository, `PACKAGES_GPG_KEY`, with a backup outside GitHub. For apt, it signs the list of packages, which holds the checksum of each; for dnf, each package, and the list too, which dnf checks if you add `repo_gpgcheck=1` to `/etc/yum.repos.d/ream.repo`. apt trusts the key only for Ream's repository. The `.deb` files are the same as those of the release; the `.rpm` files have the GPG signature added. The repository is on GitHub Pages, so whoever controls it without the key can hold new versions back, but not make your computer accept another program.
- The Homebrew tap is a repository of its own, `t1sk3/homebrew-tap`. The workflow writes to it with a key that opens nothing else, `HOMEBREW_TAP_KEY`. The cask holds the checksum of the disk image; who controls the tap can change both.
- For winget, the workflow opens a pull request at Microsoft, which checks the files again. Its token, `WINGET_TOKEN`, can write to every public repository of the account that it belongs to, so that should be an account without anything else.

Unlike Ream's own update, a package manager installs new versions together with those of other programs, without asking about Ream. Whoever gets the GPG key and can also publish on GitHub Pages can sign a version that these systems install.

## The login of an AI agent

An agent is a program that runs with your rights. Some let you log in with a command in a terminal, and the agent itself says which arguments and variables that command has. Ream does not trust these:

- You see the whole command first, with its variables. Nothing runs until you choose *Run in a terminal*. Only a search path (`PATH`) that Ream itself made longer, for its own Node, is shown short: the folder that Ream adds, and `$PATH` for the rest. One that the agent sends is shown whole.
- The program is always the one that Ream starts for this agent. The agent cannot name another.
- Each argument stays one argument, whatever is in it. Windows gets the command as a list. On Linux and macOS, the terminal runs a small script, in which each part is quoted; it is in a folder that only you can read, and removes itself before the program starts.
- The variables, which can hold a key from your own settings, are in that script and not in the arguments of the terminal, as everyone on the computer can see those. The arguments of the agent's program itself can be seen while it runs, as those of any program. What *Copy command* copies is quoted for the shell of your system, on Windows for PowerShell.
- Ream refuses a command with control characters or other characters that are not visible or turn text around, with an odd name of a variable, or with more than 4000 characters.
- It starts in your home folder, not in the project.

This does not protect you from the agent itself: what its program does with these arguments is up to its makers.

## What is in a report

*Help → Report a Problem…*, and the offer after a crash, show the details that help to solve a problem before your browser opens a new issue on GitHub, which everyone can read. `ream --report` prints them in a terminal. Ream sends them nowhere: you see the text and decide what to do with it. It is a list of what may go in, not of what is left out, so something new in Ream, such as a setting, is not in a report until someone adds it.

**In it:**

- the version of Ream and how it was installed; the system, its version, on Linux also the kernel and whether the desktop uses Wayland or X11; the kind of processor;
- the language of Ream;
- whether `latexmk`, `pdflatex`, `xelatex`, `lualatex`, `biber`, `git`, `tectonic`, `tinymist`, `texlab`, `node` and `uv` are found, their versions, and where;
- the folders of the `PATH`, on macOS with those that Ream adds, and which of them are missing;
- whether you filled in *Folder with the LaTeX programs*, and whether `latexmk` is in it, but not what you filled in;
- which of the AI agents that Ream knows are installed, with the version of those that Ream downloaded, and how many you added yourself;
- how far the sandbox keeps LaTeX builds in, what LaTeX may do in your own and in shared projects, and whether saving by itself, the keys of Vim, spelling, grammar, LanguageTool and looking for updates are on;
- of the last crash: the version of Ream, how long ago it was, the place in Ream's code and the list of functions that led there.

The window also has these, which `ream --report` leaves out:

- the theme, and the size and scale of the screen and the window;
- whether the project is LaTeX or Typst, how many files it has and of which types, and the kind of session, without who is in it;
- Ream's last messages, without what was filled in.

**Never in it:** text of documents; names of files, folders, projects and people; your user name and home folder; invites, keys, and addresses of relays and servers; remarks; commit messages; what LaTeX, agents and other programs print, except the numbers of their versions.

Folders, Linux distributions, themes and agents go in by name only if Ream has that name in a list of its own, such as `/usr/bin` or `~/.cargo/bin`. Of all others, a report says only that they are there: "2 more in the home folder". The message of a crash can quote a document, so the details leave it out. The window adds it only if you tick "Add the message of the last crash, which can quote your document", which is off at first; it then also names the issue of a crash. After a crash, where it happened goes along even if you leave out the details.

To ask programs for their versions, Ream starts them in an empty folder, where no project can take part.

## For anyone who wants to look closer

None of this has had an independent review yet, and the sealed-project protocol is the part that most needs one.

- Parsing of everything that comes from the network or from storage: `wire.rs`, `node.rs`, `vault/`. All of it is postcard or Loro data from people who may not be honest.
- Paths: files arrive with names from others. `is_safe_path` in `project.rs`, used for live sessions and sealed projects alike, checks that they stay inside the project and are not hidden or device names; whether that holds on Windows and macOS file systems that ignore case is one of the things to check.
- Merging: `random_changes_end_the_same` in `vault/tests.rs` and the tests in `project.rs` run random series of changes between several copies.
- The server, `crates/node`: which requests need which secret, and what an attacker with only the server's address can do.
- Updates: `self_update.rs` in `crates/toolchain`, how a file is checked and put in place; and `packaging/publish` with `package-managers.yml`, how a release reaches the package managers.
- Reports: `report.rs` and `report/` in `crates/app/src`, and whether something that is not in the list above can get in.
