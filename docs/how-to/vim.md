# Vim keys

For people who know Vim. *Vim keys* in the settings, under *Writing*, edits the text with its normal, insert, visual and replace mode. The bar at the bottom shows the mode and the keys of a command that is not complete.

## Macros

A macro is a row of keys that you use again. For example, to put a semicolon behind each of ten lines:

1. Put the caret on the first line and press `qa`. The bar shows `@a`: the keys now also go to register `a`.
2. Press `A;`, Escape and `j`.
3. Press `q` to stop.
4. Press `9@a` to do the same on the nine lines below.

`@@` plays the last one again. `qA` adds more keys to register `a`. A macro is text: `"ap` puts it in the document, where you can change it, and `"ay` with a motion copies it back.

A macro stops when a key cannot do its work, such as `j` on the last line or a search that finds nothing. So `100@a` simply goes on to the end of the text. A macro that would go on for too long, such as one that plays itself, is stopped after three seconds at most, and the bar says so. `u` takes back everything that one run did.

Shortcuts of Ream, the menus and the mouse do not become part of a macro.

## Marks

`ma` marks the place of the caret with the letter `a`; you have `a` to `z` in each file. `` `a `` goes back to that place, and `'a` to the first letter of its line. Both work with operators: `d'a` deletes the lines up to the mark. Marks stay with their text when you type, and also when others change the text in a shared project. They are gone when you close the file.

Ream sets some marks itself: `''` goes back to where you were before you jumped away, `` `. `` to the last change, and `` `< `` and `` `> `` to the ends of the last selection.

## Columns

Ctrl+V selects a block of columns. To put `% ` in front of three lines, press Ctrl+V, `jj`, `I`, type `% ` and press Escape: the text appears in the first line while you type, and in the others after Escape.

- `d`, `c`, `y` and `r` work on the block, and `A` adds text behind it. With `$`, the block goes up to the end of each line.
- `p` and `P` put a deleted or copied block back as a block. Lines that are too short get spaces.
- `>` and `<` move the whole lines.

## Replace

`R` writes over the text that is there. Backspace brings the old letters back. Text from an input method, such as for Chinese, goes in between instead.

## Searching

`/` and `?` look for a pattern, and `n` and `N` for the next ones. `:s/old/new/` uses the same patterns. They are those of [the regex library of Rust](https://docs.rs/regex/latest/regex/#syntax), which are like those of many other programs, and not quite those of Vim: `(a|b)+` instead of `\(a\|b\)\+`. `^` and `$` are the start and the end of a line, and `\<` and `\>` those of a word. A pattern cannot look back at what it matched, and in return none can make Ream hang: one that needs more than a second is stopped, and the bar says so.

If nothing matches the pattern, Ream looks for exactly the text that you typed. So `/\section` finds the command `\section`, although `\s` stands for a space in a pattern. Write `\\section` to be sure.

Small letters also find capitals. With a capital in what you look for, both must be the same.

`:s` takes a pattern as it is written: it does not look for the plain text instead, and it makes a difference between small letters and capitals, unless you add an `i`, as in `:%s/ream/Ream/gi`.

## What is different from Vim

- Normal mode takes Ctrl+D, U, F, B, R and V for itself. On Linux and Windows, Ctrl+V only pastes in insert mode; use `"+p` in normal mode.
- Marks with capitals, which go to other files, are not there.
- `u` inside a macro takes back all that this run of the macro did before.
- What someone else changes while you are in replace mode, or typing in a block, splits what you did into two steps for `u`.
