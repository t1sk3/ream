# Writing and keys

One computer, with a keyboard layout that you use every day; note which one. The guide is [Keys of your own](https://github.com/t1sk3/ream/blob/master/docs/how-to/keys.md).

## Shortcuts of several keys

- [ ] **WRI-01 · Record a shortcut**
  1. In *Settings → Shortcuts*, give *Duplicate Line* the keys Ctrl+K and then L, as the guide says.
  2. Use it in a document. Look for it in the menu too.

  **Good when** you see the keys while you press them, the line is there twice, no letter is typed, and the menu shows the keys behind the name.
  **Settles:** [#103](https://github.com/t1sk3/ream/issues/103)
- [ ] **WRI-02 · Change your mind**
  1. Press Ctrl+K, and wait. Then press Escape. Do it again with a click in the text, and by going to another program and back.
  2. Press Ctrl+K and then a key that belongs to no shortcut. Type on.

  **Good when** the status bar shows what Ream waits for, each of these ends the wait, and no letter that you type is lost or late.
  **Settles:** [#103](https://github.com/t1sk3/ream/issues/103)
- [ ] **WRI-03 · Keys that are in use**
  1. Give a command the keys Ctrl+B and then X, and read what the settings say before you save.
  2. Use *Reset All* afterwards.

  **Good when** it is clear which command loses its keys, before it happens, and *Reset All* brings back all of them.
  **Settles:** [#103](https://github.com/t1sk3/ream/issues/103)
- [ ] **WRI-04 · Your own keyboard**
  1. Record shortcuts with keys that need Shift or AltGr on your keyboard, such as / or @, and with a letter with an accent.
  2. Type a paragraph with accents and dead keys.

  **Good when** the recorded keys work, and typing is as before.
  **Settles:** [#103](https://github.com/t1sk3/ream/issues/103)

## Lists

- [ ] **WRI-11 · Lists go on by themselves**
  1. In a Typst document, type `- one`, Enter, `two`, Enter, Enter, and a sentence. Do it again with `+`, and with a list inside another one.
  2. In a LaTeX document, type `\begin{itemize}`, Enter, `one`, Enter, `two`, Enter, Enter, and a sentence. Take suggestions from the menu with Enter on the way.
  3. Undo a few times. Then open the search bar with the caret in an item, look for something, and press Enter in it.

  **Good when** each item starts by itself, the sentence is below the list, the caret stays in view at the bottom of the window, Enter still takes a suggestion, and searching adds no item.
  **Settles:** [#112](https://github.com/t1sk3/ream/issues/112)

## Short codes

- [ ] **WRI-12 · Codes in a formula**
  1. In a Typst document, type `$`, then `ff`, Tab, `xsr`, Tab, Tab, `sq`, Tab, `y`, Tab, Tab. Watch the preview.
  2. Do the same in a LaTeX document. Type quickly, as in a lecture.
  3. Type `sq` in a Typst formula, wait for the suggestions, and press Tab. Do it again with Down before Tab, and with Enter instead of Tab.
  4. Undo a few times.

  **Good when** you get a fraction with x² above and a root below, the caret ends behind it, Tab writes the square root whether the suggestions are open or not, a suggestion that you moved to is taken, and undo brings back what you typed.
  **Settles:** [#113](https://github.com/t1sk3/ream/issues/113)
- [ ] **WRI-13 · Codes in text**
  1. In a document without blocks of its own, type `def` alone on a line and press Tab. Do it with `todo` too, and with `undef`.
  2. In a LaTeX document with `\newtheorem{definition}{Definition}` in its preamble, do the same with `def`, and build.
  3. In a project from the template *Notebook in Typst*, and in *Notebook in LaTeX*, use all six codes in a note.
  4. Open *Insert → Short Code…*, look for `limit`, and choose it with the caret in a sentence.

  **Good when** the first gives the word in bold, `undef` only gets spaces, the second gives an environment and builds, the notebooks give their coloured blocks, and the list shows every code and puts the limit in a formula of its own.
  **Settles:** [#113](https://github.com/t1sk3/ream/issues/113)
- [ ] **WRI-14 · Codes of your own**
  1. With a Typst and a LaTeX document open, add the three examples of [the guide](https://github.com/t1sk3/ream/blob/master/docs/guide.md#short-codes-of-your-own) in *Settings → Short codes*. Do one of them without the mouse, and look at what stands below each text.
  2. Use each in both documents, `wrt` in the middle of a sentence. Undo a few times.
  3. Add a code `def` for text. Then try to add `def` again, a code with a space in it, and one without a text.
  4. Look at *Insert → Short Code…*. Then remove your `def`, put it back, and remove it again.
  5. Make the window small, and change a code with a text of ten lines.

  **Good when** the codes work without starting Ream again, the window says that your `def` goes before the one of Ream, each mistake gets a clear message and loses nothing that you typed, *Save* can always be reached, and Ream's `def` is back at the end.
  **Settles:** [#114](https://github.com/t1sk3/ream/issues/114)

## Shortcuts for notes

- [ ] **WRI-15 · Blocks behind Ctrl+K**
  1. In a project from the template *Notebook in Typst*, press Ctrl+K and then D in a note. Type a title, press Tab, and type a sentence. Do the same with H, E, Q, T and S, some of them with Ctrl still down for the letter, as fast as you can.
  2. Select two lines, and press Ctrl+K and then E. Undo it.
  3. Press Ctrl+K and then D with the caret in a formula in a sentence, and in a formula on several lines.
  4. Press Ctrl+K and then N.
  5. Open *Insert → Block for Notes*, and choose a block there.
  6. On macOS, use ⌘+K, and look whether ⌃K still deletes to the end of the line. Try ⌘+K and then ⌘+Q too.

  **Good when** no letter is typed or lost, each block comes with the caret in it, the selected lines go into the block and come back with one undo, a formula stays whole, the menu shows the keys, and Ream does not quit.
  **Settles:** [#118](https://github.com/t1sk3/ream/issues/118)
- [ ] **WRI-16 · Blocks with Vim keys**
  1. With *Vim keys* on, press Ctrl+K and then T in normal mode, type a few words, and press Escape and `u`.
  2. Select a line with `V`, and press Ctrl+K and then D.

  **Good when** the block comes below the line, you can type in it at once, `u` first takes back the words, and the selected line ends up in the definition.
  **Settles:** [#118](https://github.com/t1sk3/ream/issues/118)

## A whole lecture

For a real lecture of about an hour and a half, or a recorded one that you do not pause. Read [Taking notes in a lecture](https://github.com/t1sk3/ream/blob/master/docs/how-to/taking-notes.md) before. During the lecture, only make a to-do block with a few words when something of Ream is in the way; write it down afterwards, on the issue:

- what you wanted to type and could not, or not fast enough: a symbol, a block, a short code that is missing;
- which key did something else than you expected, and what you pressed;
- where you waited for Ream, how long, and how many notes and pictures the notebook had;
- where you took your hand to the mouse;
- what you looked for afterwards in this note or another one, and how you found it;
- how many to-dos were about the lecture and how many about Ream, and whether you would do the next lecture with it.

What is worth doing gets an issue of its own, in the milestone 0.13.

- [ ] **WRI-17 · A lecture in Typst**
  1. Take notes of a whole lecture with formulas, in a notebook from the template *Notebook in Typst*. Use *New Note…*, lists, short codes and Ctrl+K, and paste at least one slide.
  2. Afterwards, go through the to-dos, write the summary, and export the PDF.

  **Good when** you kept up, you found your place in the preview with Ctrl+Shift+J, and you can read the notes a day later.
  **Settles:** a part of [#119](https://github.com/t1sk3/ream/issues/119)
- [ ] **WRI-18 · A lecture in LaTeX**
  1. Do the same in a notebook from the template *Notebook in LaTeX*. Turn on *File → Save Automatically* for one half of the lecture, and press Ctrl+S yourself in the other.

  **Good when** you kept up, no build made you wait, the status bar said "Only this note" most of the time, and the exported PDF has the whole notebook. Write down which half was better.
  **Settles:** a part of [#119](https://github.com/t1sk3/ream/issues/119)
- [ ] **WRI-19 · Paste a screenshot**
  1. In a note of a notebook in Typst, copy a part of the screen with the tool of the system, and paste it. Do it again with another part. Save, and look at the preview.
  2. Do the same in a notebook in LaTeX, and once with a folder `figures` at the top of the notebook.
  3. Copy a picture in the browser, and paste it.

  **Good when** each picture is in the preview, the code is there at once or, on Windows, within a second or so, and the project has one PNG for each and no `.bmp`.
  **Settles:** a part of [#119](https://github.com/t1sk3/ream/issues/119)

## Vim keys

Turn on *Vim keys* in *Settings → Writing* first. The guide is [Vim keys](https://github.com/t1sk3/ream/blob/master/docs/how-to/vim.md).

- [ ] **WRI-05 · Select a block**
  1. In a file with several lines, press Escape, then Ctrl+V, `jj` and `l`.
  2. Press `I`, type `% ` and press Escape. Then press `u`.

  **Good when** the block is clearly visible in all three lines, the bar below says VISUAL BLOCK, the text comes in all three lines, and one `u` takes it all away.
  **Settles:** a part of [#105](https://github.com/t1sk3/ream/issues/105)
- [ ] **WRI-06 · Write over text**
  1. Press `R`, type some letters, and take them back with Backspace.
  2. Do it again with an é from a dead key, or a word from an input method.

  **Good when** the caret is a block, the old letters come back, and nothing is lost or doubled. Write down what happens with the é.
  **Settles:** a part of [#105](https://github.com/t1sk3/ream/issues/105)
- [ ] **WRI-07 · Record a macro**
  1. On the first of ten lines, press `qa`, `A;`, Escape, `j` and `q`. Then press `9@a`, and after that `u`.

  **Good when** the bar shows `@a` while recording, all ten lines end in `;` at once, and one `u` takes back nine of them.
  **Settles:** a part of [#105](https://github.com/t1sk3/ream/issues/105)
- [ ] **WRI-08 · Paste with Vim keys**
  1. In normal mode, press Ctrl+V. Press Escape, then `i`, and paste as you always do.
  2. On macOS, also paste with ⌘+V in normal mode.

  **Good when** Ctrl+V starts a block in normal mode, and pasting works in the other cases.
  **Settles:** a part of [#105](https://github.com/t1sk3/ream/issues/105)
- [ ] **WRI-09 · A vimrc**
  1. In *Settings → Writing*, click *Open* next to *vimrc*. Take away the quote in front of `inoremap jk <Esc>`, and save.
  2. In a document, press `i`, type `hello`, and then `jk` quickly. Type some words with a single j too.
  3. Add a line `!ls` to the vimrc and save. Take it out again in another program, and go back to Ream.

  **Good when** `jk` leaves insert mode and `hello` stays, a single j is never slow, Ream names the line with the mistake, and the change from the other program works at once.
  **Settles:** a part of [#105](https://github.com/t1sk3/ream/issues/105)

## Colours

- [ ] **WRI-10 · A theme of your own**
  1. In *Settings → Appearance*, click *Open folder* next to *Your own themes*. Put the two files of [the guide](https://github.com/t1sk3/ream/blob/master/docs/how-to/themes.md) in it, and choose *Harbour Light* and *Harbour Dark*.
  2. Look at the text, the files, tabs, menus, a dialog, selected text and a mistake in the document, in light and in dark.
  3. With Ream open, change `background` in one of the files in another program. Then make it `blue`, look below *Your own themes*, and put it right again.
  4. Go to *Writing* in the settings, and look whether the settings for Vim keys and the vimrc are there too.

  **Good when** both themes appear without starting Ream again, all text can be read, a change shows within a second or so, and the settings name the file, the line and the mistake.
  **Settles:** [#104](https://github.com/t1sk3/ream/issues/104)
