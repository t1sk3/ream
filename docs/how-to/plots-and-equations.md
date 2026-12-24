# Plots and equations

At the end you have a plot of a formula and of measurements from a CSV file in one figure, and a numbered equation with a matrix and a derivation whose steps line up at the equals signs. You write neither pgfplots nor Typst plotting code; for the equation you click, and see the code Ream writes as you go.

You need a document that is open in Ream; [your first document](first-document.md) will do. The example data is [examples/plots/measurements.csv](examples/plots/measurements.csv); the finished equation is in [examples/equations](examples/equations), in Typst and LaTeX. The [user guide](../guide.md#plots) lists every option.

## 1. Plot a formula

1. Put the caret where the plot goes, and choose *Insert → Plot…*. It starts with the formula `x^2`, drawn below.
2. Replace it with `2x` and set the range: *x from* `0` *to* `6`.
3. Click *Add formula* and type `x^2/3`. Enter in a formula also goes to the next one, and adds one after the last.
4. Give each a *Name in the legend*: "Expected" and "Slower".

Formulas know `x`, `pi`, `e`, `+ - * / ^`, brackets, and `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `exp`, `ln`, `log` (base 10), `sqrt` and `abs`. Angles are in radians. `2x` means `2*x`.

## 2. Plot a CSV file

1. Copy [measurements.csv](examples/plots/measurements.csv) into your project folder, for example into `data`. Keep data inside the project: Typst cannot read files outside it. A file you choose from outside is copied into the folder `data` of the project when you save the plot.
2. In the same window, click *Add data from a file…* and choose it. Ream plots the first two columns: *Time (s)* against *Speed (m/s)*. The buttons below the series choose other columns; their names come from the first row of the file.
3. Choose how it is drawn: *Line*, *Points*, *Line and points*, *Bars* or *Histogram*. Take *Points*, and name it "Measured".
4. Fill in the *Title*, "Speed over time", the *x axis*, "Time (s)", and the *y axis*, "Speed (m/s)". They may contain a formula between dollar signs, as in `$v$ (m/s)`.
5. *More options* adds error bars: choose *Error* under *errors:*. It also has logarithmic axes, the range of each axis, the size of the plot in centimetres, and a colour, mark and line style per series.
6. Type a *Caption* and a *Label*, such as `fig:speed`, and click *Insert* (Ctrl+Enter).

Ream writes the plot to `created/plots/speed.typ` or `.tex`. LaTeX draws it with pgfplots, Typst with the package Lilaq, which Typst downloads the first time. The data file is read each time the document compiles, so when the file changes, the plot follows, also without Ream. To change the plot, click *Edit plot…* in the status bar while the caret is on its line, or right-click the line or its file.

## 3. An equation with a matrix

1. Put the caret in a paragraph, and choose *Insert → Equation…* (Ctrl+Shift+E). The field at the top holds the formula in the document's own language; the preview shows it as it will look.
2. Type `R = `. Then, next to *Matrix*, set the size to 2 × 2 and click *Put in*. Ream puts in an empty matrix, with a place for each entry.
3. Type `cos theta` (Typst) or `\cos\theta` (LaTeX), and press Tab to go to the next place. Fill in all four: cos θ, −sin θ, sin θ, cos θ. The buttons under *Greek* put in θ for you if you prefer clicking.
4. Choose *Numbered*, and type the label `eq:rotation`.
5. *Insert*. The equation goes in at the caret, with its number and label. Ream adds `amsmath` to a LaTeX preamble if the matrix needs it.

What Ream writes, in Typst:

```typst
#math.equation(block: true, numbering: "(1)", $ R = mat(cos theta, -sin theta; sin theta, cos theta) $) <eq:rotation>
```

and in LaTeX:

```latex
\begin{equation}
  R = \begin{pmatrix} \cos\theta & -\sin\theta \\ \sin\theta & \cos\theta \end{pmatrix}
  \label{eq:rotation}
\end{equation}
```

In Typst, if the document already numbers its equations, as the thesis template does, Ream writes just `$ … $ <eq:rotation>`.

## 4. Steps lined up at the equals sign

1. *Insert → Equation…* again, and click *Steps lined up at =*. Ream puts in two lines whose `=` line up, with places to fill in, and Tab goes from one to the next.
2. Fill them in, for example `(a + b)^2`, `(a + b)(a + b)` and `a^2 + 2 a b + b^2`. For a third step, copy the last line and change it.
3. Choose *On its own line*, and *Insert*.

In Typst the `&` before each `=` lines them up and `\` ends a line; in LaTeX Ream uses the `aligned` environment of `amsmath`. [examples/equations](examples/equations) has a longer example.

To change an equation that is already there, put the caret in it and click *Edit equation…* in the status bar, or right-click it. It opens with its place and label, and *Insert* puts it back where it was.

## When it does not work

- **The plot of the file is empty in Typst.** Is the file inside the project folder? Typst reads only files there.
- **A formula shows nothing.** It is not a formula Ream knows, or not defined over the whole range, such as `ln(x)` from 0. Start the range a bit above 0.
- **The Typst preview of a plot stays empty the first time.** Typst downloads Lilaq, which needs the internet once.
- **LaTeX says "Undefined control sequence" in an equation.** You used Typst words, such as `theta`, in a LaTeX document; write `\theta` there.
