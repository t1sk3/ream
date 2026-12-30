# Your first document

At the end you have a one-page document with a title, a heading, a list and a formula, and a PDF of it to send to someone. It takes about ten minutes, and you need no experience with Typst or LaTeX.

**Typst or LaTeX?** Both make documents from text with a few commands in it. Typst is newer, simpler, and built into Ream: the page follows your typing at once and nothing needs installing. LaTeX is what most universities and journals know, and has a package for everything; it needs a LaTeX on your computer, which Ream can download. If nobody asks you for LaTeX, start with Typst.

The finished examples are in [examples/first-document](examples/first-document): `main.typ` and `main.tex`.

## In Typst

1. Start Ream. On the start page, click *New document*. (If you chose LaTeX for new documents in the settings, click *Or in Typst* instead, or use *File → New Typst Document*.) A document made from the start page begins with two lines of welcome, `= Welcome to Ream` and a formula; select them and delete them, but keep the first line, `#set page(…)`, which sets the paper and the margins.
2. Type a heading. In Typst, a line that starts with `=` is a heading:

   ```typst
   = Why the sky is blue
   ```

   The preview on the right shows it as soon as you stop typing.
3. Leave an empty line and type a paragraph. An empty line starts a new paragraph. Put a word between stars for bold and between underscores for italic: `*blue*`, `_sixteen times_`. Ctrl+B and Ctrl+I do the same for selected text.
4. Add a smaller heading with `==`, an empty line, and a list. Each item starts with `- ` on a line of its own. You only type the first one: Enter begins the next item with `- `. After the last item, press Enter twice to end the list. It looks like this:

   ```typst
   == What scatters it

   - molecules of nitrogen and oxygen
   - tiny drops of water and dust
   ```

5. Add a formula. Between dollar signs it goes in the line, `$lambda$`; with a space after the first sign and before the last, it gets a line of its own:

   ```typst
   $ I prop 1 / lambda^4 $
   ```

   Not sure how to write a symbol? *Insert → Symbol or Formula…* (Ctrl+Shift+Y) lets you search for it by name, and *Insert → Equation…* (Ctrl+Shift+E) builds a formula with buttons; see [plots and equations](plots-and-equations.md).
6. Save with Ctrl+S, choose a folder, such as a new folder `Sky` in your documents, and a name, such as `main.typ`.
7. Make the PDF: *File → Export PDF…* (Ctrl+E), and choose where it goes. That file is what you send.

![Ream with the finished Typst example: the text on the left, the page on the right](../images/first-document-typst.png)

Made a typo in a command? The text is underlined in red and the problem is listed below the text; click it to go there. The preview keeps the last page that worked until you fix it.

## In LaTeX

LaTeX needs a LaTeX distribution. If your computer has none, Ream offers *Get LaTeX…* in the status bar when you open a LaTeX document: that downloads Tectonic, a small LaTeX that fetches what a document needs while it builds, so the first build needs the internet and takes a minute. [Getting LaTeX to build](latex.md) explains the other choices.

1. *File → New LaTeX Document*, or *Or in LaTeX* on the start page. You get a short document that is ready to build: a title, the date, a first section, and the caret below it.
2. Look at the top part, before `\begin{document}`. It is the *preamble*: `\documentclass` chooses the kind of document, and each `\usepackage` adds something, such as `amsmath` for formulas. Change `\title{Untitled}` to your title and `\author{…}` to your name. Everything you write goes between `\begin{document}` and `\end{document}`.
3. At the caret, under `\section{Introduction}`, type a paragraph. As in Typst, an empty line starts a new one. Bold is `\textbf{blue}`, italic is `\emph{sixteen times}`; Ctrl+B and Ctrl+I write them for selected text.
4. Add a smaller heading, `\subsection{What scatters it}`, an empty line, and a list. Type `\begin{itemize}` and press Enter: Ream writes the first `\item` and the `\end{itemize}`. Type the first item, and press Enter for the next `\item`. After the last item, press Enter twice: that ends the list, and the caret goes below it. It looks like this:

   ```latex
   \subsection{What scatters it}

   \begin{itemize}
     \item molecules of nitrogen and oxygen
     \item tiny drops of water and dust
   \end{itemize}
   ```

5. Add a formula: `$\lambda$` in the line, or on a line of its own:

   ```latex
   \[
     I \propto \frac{1}{\lambda^4}
   \]
   ```

6. Save with Ctrl+S, in a new folder of its own, as `main.tex`. LaTeX builds when you save: the preview shows the page after a few seconds. Before the first save it also builds whenever you stop typing for a moment.
7. *File → Export PDF…* (Ctrl+E) saves the PDF where you choose.

![Ream with the finished LaTeX example, built: the text on the left, the page on the right](../images/first-document-latex.png)

Each change in LaTeX shows after the next save. If the build fails, the problems are listed below the text with their line; *View → LaTeX Log* shows everything LaTeX said.

## What next

- A longer piece of work, with chapters in separate files: [writing a thesis](thesis.md).
- Tables, diagrams, plots and figures without writing their code: see the other [how-to guides](README.md).
- Every part of the window and all shortcuts: the [user guide](../guide.md).

## When it does not work

- **The preview stays empty in Typst.** Look below the text for a problem. A `#` starts a command in Typst; write `\#` for the sign itself. The same goes for `$`, `*`, `_` and `@`.
- **The preview stays empty in LaTeX.** Did you save? Is there *Get LaTeX…* in the status bar? Then Ream has no LaTeX yet: click it. Otherwise read the first problem listed below the text; a missing `}` or `\end{…}` is the usual cause.
- **"File `something.sty` not found".** A package is missing. See [getting LaTeX to build](latex.md#common-problems).
- **Export PDF… is greyed out.** There is no preview yet: fix the first problem, or save a LaTeX document first.
- **The signs `%`, `&`, `$`, `#`, `_`, `{` and `}` disappear or cause errors in LaTeX.** They are commands there. Write `\%`, `\&`, `\$`, `\#`, `\_`, `\{` and `\}`.
