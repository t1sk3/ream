# A notebook for your courses

At the end you have a notebook for lecture notes: a folder for each course, a file for each lecture, one PDF of everything, and blocks for definitions, theorems, examples, questions, to-dos and summaries. It works the same in Typst and LaTeX.

This guide sets up the notebook and explains its parts. For how to type along in a lecture, see [Taking notes in a lecture](taking-notes.md), which also compares the two languages.

## 1. Start from the template

1. Optional: *File → Settings…*, page *Working together*, *Your name*. The template puts it on the title page.
2. *File → New from Template…* (Ctrl+Shift+N) and choose *Notebook in Typst* or *Notebook in LaTeX*.
3. Choose where the notebook goes and its folder name. Ream makes the folder and opens it.

You get:

| File | What it is |
| --- | --- |
| `main.typ` or `main.tex` | The main file: a heading for each course, and below it one line per note. |
| `linear-algebra/`, `mechanics/` | Two example courses, with a file for each lecture. |
| `notebook.typ` or `notebook.sty` | The blocks, with their words and colours. |
| `created/page.typ` or `created/page.tex` | The design of the pages and the title page. Change it with *Document → Page Design…*. |

One notebook holds all your courses. If you rather have a PDF for each course, start a notebook for each.

## 2. Put in your own courses

1. In the file list, right-click a course folder and choose *Rename…*. Use a name without spaces, such as `calculus`.
2. In the main file, change the heading of the course and the folder in the lines below it.

For another course, choose *New course…* when you make its first note, as in the next step.

The example notes in the folders show the blocks. To throw one away, delete its line in the main file, and move its file to the trash in the file list.

## 3. Add a note

1. Choose *File → New Note…*, press Ctrl+K and then N, or right-click the folder of a course in the file list and choose *New note…*.
2. Type what the lecture is about. You can leave it empty: the note then has the date as its heading.
3. Check the course under *Course*. It is that of the open note, or else the one with the newest note. For another course, click it, or click *New course…* and type its name.
4. Press Enter.

Ream makes a file such as `linear-algebra/2026-09-21-bases.typ`, with today's date, the title, and the line that brings in the blocks. It adds the note to the main file, below the last note of the course, and puts the caret below the title. A new course gets a folder, and a heading behind the other courses.

Good to know:

- The name of the file has only the letters a to z, digits and hyphens, so that it works in every LaTeX and on every system: *Größe* becomes `grosse`. A title in another script, such as Greek or Chinese, gives a name with only the date. The title in the note keeps your text.
- If a name is taken, the new file gets a number. Ream never replaces a note.
- Signs such as `$` and `#` in a title are text, not code. For a formula in the title, change the heading in the note.
- The date in the note is in the language of the document for English, Dutch, German, French, Spanish and Italian, and in English for others.
- If the main file is open with changes that you have not saved, the new line is not saved yet either.
- With Vim keys, the note opens in normal mode.
- In a shared project, the note and its line reach the others too. Someone who may only view cannot make notes.

**Your own main file.** You can change the main file as you like. Ream finds the courses by their headings and the lines of the notes below them. When it finds no place that is certainly right, for example because the last note stands inside a block, it makes the note, leaves the main file alone, and shows the line for you to add.

*New Note…* also works in notebooks that do not come from the template, if the main file lists notes that are in folders and have names that start with a date, such as `algebra/2026-09-21.tex`, or if there is a `notebook.typ` or `notebook.sty` beside it. *New note…* is in the menu of a folder only when the main file lists such a note in it.

### By hand

1. Right-click the folder of the course, choose *New file…*, and type a name. With the date in front, such as `2026-09-21-bases.typ`, the notes stay in order.
2. Start the note with its heading:

   Typst, where the first line brings in the blocks:

   ```typst
   #import "../notebook.typ": *

   == Bases
   ```

   LaTeX:

   ```latex
   \section{Bases}
   ```

3. In the main file, add a line for it below the other notes of the course. A new course starts with a heading:

   Typst:

   ```typst
   = Calculus

   #include "calculus/2026-09-09-limits.typ"
   ```

   LaTeX:

   ```latex
   \chapter{Calculus}

   \input{calculus/2026-09-09-limits}
   ```

### Notes in LaTeX

In LaTeX, a note is a part of the main file, so:

- Packages and your own commands go in `main.tex` or `notebook.sty`, not in a note.
- Paths in a note, such as those of pictures, start from the folder of `main.tex`: `\includegraphics{linear-algebra/plane.png}`. Ream writes them so when you drag or paste a picture into a note.
- A label may be used only once in the whole notebook.

## 4. Use the blocks

| Block | Keys | Short code | Typst | LaTeX |
| --- | --- | --- | --- | --- |
| Definition | Ctrl+K, then D | `def` | `#definition[…]` | `\begin{definition} … \end{definition}` |
| Theorem | Ctrl+K, then H | `thm` | `#theorem[…]` | `\begin{theorem} … \end{theorem}` |
| Example | Ctrl+K, then E | `exa` | `#example[…]` | `\begin{example} … \end{example}` |
| Question | Ctrl+K, then Q | `que` | `#question[…]` | `\begin{question} … \end{question}` |
| To do | Ctrl+K, then T | `todo` | `#todo[…]` | `\begin{todo} … \end{todo}` |
| Summary | Ctrl+K, then S | `sum` | `#summary[…]` | `\begin{summary} … \end{summary}` |

The keys work anywhere in the text, and put text that you selected in the block; on macOS, the first is Command+K. A short code stands alone on a line, and Tab turns it into the block. *Insert → Block for Notes* has the blocks too. The user guide has the details of [the keys](../guide.md#blocks-for-notes) and [the short codes](../guide.md#short-codes).

A title is optional and comes first. In a new definition or theorem, type the title and press Tab to go to the text, or press Tab at once for one without a title.

```typst
#theorem[Pythagoras][
  In a right triangle, $a^2 + b^2 = c^2$.
]
```

```latex
\begin{theorem}[Pythagoras]
  In a right triangle, $a^2 + b^2 = c^2$.
\end{theorem}
```

Blocks have no numbers of their own, because those would differ from the ones in the lecture. Put the lecturer's number in the title, such as `Theorem 2.3`.

Each block has its word above it, so a print without colour is clear too. To change a word, for example into your own language, or a colour, edit the lines at the end of `notebook.typ` or `notebook.sty`.

## The preview

The order of the lines in the main file is the order in the PDF.

In Typst, the preview shows the whole notebook from any note, and follows each key.

LaTeX builds when you save. To keep that quick, a notebook that you start from the template in LaTeX has *Document → Build Only the Open Note* on:

- From a note, the preview shows the title page, the contents, the headings of the courses and this note. The status bar ends in "Only this note".
- From `main.tex`, it shows the whole notebook.
- Exporting, printing and presenting always use the whole notebook, which Ream builds first.

Choose *Build Only the Open Note* again to see the whole notebook from any note. A notebook from someone else, or one that you open on another computer, starts with it off. When Ream still builds the whole is in [Building only the open note](latex.md#building-only-the-open-note).

## When it does not work

- **"No notebook here" when you choose *New Note…*.** Open the folder of the notebook with *File → Open Folder…*. For a notebook that you made yourself, see [Your own main file](#3-add-a-note).
- **A note is not in the PDF.** Its line is missing in the main file; see step 3.
- **"unknown variable: definition" in Typst.** The first line of the note, `#import "../notebook.typ": *`, is missing.
- **LaTeX says that `\todo` or another command is already defined.** A package makes a command of the same name, such as `todonotes` with `\todo`, or `amsthm` with your own `\newtheorem{theorem}`. Use one of the two: leave out the package or your own definition, or delete the block's line in `notebook.sty`.
- **A long block in LaTeX does not continue on the next page.** That needs the package `framed`. *Small* and *Medium* of TeX Live in Ream do not have it: a block then stays on one page, and the build warns about it. To get it, add `\usepackage{framed}` to `main.tex` above `\usepackage{notebook}` and save; the error has an *Install the package* button. For other LaTeX, see [Getting LaTeX to build](latex.md).
