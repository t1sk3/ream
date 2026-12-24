# Tables

At the end you have three tables in your document: a small one typed by hand, one that comes from a CSV file and follows it when the file changes, and one with merged cells, numbers lined up at their decimal point, and a note under it. You write no table code yourself; Ream writes it, in Typst or LaTeX, into a file of its own.

You need a document that is open in Ream; [your first document](first-document.md) will do. The example data is [examples/tables/results.csv](examples/tables/results.csv). The [user guide](../guide.md#tables) describes every button.

## 1. A simple table

1. Put the caret where the table goes, and choose *Insert → Table…* (Ctrl+Shift+T). A grid opens, with a preview of the table below it.
2. Type in the first cell, then press Tab for the next one. Enter goes down a column, as in a spreadsheet; past the last row, a new row comes. Type this:

   | Fruit | Price |
   | --- | --- |
   | Apples | 2.50 |
   | Pears | 3.10 |

3. The first row is the header; the button *1 header row* changes that (click it for 2, and again for none).
4. Above each column is its alignment, *Left* at first. Click the one above *Price* until it says *Right*.
5. Below the grid, type a *Caption*, "Prices at the market", and a *Label*, `tab:prices`, to refer to it.
6. Click *Insert*, or press Ctrl+Enter.

Ream writes the table to `created/tables/prices.typ` or `.tex`, named after the label, and puts one line at the caret that includes it. In LaTeX it adds `\usepackage{booktabs}` to the preamble of the main file if it is not there; the status bar says so, and Ctrl+Z takes it back. Refer to the table with `@tab:prices` (Typst) or `\ref{tab:prices}` (LaTeX), or with *Insert → Reference…*.

**To change it later**, put the caret on the line that includes it and click *Edit table…* in the status bar, or right-click that line, or the file in the file list, and choose *Edit table…*. The same window opens with your table, and *Save* writes it again.

## 2. A table from a CSV file, linked

A CSV file is a table as plain text, which every spreadsheet program can save. Ream can link a table to one: the table follows when the file changes.

1. Copy [results.csv](examples/tables/results.csv) into your project folder, for example into a folder `data`. Keep linked files inside the project: Typst cannot read files outside it. A file you choose from outside is copied into the folder `data` of the project when you save the table, and the table then follows the copy.
2. *Insert → Table…*, then *Import CSV or spreadsheet…*, and choose the file. The grid fills with its cells, and a button *Linked to results.csv* shows that it is linked. Linked cells cannot be typed in.
3. Give it a caption, "Results of the three methods", and the label `tab:results`, and *Insert*.
4. Now change the file in another program, for example open it in a text editor and change `0.84` to `0.86`, and save it. The table in Ream's preview follows.

How it follows differs:

- **Typst** reads the CSV file itself every time it compiles. The table follows even when you build the document without Ream.
- **LaTeX** cannot read CSV files without extra packages, so Ream writes the cells into the table's `.tex` file and writes it again whenever the CSV file changes, while the project is open in Ream. If you change the CSV file while Ream is closed, open *Edit table…* once and *Save*.

To stop following the file, click *Linked to results.csv*: the cells stay, and you can type in them again.

Cells you copy in a spreadsheet can also be pasted into a cell of the grid; they fill the table from there. A pasted table is not linked. [Stata and Excel](stata-and-excel.md) has more on tables that come from other programs, including files with semicolons and decimal commas.

## 3. Merged cells, numbers at the point, and notes

Start a new table with *Insert → Table…* and type this, leaving the second cell of the first row empty:

| Group | Results | | Comment |
| --- | --- | --- | --- |
| A | 1.5 | 12.25 | first try |
| B | 100.125 | 0.5 | |

1. Click *More options* at the bottom. The rest of the options and the code appear.
2. **Merge cells.** Click the cell *Results*, then *Merge right* in the row *Cell with the caret:*. *Results* now spans two columns. *Merge down* does the same downwards, and *Split* undoes it. The colours in the same row colour the cell.
3. **Numbers at their decimal point.** Click the alignment above the second column until it says *At the point*, and the same for the third. 1.5, 12.25 and 100.125 now line up at their point.
4. **Lines.** Choose *Lines above and below*, as in most journals, *Lines around every cell*, or *No lines*.
5. **A fixed width.** Under the *Comment* column, type a *Width, cm*, such as 3. Longer text then wraps inside it.
6. **Notes.** Type in *Notes*: "Source: two tries in the lab." It goes under the table, in smaller letters.
7. *Over several pages* lets a long table go on over the next page, with the header repeated there.
8. *Insert*.

The code beside the preview shows what Ream writes. In LaTeX, merged cells use the packages `multirow` (down), numbers at the point use `siunitx`, and colours `xcolor`; Ream adds what is needed to the preamble.

## Typst and LaTeX differ here

- **Typst cannot line numbers up at their point.** Ream says so above the code, and puts them on the right instead.
- **A linked table in Typst cannot have merged or coloured cells**, because Typst reads the cells from the file. Ream says so too. In LaTeX it can.
- **Numbers at the point in LaTeX are read by `siunitx`.** It prints a decimal comma as a point (`0,05` becomes 0.05), and a number with a separator for thousands, such as `1.234,5` or `1,234.5`, stops the build with "Invalid number". Use *Right* for such columns.

## When it does not work

- **"Cells read from a file cannot be merged or coloured in Typst".** Unlink the table, or keep it simple.
- **The linked table does not follow in LaTeX.** Ream only writes it again while the project is open. Is the CSV file inside the project folder? Changes to files outside it are not noticed.
- **The table was changed by hand.** If you edited the table's own file, Ream says so before it writes it again, and only replaces your changes if you *Save* once more.
- **Strange signs, such as `="0.05"`, in the cells.** The CSV file was written for Excel by Stata's `esttab`. See [Stata and Excel](stata-and-excel.md).
- **The whole row is in one cell.** Ream reads commas, semicolons and tabs between cells, and finds which from the first line. A file with another separator, or none in its first line, needs to be saved again.
