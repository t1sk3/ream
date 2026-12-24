# Code and algorithms

At the end you have two numbered blocks in your document: a piece of Python with line numbers and two marked lines, and an algorithm in steps, with keywords in bold and formulas, that you can refer to as "Listing 1" and "Algorithm 1". You write no `listings` or `algorithmic` code; Ream writes it, in Typst or LaTeX, into a file of its own.

You need a document that is open in Ream; [your first document](first-document.md) will do. The [user guide](../guide.md#code-and-algorithms) lists every option.

## 1. A piece of code

1. Put the caret where the code goes, and choose *Insert → Code or Algorithm…*. If you selected code in the document first, it is already in the window.
2. *Code* is chosen above. Click the language of the code: *Python*.
3. Paste or type the code into the large field:

   ```python
   def squares(n):
       # The squares of 0 to n - 1
       return [i * i for i in range(n)]

   print(squares(4))
   ```

4. *Line numbers* is on. Type `2-3` under *Marked lines*: lines 2 and 3 get a yellow background. *First line* gives the number of the first line, if the code continues something shown before.
5. Type the *Caption* "Squares in Python" and the *Label* `lst:squares`.
6. The preview shows the listing, and the code beside it is what Ream writes. Click *Insert* (Ctrl+Enter).

Ream writes the listing to `created/listings/squares.typ` or `.tex` and includes it at the caret. Refer to it with `@lst:squares` in Typst or `\ref{lst:squares}` in LaTeX.

## 2. An algorithm

1. *Insert → Code or Algorithm…*, and click *Algorithm*.
2. Type the steps, one on each line. Spaces or tabs in front of a step indent it, as far as you indent it:

   ```text
   m = $-oo$
   for each $x$ in $A$ do
     if $x > m$ then
       m = x
     end if
   end for
   return m
   ```

   In LaTeX, write the first formula as `$-\infty$`: formulas between dollars are written as the document's language writes them, and stay as they are.
3. The words if, then, else, elif, for, each, all, do, while, repeat, until, return, function, procedure, end, break, continue and input become bold.
4. Type `4` under *Marked lines*, the *Caption* "Find the largest" and the *Label* `alg:largest`, and click *Insert*.

## Typst and LaTeX differ here

- **LaTeX** uses the package `listings` for code, with `xcolor` for the colours and the marked lines, and `algorithm` and `algpseudocode` for algorithms. Ream adds them to the preamble. Captions of both are above the block.
- **Typst** needs no package: code is a raw block, which Typst colours itself, and an algorithm is a numbered figure of the kind "algorithm". Captions are above the block too.
- `listings` colours Python, R, MATLAB, C, C++, Java, SQL, Shell, HTML, LaTeX and Haskell. For Stata, Julia, JavaScript and Rust it shows the code without colours, and the window says so; Typst colours them all.
- With pdfLaTeX, `listings` cannot show every letter in code. Ream writes common accented letters, such as é, ö and ç, so that it can; for others, such as Greek or Chinese, the window says that XeLaTeX or LuaLaTeX may show them.

## Changing it later

Put the caret on the line that includes it and click *Edit listing…* in the status bar, or right-click that line, or the file in the file list, and choose *Edit listing…*. The same window opens, and *Save* writes it again. If you changed the file by hand in the meantime, Ream says so before it writes over it.

## When it does not work

- **LaTeX: "Undefined control sequence" at `\begin{lstlisting}` or `\State`.** The package is missing from the preamble, for example because the main file was not found. Add `\usepackage{listings}`, `\usepackage{xcolor}`, or `\usepackage{algorithm}` and `\usepackage{algpseudocode}`.
- **A formula in an algorithm does not build.** Formulas are written as the document's language writes them: `$x <- 1$` in Typst is `$x \gets 1$` in LaTeX.
- **The wrong lines are marked.** *Marked lines* counts the numbers as shown, so with *First line* 10 the first line is 10.
