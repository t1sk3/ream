# A notebook for your courses

At the end you have a notebook for lecture notes: a folder for each course, a file for each lecture, one PDF of everything, and blocks for definitions, theorems, examples, questions, to-dos and summaries. It works the same in Typst and LaTeX.

Typst is lighter to type and its preview follows each key; LaTeX builds when you save.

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

For another course, add a heading and lines in the same way:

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

## 3. Add a note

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

3. In the main file, add a line for it below the other notes of the course, as in step 2.

In LaTeX, a note is a part of the main file, so:

- Packages and your own commands go in `main.tex` or `notebook.sty`, not in a note.
- Paths in a note, such as those of pictures, start from the folder of `main.tex`: `\includegraphics{linear-algebra/plane.png}`.
- A label may be used only once in the whole notebook.

In Typst, the preview shows the whole notebook from any note. In LaTeX, a new notebook shows only the open note, with the numbers it has in the whole, as that builds faster; see [The preview in LaTeX](#the-preview-in-latex). The order of the lines in the main file is the order in the PDF.

## 4. Use the blocks

| Block | Typst | LaTeX |
| --- | --- | --- |
| Definition | `#definition[…]` | `\begin{definition} … \end{definition}` |
| Theorem | `#theorem[…]` | `\begin{theorem} … \end{theorem}` |
| Example | `#example[…]` | `\begin{example} … \end{example}` |
| Question | `#question[…]` | `\begin{question} … \end{question}` |
| To do | `#todo[…]` | `\begin{todo} … \end{todo}` |
| Summary | `#summary[…]` | `\begin{summary} … \end{summary}` |

A title is optional and comes first:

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

You do not have to type all that: `def` alone on a line and then Tab writes a definition, and `thm`, `exa`, `que`, `todo` and `sum` the others. In a definition and a theorem, type the title and press Tab to go to the text, or press Tab at once for one without a title. There are [short codes](../guide.md#short-codes) for formulas too, such as `ff` for a fraction.

Blocks have no numbers of their own, because those would differ from the ones in the lecture. Put the lecturer's number in the title, such as `Theorem 2.3`.

Each block has its word above it, so a print without colour is clear too. To change a word, for example into your own language, or a colour, edit the lines at the end of `notebook.typ` or `notebook.sty`.

## The preview in LaTeX

A notebook that you start from the template in LaTeX has *Document → Build Only the Open Note* on:

- From a note, the preview shows the title page, the contents, the headings of the courses and this note. The status bar ends in "Only this note".
- From `main.tex`, it shows the whole notebook.
- Exporting, printing and presenting always use the whole notebook, which Ream builds first.

Choose *Build Only the Open Note* again to see the whole notebook from any note. A notebook from someone else, or one that you open on another computer, starts with it off. When Ream still builds the whole is in [Building only the open note](latex.md#building-only-the-open-note).

## When it does not work

- **A note is not in the PDF.** Its line is missing in the main file; see step 3.
- **"unknown variable: definition" in Typst.** The first line of the note, `#import "../notebook.typ": *`, is missing.
- **LaTeX says that `\todo` or another command is already defined.** A package makes a command of the same name, such as `todonotes` with `\todo`, or `amsthm` with your own `\newtheorem{theorem}`. Use one of the two: leave out the package or your own definition, or delete the block's line in `notebook.sty`.
- **A long block in LaTeX does not continue on the next page.** That needs the package `framed`. *Small* and *Medium* of TeX Live in Ream do not have it: a block then stays on one page, and the build warns about it. To get it, add `\usepackage{framed}` to `main.tex` above `\usepackage{notebook}` and save; the error has an *Install the package* button. For other LaTeX, see [Getting LaTeX to build](latex.md).
