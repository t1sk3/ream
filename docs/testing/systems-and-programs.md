# Systems and other programs

Each check needs something of its own. Do those that you have the things for, and write "skipped" behind the others.

## Files and settings

- [ ] **SYS-01 · Older and mixed files**
  1. Open a `.tex` file in Latin-1 with an é in it and `\usepackage[latin1]{inputenc}`, and build it.
  2. Type a → in it and save. Take it out, type an ü, and save again.
  3. Click *Windows-1252: convert to UTF-8…* in the status bar, read the question, and choose *Convert*. Build again.
  4. Open a file in which some lines end as on Windows and others as on Linux. Change one line, save, and look at the changes with Git.

  **Good when** both builds have the right letters, the first save names the → and leaves the file on disk as it was, the question names the right file, the document says `utf8` after it, and Git shows only the line that you changed. Make both files yourself.
  **Settles:** [#178](https://github.com/t1sk3/ream/issues/178), [#180](https://github.com/t1sk3/ream/issues/180)
- [ ] **SYS-02 · Two windows, one settings file** *(only Linux, Windows)*
  1. With Ream open, open a `.typ` file from the file manager, so that a second Ream starts.
  2. Change the theme in the first one, then another setting in the second one. Quit both, and start Ream.

  **Good when** both changes are still there. While both were open, each kept its own theme.
  **Settles:** [#177](https://github.com/t1sk3/ream/issues/177)
- [ ] **SYS-16 · Opening from outside** *(only Linux, Windows)*
  1. Close Ream, and open a `.tex` file in Latin-1 from the file manager.
  2. Close Ream, and start it in a terminal with the name of a file that does not exist.

  **Good when** the first shows its text, and the second opens a window with a message that names the file.
  **Settles:** [#178](https://github.com/t1sk3/ream/issues/178)
- [ ] **SYS-03 · A refused update**
  1. This needs a test build that reads its updates from another place, with a changed file or a wrong signature there. Never put a broken file in a real release. Without such a build, skip this check.
  2. Click *Update and Restart*.

  **Good when** the status bar says "Not updated" with the reason, and the old version still starts.
  **Settles:** [#85](https://github.com/t1sk3/ream/issues/85)

## LaTeX

- [ ] **SYS-04 · Tectonic and an installed LaTeX**
  1. Write for a day in one document with an installed LaTeX, and in another with Tectonic, with `biblatex` in both.

  **Good when** both build each time. Tectonic needs Biber from *Tools → Programs…*.
  **Settles:** [#133](https://github.com/t1sk3/ream/issues/133)
- [ ] **SYS-05 · Stop a build**
  1. Make a LaTeX document that takes at least ten seconds. Save it, and save a change while it builds. Then save again and quit Ream during the build.
  2. Look for `latexmk`, `pdflatex` and `perl` in the task manager, the Activity Monitor, or with `ps`.

  **Good when** the first build makes place for the second, and none of these programs is left after Ream quits.
  **Settles:** [#133](https://github.com/t1sk3/ream/issues/133), on Windows

- [ ] **SYS-20 · Build only the open note**
  1. Open a LaTeX project whose main file brings in several notes, each with a line `\input{…}`, and choose *Document → Build Only the Open Note*.
  2. Go through the notes, change some, and click in the preview and in the text to jump. Compare numbers and references with the main file, which shows the whole.
  3. Export the PDF, and print or present it, with a note open.

  **Good when** the status bar says "Only this note", the numbers are those of the whole, jumps lead to the right place, and what you export, print or present is the whole document.
  **Settles:** [#117](https://github.com/t1sk3/ream/issues/117)

## Paper, programs and agents

- [ ] **SYS-06 · Print**
  1. *File → Print…*: print two copies of pages 2 to 3, on both sides if the printer can. On Windows, the program for PDF files does the printing.

  **Good when** the paper has the right pages, at the right size.
  **Settles:** [#134](https://github.com/t1sk3/ream/issues/134)
- [ ] **SYS-07 · Zotero**
  1. Follow step 4 of [the guide on sources](https://github.com/t1sk3/ream/blob/master/docs/how-to/sources-and-language.md#4-cite-from-zotero) with your own library.

  **Good when** the source is in the bibliography of the project, and is cited.
  **Settles:** [#135](https://github.com/t1sk3/ream/issues/135)
- [ ] **SYS-08 · LanguageTool**
  1. Follow step 6 of [the same guide](https://github.com/t1sk3/ream/blob/master/docs/how-to/sources-and-language.md#6-grammar-with-languagetool), with a real server and a text that is not English.

  **Good when** *Find it on this computer* finds it, and mistakes are marked in the right place.
  **Settles:** [#135](https://github.com/t1sk3/ream/issues/135)
- [ ] **SYS-09 · Excel** *(only macOS, Windows)*
  1. Import a sheet as in [the guide on Stata and Excel](https://github.com/t1sk3/ream/blob/master/docs/how-to/stata-and-excel.md#straight-from-the-spreadsheet). Change it in Excel and save, while Ream is open.
  2. Do it again with a decimal comma in the settings of the system.

  **Good when** the table follows, and the numbers are right both times.
  **Settles:** [#135](https://github.com/t1sk3/ream/issues/135)
- [ ] **SYS-10 · Stata**
  1. Follow [the same guide](https://github.com/t1sk3/ream/blob/master/docs/how-to/stata-and-excel.md) with a real Stata: `esttab`, `plain`, `graph export` and `collect export … tableonly`.

  **Good when** the document changes each time Stata writes the files again.
  **Settles:** [#135](https://github.com/t1sk3/ream/issues/135)
- [ ] **SYS-11 · An AI agent**
  1. Install an agent under *Tools → AI Agents…* and log in. Break a line of the document, and ask the agent to find the error and to look at the page.
  2. Reject its first change, and accept the second.

  **Good when** it names the error, says what is on the page, and only the change that you accepted is in the file.
  **Settles:** [#138](https://github.com/t1sk3/ream/issues/138)
- [ ] **SYS-17 · Log in to an agent in a terminal**
  1. This needs an agent that is logged out and offers a login in a terminal. Open a project, click the robot button, and choose the agent and that login. Read the command, click *Back*, and choose the login again.
  2. Click *Run in a terminal*. On Linux and macOS, run `ps -ef` in another terminal while that window is open. Log in, click *Try again* in Ream, and send a message.
  3. Log out. Do it again with *Copy command*, in a terminal that you open yourself; on Windows in PowerShell.

  **Good when** the command is short enough to look over (of a search path, only the folder that Ream adds), nothing runs before the click, `ps` shows no variables of the login, one window opens in front, the chat goes on without starting Ream again, and the copied command works as it is. On macOS, no warning is in the way.
  **Settles:** [#110](https://github.com/t1sk3/ream/issues/110)

## Everyone can use it

- [ ] **SYS-12 · Only the keyboard**
  1. Without a mouse, open a folder, change a file, go to the preview with F6, and change a setting.

  **Good when** you always see where you are, and can get everywhere.
- [ ] **SYS-13 · A screen reader: writing and menus**
  1. Start Orca on Linux (Super+Alt+S), VoiceOver on macOS (Command+F5) or NVDA on Windows (Ctrl+Alt+N), and then Ream, with a folder. Cover the screen. Open a document and write a paragraph.
  2. Use *File → Settings…*, a project in *File → Open Recent*, and *File → Quit*. Press them once with Enter, and once with the keys of the screen reader itself, such as NVDA+Enter or VO+Space.

  **Good when** you hear what each button and field is, and each item of the menu once, and it does what it says. Speech does not get in the way of typing, and each letter comes only once.
  **Settles:** [#107](https://github.com/t1sk3/ream/issues/107), [#108](https://github.com/t1sk3/ream/issues/108)
  **Known:** [#205](https://github.com/t1sk3/ream/issues/205) (fold buttons, and numbers and explanations in the settings), [#203](https://github.com/t1sk3/ream/issues/203) (suggestions say nothing), [#204](https://github.com/t1sk3/ream/issues/204) (the *Find* bar)
- [ ] **SYS-18 · A screen reader: the preview**
  1. Open a document of at least two pages, with a formula and a list. Press F6 until you hear "Page 1 of …".
  2. Press Ctrl+Down (Option+Down on macOS) until you are past the end of the page, and go back with Ctrl+Up (Option+Up).
  3. Go back to the text with Shift+F6, change a word, wait, and press F6.

  **Good when** you hear whole words in the right order, "Formula" before a formula on a line of its own, and the number of each new page. After the change you are at the same paragraph, and nothing was read by itself.
  **Settles:** [#109](https://github.com/t1sk3/ream/issues/109)
- [ ] **SYS-19 · A screen reader: problems and settings**
  1. In a Typst document, type `#nosuch ` and wait two seconds. Go to another line and press F8. Remove it, and wait. Write on for a while.
  2. Open the settings with Ctrl+, (Command+, on macOS). Press Tab, Down, Enter and Tab. Go to *Appearance*, press its list with the keys of the screen reader itself, and choose another.
  3. Choose *Table…* in the *Insert* menu, and press Tab until you are in the cells.

  **Good when** you hear the error with its line, again after F8, and "No problems" once. The settings stay open after Enter, the list says its name and its choices, and a cell says "Row 1, column 1".
  **Settles:** [#108](https://github.com/t1sk3/ream/issues/108), [#202](https://github.com/t1sk3/ream/issues/202)
- [ ] **SYS-15 · The menus in the window** *(only Linux, Windows)*
  1. Make the window low, so that *File* does not fit in it. Open it with the mouse, scroll to the end, and choose something there.
  2. Open a project from *File → Open Recent*. Move the mouse to it straight and at an angle.
  3. Go from one menu to the next with the mouse and with the arrow keys. Close one with Escape, and with a click on its name.

  **Good when** the menus feel like those of other programs, nothing closes too early, and typing goes on where it was.
  **Settles:** [#107](https://github.com/t1sk3/ream/issues/107)
- [ ] **SYS-14 · Someone new**
  1. Give someone who never used Ream [your first document](https://github.com/t1sk3/ream/blob/master/docs/how-to/first-document.md), and only watch.
  2. Ask people who wrote something real in Ream, such as a thesis, what went wrong.

  **Good when** the first one gets to a PDF without help. Note each place where they stopped.
  **Settles:** [#125](https://github.com/t1sk3/ream/issues/125)
