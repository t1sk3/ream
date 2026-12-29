# Taking notes in a lecture

At the end you have the notes of one lecture, with a list, a definition, a formula, a slide, and what you still have to look up, typed while the lecturer talks. It works the same in Typst and LaTeX.

**Typst or LaTeX?** Typst is lighter: there is less to type, and the preview follows each key and shows the whole notebook. LaTeX builds when you save, which takes a second or more, and in a new notebook the preview shows only the open note. If nobody asks you for LaTeX, take notes in Typst.

On macOS, Command takes the place of Ctrl.

## 1. Before the lecture

1. Once per term: make a notebook with your courses. [A notebook for your courses](notebook.md) shows how; the example here uses its template with the course *Linear Algebra*.
2. Open the folder of the notebook, and in it the last note of the course.
3. Press Ctrl+K and then N, or choose *File → New Note…*. Type what the lecture is about, here `Eigenvalues`, and press Enter.

The note is in the notebook, with today's date, and the caret is where you start to type.

The preview does not scroll along by itself. Once something is in the note, press Ctrl+Shift+J to see the place of the caret in the preview, and again whenever you lost it. In LaTeX, this shows what was built last.

In LaTeX, do this a few minutes early. The first build after a new note is of the whole notebook, and so takes longer. If you do not want to press Ctrl+S during the lecture, turn on *File → Save Automatically*: Ream then saves, and builds, when you stop typing for a second.

## 2. During the lecture

Type each part as below. The result of all parts is at the end of this step.

### Points in a list

- Typst: type `- directions that a matrix keeps` and press Enter. The next `- ` is there already.
- LaTeX: type `\begin{itemize}` and press Enter. Ream writes the first `\item` and the `\end{itemize}`. Type `directions that a matrix keeps` and press Enter.

Type `needed: determinants`. Press Enter twice to end the list.

### A definition

1. Press Ctrl+K and then D.
2. Type the title, `Eigenvalue`, and press Tab. Without a title, press Tab at once.
3. Type the text. In Typst: `A number $lambda$ with $A v = lambda v$ and $v != 0$.` In LaTeX: `A number $\lambda$ with $A v = \lambda v$ and $v \neq 0$.`
4. To go on below the block, press the down arrow and then Ctrl+Enter.

H instead of D gives a theorem, and E an example. If you find out only later that something was an example, select it and press Ctrl+K and then E: the block goes around it.

### A formula with short codes

In a formula, `ff` and Tab is a fraction, `sq` and Tab a square root, and `sr` right behind a letter and Tab a square. Tab also goes to the next place to fill in. So this is the whole of λ = (t ± √(t² − 4d)) / 2:

| Type | Typst | LaTeX |
| --- | --- | --- |
| The start | `$ lambda = ` | `\[ \lambda = ` |
| `ff`, Tab | `frac(a, b)`, with the `a` selected | `\frac{a}{b}`, with the `a` selected |
| The start of the top | `t plus.minus ` | `t \pm ` |
| `sq`, Tab | `sqrt(x)`, with the `x` selected | `\sqrt{x}`, with the `x` selected |
| `tsr`, Tab | `t^2` | `t^2` |
| ` - 4 d`, Tab, Tab | out of the root, and to the `b` | the same |
| `2`, Tab | out of the fraction | the same |
| The end | ` $` | ` \]` |

Press Enter to go on below it. [All short codes](../guide.md#short-codes) are in the user guide. For what your course writes all the time, [make your own](../guide.md#short-codes-of-your-own) before the next lecture.

### Something to come back to

- A question: Ctrl+K and then Q, and type `Can a matrix have no eigenvalue?`
- Something to do: Ctrl+K and then T, and type `Proof of 3.2, page 214`.

Leave each block with the down arrow and Ctrl+Enter, as above.

### A slide

1. Take a screenshot of the slide with your system, and choose there to copy it. On Windows, Windows+Shift+S does that; on macOS, Control+Shift+Command+4; on Linux, it depends on the desktop, often the Print key.
2. Press Ctrl+V on an empty line of the note. With Vim keys, do this in insert mode.

Ream puts the picture in the notebook as a file, and the code for it in the note. Press Enter to go on.

- The file is called `picture.png`, and the next ones `picture-2.png` and so on.
- In Typst, it goes beside the note, in the folder of the course. In LaTeX, it goes beside `main.tex`, because paths start there. If you make a folder `figures` or `images` at the top of the notebook, all pasted pictures go there, in both languages.
- The picture is as wide as the page allows. To make it smaller, write `#image("picture.png", width: 60%)` in Typst, or `width=0.6\linewidth` in LaTeX.
- Undo takes the code away, but not the file.

### When you fall behind

- **Do not catch up; mark the gap.** Press Ctrl+K and then T, type `missed: slide 14`, and go on with what is said now. Or paste the slide, and write the words later.
- **Leave mistakes.** The one that you just made is listed below the text, and F8 goes to it when there is time. A formula that does not work out can be words for now.
- **Do not look for a symbol.** Type its name as a word and go on. Afterwards, *Insert → Symbol or Formula…* finds it.

### The result

Typst:

```typst
- directions that a matrix keeps
- needed: determinants
#definition[Eigenvalue][
  A number $lambda$ with $A v = lambda v$ and $v != 0$.
]
$ lambda = frac(t plus.minus sqrt(t^2 - 4 d), 2) $
#question[
  Can a matrix have no eigenvalue?
]
#todo[
  Proof of 3.2, page 214
]
#image("picture.png")
```

LaTeX:

```latex
\begin{itemize}
  \item directions that a matrix keeps
  \item needed: determinants
\end{itemize}
\begin{definition}[Eigenvalue]
  A number $\lambda$ with $A v = \lambda v$ and $v \neq 0$.
\end{definition}
\[ \lambda = \frac{t \pm \sqrt{t^2 - 4 d}}{2} \]
\begin{question}
  Can a matrix have no eigenvalue?
\end{question}
\begin{todo}
  Proof of 3.2, page 214
\end{todo}
\includegraphics[width=\linewidth]{picture.png}
```

## 3. After the lecture

Best on the same day, while you still know what was said:

1. **Go through the gaps.** Press Ctrl+F and look for `#todo` and `#question` in Typst, or `{todo}` and `{question}` in LaTeX. This looks in the open note only; Ream has no list of all to-dos in the notebook. Fill in what you can, and delete the blocks that are done.
2. **Write the summary.** Put the caret on an empty line at the end, or below the title, press Ctrl+K and then S, and type `Eigenvalues are the zeros of a polynomial.`
3. **Save** with Ctrl+S.
4. **Export**, if you want a PDF to read or print elsewhere: *File → Export PDF…* (Ctrl+E). It is of the whole notebook, also when the preview shows only the open note.

## When it does not work

- **Ctrl+K and D gives the bold word "Definition." instead of a block.** The note does not know the blocks of the notebook. In Typst, its first line has to be `#import "../notebook.typ": *`; *New Note…* writes it. In LaTeX, `main.tex` needs `\usepackage{notebook}` and the line for the note.
- **Tab writes spaces instead of a fraction.** `ff` works only in a formula, and not right behind a letter: type a space before it. Codes for blocks, such as `def`, have to be alone on their line.
- **Tab writes another word.** The menu with suggestions was open, and Tab took the first one. Undo brings your letters back; Escape closes the menu. A single letter in a place to fill in stays as it is.
- **"Save the document first, so that it can find the files" when you paste a picture.** The document has no file yet. Notes from *New Note…* have one.
- **Ctrl+V pastes text instead of the picture.** The clipboard has text too, and text goes first. Copy the picture itself, or save it as a file and drag it into the note.
- **The LaTeX preview does not change.** It is built when you save: press Ctrl+S.
