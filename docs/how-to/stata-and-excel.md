# Tables and graphs from Stata and Excel

At the end your document shows a regression table and a graph made in Stata, or a table from an Excel sheet, and both follow by themselves when you run Stata again or save the sheet again. This works in LaTeX and in Typst, in different ways.

**Not tried with a real Stata or Excel yet.** The commands below come from Stata's and estout's own documentation, and the example files were made by hand in the form that those programs write. Ream was tested with those files. If something works differently for you, please [tell us](https://github.com/t1sk3/ream/issues).

The example files are in [examples/stata-and-excel](examples/stata-and-excel); its README says what each one stands for.

## How the files stay up to date

Keep the files that Stata or Excel write **inside the project folder**, for example in `tables` and `figures`. Ream notices when another program writes or replaces a file there, also one that is not open in Ream, and builds the document again: a LaTeX document too, without saving. Files outside the project folder are not watched, and Typst cannot read them at all. A table or plot made from such a file gets a copy of it in the folder `data` of the project, which then no longer follows what Stata or Excel write.

## Stata, for LaTeX

### A regression table

`esttab` is part of `estout`, a package that Stata users wrote. Install it once in Stata:

```stata
ssc install estout
```

After the regressions, store them and write the table into the project:

```stata
eststo m1: regress lwage educ
eststo m2: regress lwage educ exper
esttab m1 m2 using "tables/results.tex", booktabs replace
```

`booktabs` makes the lines of the `booktabs` package; `replace` lets Stata write the file again next time. Leave out the `fragment` option: without it, the file is a whole `tabular`, which you can include as it is. It is not yet a floating table with a caption, so put it in one in your document:

1. In the preamble of the main file, load the package:

   ```latex
   \usepackage{booktabs}
   ```

2. Where the table goes:

   ```latex
   \begin{table}[ht]
     \centering
     \caption{Log hourly wage and education}
     \label{tab:wages}
     \input{tables/results.tex}
   \end{table}
   ```

   `\input` goes inside the `table`, but outside any `tabular`: the file brings its own.

3. Refer to it with `\ref{tab:wages}`, or *Insert → Reference…*.

Every time Stata writes `results.tex` again, Ream builds the document again.

Newer versions of Stata can also make tables with the `collect` commands and write them with `collect export`. Stata's manual gives `collect export table1.tex, tableonly` for only the table, without a whole LaTeX document around it. This guide has not tried it; check what the file contains before you `\input` it.

### A graph

```stata
graph export "figures/plot.pdf", replace
```

In the document:

```latex
\begin{figure}[ht]
  \centering
  \includegraphics[width=0.6\linewidth]{figures/plot.pdf}
  \caption{Education and wages}
  \label{fig:wages}
\end{figure}
```

This needs `\usepackage{graphicx}`, which new LaTeX documents in Ream have. PDF keeps the graph sharp at any size. Ream builds again when Stata replaces the PDF.

![Ream with the LaTeX example: a table as esttab writes it, and a graph](../images/stata-table-and-graph-latex.png)

## Stata, for Typst

Typst cannot read the `.tex` file that `esttab` writes. Use a CSV file for the table, and the graph as a picture.

### A regression table, as CSV

```stata
esttab m1 m2 using "tables/results.csv", plain mtitles("Model 1" "Model 2") replace
```

Use `plain`. Without it, `esttab` writes every cell as `="0.0812***"`, a trick that keeps Excel from changing the numbers; Ream and Typst show those signs as they are. With `plain`, each cell is only between double quotes, which every program reads. `plain` also leaves out the stars, the parentheses and the numbers of the models, and shows numbers with Stata's general format; the estout documentation says how to switch any of these on again, for example `plain star`. `mtitles(…)` gives the columns a heading.

Then, in Ream:

1. Put the caret where the table goes, and *Insert → Table…*.
2. *Import CSV or spreadsheet…*, and choose `tables/results.csv`. The table is linked to the file: *Linked to results.csv*.
3. Type a caption and a label, such as `tab:wages`, and *Insert*.

Typst reads the CSV file every time it compiles, so the table follows each new run of Stata. See [tables](tables.md) for the options, and what a linked table can and cannot do.

### A graph

Export it as before, as PDF, PNG or SVG:

```stata
graph export "figures/plot.pdf", replace
```

and show it with *Insert → Figure…*, or with a line of code:

```typst
#figure(
  image("figures/plot.pdf", width: 60%),
  caption: [Education and wages],
) <fig:wages>
```

## Excel and LibreOffice, for LaTeX and Typst

There are three ways to get a sheet into a table:

- **From the spreadsheet itself**, since Ream 0.9: *Insert → Table…*, *Import CSV or spreadsheet…*, and choose the `.xlsx`, `.xlsm`, `.xlsb`, `.xls` or `.ods` file. See below.
- **Through a CSV file**: save the sheet as CSV in Excel, then *Import CSV or spreadsheet…* and choose that file. The table follows the CSV file, as above. In Typst it reads the file itself; in LaTeX Ream writes the cells into the table's file again whenever the CSV changes, while the project is open in Ream. A change in Excel only reaches Ream when you save the CSV again.
- **Pasted**: select the cells in Excel, copy them, and paste them into the first cell of *Insert → Table…*. This is quick, but the table does not follow later changes in Excel.

### Straight from the spreadsheet

Try it with [survey.xlsx](examples/stata-and-excel/data/survey.xlsx) or [survey.ods](examples/stata-and-excel/data/survey.ods), copied into your project.

1. *Insert → Table…*, *Import CSV or spreadsheet…*, and choose the file. The grid fills with the first sheet, and a row above it shows the sheets: click *Results* or *Notes* to choose another.
2. Under *Cells*, type a range such as `A1:D3` to take only those cells; left empty, the table has every cell that has something.
3. *Decimal comma* or *Decimal point* says how numbers are written in the table. It starts as Ream's language writes them: a comma in Dutch.
4. *Save*. Ream writes the cells to a CSV file in the folder `data` of the project, such as `data/survey-Results.csv`, and the table reads that file, as a linked CSV table does.

**When you save the spreadsheet again in Excel or LibreOffice, Ream writes the CSV file again, and the table follows**, in Typst and in LaTeX, while the project is open in Ream. While Excel is still saving or has the file locked, Ream tries again a few times. Keep the spreadsheet inside the project folder: Ream does not notice changes to one outside it.

What it takes over, and what not:

- **Values only.** A formula shows the value that Excel or LibreOffice saved last; Ream calculates nothing. A date is written as `2026-03-01`, a time as `18:00`.
- **Not taken over**: number formats (12% becomes `0.12`, and a number shows up to 15 digits), merged cells, colours, borders and fonts. Set alignment, lines and merged cells in the table creator instead.
- **Ream never writes to the spreadsheet.** Files larger than 50 MB, or larger than 400 MB once unpacked, are not read, as spreadsheets can come from others.
- A table from a spreadsheet keeps working without Ream: the CSV file is in the project, and Typst and LaTeX only read that. The spreadsheet and the CSV file can differ until Ream is open again.

### Save it as CSV UTF-8

In Excel, *File → Save As*, and choose **CSV UTF-8** as the type. Plain *CSV* on Windows writes letters such as é in an older encoding, Windows-1252. Ream reads such a file right, and the table creator says "… is not UTF-8, so Ream read it as Windows-1252. Typst can only read UTF-8." with a button *Convert to UTF-8*, which writes the file again as UTF-8. Typst refuses the file until then ("file is not valid UTF-8"), and again each time Excel saves it as plain *CSV*.

### Regional settings: semicolons and decimal commas

With Belgian, Dutch, German, French and many other regional settings, Excel writes a decimal comma, `0,62`, and therefore separates the cells with semicolons. What Ream does with such a file, tested with [survey-semicolons.csv](examples/stata-and-excel/data/survey-semicolons.csv):

- **Import**: Ream sees from the first line that the cells are separated by semicolons, and reads them so. The mark at the start of a *CSV UTF-8* file is not part of the first cell.
- **Typst**: the linked table tells Typst about the semicolons, and the numbers are shown as they are in the file: `0,62`.
- **LaTeX**: the numbers are shown as they are, with *Left*, *Centred* or *Right*. With *At the point*, the package `siunitx` lines them up and keeps the decimal comma, `0,62`. Ream sees from the numbers of each column which sign is the decimal one: in `1.234,5` the comma, in `1,234.5` the point; the other sign, between thousands, is left out, so `1.234,5` becomes `1234,5`. A column with only `1,234` and the like is read as decimal commas.

Tables that were linked to a file with semicolons before this version of Ream need one *Edit table…* and *Save*, or a change of the CSV file, before Typst reads them right.

## When it does not work

- **The table does not change after Stata or Excel ran.** Is the file inside the project folder? Did Excel save the CSV, not only the `.xlsx`? For a linked table in LaTeX, Ream must be open with the project when the file changes; otherwise open *Edit table…* once and *Save*.
- **LaTeX: "Undefined control sequence" at `\toprule`.** Add `\usepackage{booktabs}` to the preamble.
- **LaTeX: "Misplaced alignment tab character &".** The file was written with `fragment`, so it has rows but no `tabular` around them. Write it again without `fragment`, and put `\input` directly in the `table` environment.
- **Cells look like `="0.05"`.** The CSV was written by `esttab` without `plain`. Run it again with `plain`.
- **Typst says "file is not valid UTF-8".** Click *Convert to UTF-8* in *Edit table…*, or save the sheet again as *CSV UTF-8*.
- **"Invalid number" in LaTeX.** A column with *At the point* has a number that `siunitx` cannot read, such as `1.234.567,5` with a point between each three digits and a comma: Ream reads only the last sign of each number. Use *Right* for that column.
