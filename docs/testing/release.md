# Release check

For each release, on each system, with the files that people download.

## Install and start

- [ ] **REL-01 · Install it**
  1. Use a computer or virtual machine without Ream, if you can. For Windows, one without Microsoft's Visual C++ runtime.
  2. Install the file for your system as [the guide](https://github.com/t1sk3/ream/blob/master/docs/guide.md#installing) says, and start Ream.

  **Good when** the warnings of the system are the ones in the guide, and Ream opens with its start page.
  **Settles:** the runtime that [#167](https://github.com/t1sk3/ream/issues/167) built in, on a Windows without it.
- [ ] **REL-02 · The right version**
  1. Open *About Ream*: in the menu *Help*, or *Ream* on macOS.

  **Good when** it shows the version that you test.

## Write and build

- [ ] **REL-03 · A first document in Typst**
  1. Follow [your first document](https://github.com/t1sk3/ream/blob/master/docs/how-to/first-document.md#in-typst), from an empty page to *File → Export PDF…*.
  2. Open the PDF in another program.

  **Good when** every step is as the guide says, the preview follows your typing, and the PDF looks like the preview.
- [ ] **REL-04 · A first document in LaTeX**
  1. Follow [the same guide for LaTeX](https://github.com/t1sk3/ream/blob/master/docs/how-to/first-document.md#in-latex), with the LaTeX on the computer. Without one, use *Get LaTeX…* in the status bar.
  2. Save a change while you watch the status bar.

  **Good when** the status bar says "Building…" until the preview shows the change.
  **Settles:** a part of [#133](https://github.com/t1sk3/ream/issues/133), which asks for daily writing with an installed LaTeX and with Tectonic.
- [ ] **REL-05 · No console windows** *(only Windows)*
  1. Build a LaTeX document five times, one of them with a bibliography.

  **Good when** no console window appears, not even for a moment. If one does, note the program in its title.
  **Settles:** [#84](https://github.com/t1sk3/ream/issues/84)
- [ ] **REL-06 · Problems lead to their line**
  1. In a Typst and in a LaTeX document, misspell a command, such as `#hedaing` or `\sectoin{Test}`. Save the LaTeX one.
  2. Click the problem below the text. Then correct it.

  **Good when** the click goes to the right line, the last good page stays until then, and the problem goes away.
- [ ] **REL-07 · Between text and preview**
  1. In a document of several pages, Ctrl+click (⌘+click on macOS) a word in the text.
  2. Double-click a paragraph in the preview.
  3. Do both in LaTeX too, in a long paragraph on one line of the source: a word that occurs several times, one with an accent, and one that is broken at the end of a row. Change the text without saving, and double-click a word again.
  4. Try the other two choices of *Settings → Writing → Jump between text and preview*.

  **Good when** each goes to that very word. For a formula in LaTeX, the line or a word beside it is enough. Only the click that you chose jumps from the text, and a double-click there still selects the word.
  **Settles:** [#168](https://github.com/t1sk3/ream/issues/168) and [#169](https://github.com/t1sk3/ream/issues/169)
- [ ] **REL-08 · A larger project**
  1. *File → New from Template…*, and choose a thesis.
  2. Change a chapter and save. Click a heading in the outline. Insert a reference with *Insert → Reference…*.

  **Good when** the preview shows the whole thesis from any chapter, and the reference has the right number.

## Keep work safe

Use copies of files here, never your only one.

- [ ] **REL-09 · Quit with changes**
  1. Turn off *File → Save Automatically*. Change a saved file, and quit Ream.
  2. Choose *Cancel*. Quit again and choose *Save*. Open the file again.

  **Good when** Ream asks "Save your changes?", *Cancel* keeps it open, and the change is in the file.
- [ ] **REL-10 · Ream is ended by force**
  1. Change a saved file and a new one, without saving. Wait half a minute.
  2. End Ream in the task manager, the Activity Monitor, or with `kill -9`. Start it again.

  **Good when** the status bar says that unsaved changes were restored, and both texts are there.
  **Settles:** a part of [#129](https://github.com/t1sk3/ream/issues/129), which also asks for a crash during a save and a full disk.
- [ ] **REL-11 · Another program changes the file**
  1. Turn off *File → Save Automatically*. Open a file in Ream and change it in another editor.
  2. Change it in Ream without saving, change it in the other editor again, and save in Ream.

  **Good when** Ream first shows the change by itself, and then asks before it overwrites the other version.
- [ ] **REL-12 · Save As over a file**
  1. Make a copy of a file. *File → Save As…* over that copy, and open it in another program.

  **Good when** it holds the whole new text.
- [ ] **REL-13 · Go back to a version**
  1. *File → History…*, type a name, and click *Keep this version*.
  2. Change two files. In the same window, click *Compare*, then *Go back…*, and confirm.

  **Good when** both files are as they were, and the history also has the project from just before.

- [ ] **REL-20 · Save on a full disk**
  1. Use a USB stick or a small partition that is almost full, with a text file of some pages on it.
  2. *File → Save As…* over that file with a much longer text.

  **Good when** Ream says that there is no space, the old file is still whole, and the new text is still open in Ream.
  **Settles:** [#179](https://github.com/t1sk3/ream/issues/179), and a part of [#129](https://github.com/t1sk3/ream/issues/129)

## The system around it

- [ ] **REL-14 · Light and dark**
  1. Try Ream in *Light* and *Dark* under *View*, each with the system in light and in dark: four combinations.
  2. Choose *Same as System*, and change the theme of the system while Ream runs.
  3. Do one combination with the windows of *Document → Present Slides* open.

  **Good when** all text can be read, *Same as System* follows at once, and on macOS and Windows the title bars match Ream's theme.
  **Settles:** [#84](https://github.com/t1sk3/ream/issues/84), [#132](https://github.com/t1sk3/ream/issues/132)
- [ ] **REL-15 · File dialogs**
  1. Use *Open File…*, *Open Folder…*, *Save As…* and *Export PDF…*, with a folder that has a space and an é in its name.

  **Good when** each dialog is the one of the system, and does what it says.
  **Settles:** [#132](https://github.com/t1sk3/ream/issues/132)
  **Known:** [#153](https://github.com/t1sk3/ream/issues/153) (*Open Folder…* does not start next to the project)
- [ ] **REL-16 · The menu bar of macOS** *(only macOS)*
  1. Open every menu once. Use *Settings…* and *About Ream* from the menu *Ream*, and undo and paste from *Edit*.
  2. Look at *Edit* in a file that was just opened, after typing, after undoing, and with text selected.

  **Good when** the menus are at the top of the screen, items that cannot be used are grey, and the others work. In step 2, *Undo* and *Redo* are grey when there is nothing to undo or redo, and *Cut* and *Copy* when nothing is selected.
  **Settles:** [#132](https://github.com/t1sk3/ream/issues/132)
- [ ] **REL-17 · Report a problem**
  1. *Help → Report a Problem…*, read the details, and click *Open on GitHub*. Do not send the issue.

  **Good when** the text in the browser is the one from the window, with no file names, project names or your name in it, and it says which LaTeX was found.
  **Settles:** on macOS, [#80](https://github.com/t1sk3/ream/issues/80)

## After it is published

Ream only sees published versions, so do these after the release is out.

- [ ] **REL-18 · Update by itself**
  1. Start the version before this one: on Windows the installed one, on macOS the one from the disk image, on Linux the AppImage and then the tarball.
  2. Change a file without saving. Click *Update and Restart* beside "Ream … is out", then *Restart Now*.

  **Good when** Ream asks about the change, and the new version starts by itself. Check it in *About Ream*.
  **Settles:** [#85](https://github.com/t1sk3/ream/issues/85)
- [ ] **REL-19 · Update a package** *(only Linux)*
  1. With the `.rpm` or `.deb` of the version before installed, start Ream and read the notice.
  2. Install the new package over it.

  **Good when** the notice has no *Update and Restart*, and the new version starts with your settings.
- [ ] **REL-21 · The popup for a new version**
  1. Start the version before this one, but 0.11.0 or later, and wait without touching anything. If a new document or a window is open, close it first.
  2. Close the popup, and start Ream again. Go on with REL-18 or REL-23 from there.
  3. At the next version, click the buttons in the popup instead of closing it.
  4. Turn off *Settings → Updates → Show a popup for a new version*, and start the older version when another one is out.

  **Good when** the popup comes once, does not take the keys while you type, offers what fits how Ream was installed, and each button does what it says. Afterwards, and with the setting off, only the notice in the status bar is there.
  **Settles:** [#161](https://github.com/t1sk3/ream/issues/161)

## Package managers

From 0.11 on, after publishing. Wait until the workflow *Package managers* is green.

- [ ] **REL-22 · Install with apt or dnf** *(only Linux)*
  1. On a computer or virtual machine without Ream, follow [the guide](https://github.com/t1sk3/ream/blob/master/docs/guide.md#linux) for its system.
  2. Start Ream from the menu of the desktop.

  **Good when** the lines work as they are, the system does not warn about a missing signature, and Ream starts.
  **Settles:** a part of [#89](https://github.com/t1sk3/ream/issues/89)
- [ ] **REL-23 · Upgrade with apt or dnf** *(only Linux)*
  1. With the version before from the repository, start Ream when the new one is out. Click *Update it with your system*, and run the command in a terminal.
  2. Start Ream again.

  **Good when** the command is on the clipboard, it installs the new version, and your settings are still there.
  **Settles:** [#93](https://github.com/t1sk3/ream/issues/93), and a part of [#86](https://github.com/t1sk3/ream/issues/86)
- [ ] **REL-24 · Homebrew** *(only macOS)*
  1. Install Ream with the line in [the guide](https://github.com/t1sk3/ream/blob/master/docs/guide.md#macos-and-windows). Open it, also past the warning of macOS.
  2. At the next version, run `brew upgrade`. At another one, let Ream update itself, and run `brew upgrade` after that.

  **Good when** it installs, macOS asks what the guide says, and after both ways the new version starts.
  **Settles:** [#90](https://github.com/t1sk3/ream/issues/90), and a part of [#86](https://github.com/t1sk3/ream/issues/86)
- [ ] **REL-25 · winget** *(only Windows)*
  1. Once Microsoft accepted Ream, run `winget install t1sk3.Ream`.
  2. At the next version, run `winget upgrade t1sk3.Ream`. At another one, let Ream update itself, and run it after that.

  **Good when** it installs without administrator rights, any warning of Windows is one that the guide names, both ways end with the new version, and winget does not go back to an older one.
  **Settles:** [#91](https://github.com/t1sk3/ream/issues/91), and a part of [#86](https://github.com/t1sk3/ream/issues/86)
