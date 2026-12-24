# Examples for the Stata and Excel guide

These files belong to [Stata and Excel](../../stata-and-excel.md). They were made by hand for the guide, in the form that Stata and Excel write; **none of them is output from Stata or Excel**, and all numbers are made up.

| File | What it stands for |
| --- | --- |
| `tables/results.tex` | What `esttab m1 m2 using "tables/results.tex", booktabs replace` writes: a `tabular`, not yet a whole table. |
| `tables/results.csv` | What `esttab m1 m2 using "tables/results.csv", plain mtitles("Model 1" "Model 2") replace` writes: each cell between double quotes, with the t statistics on the row below each number. |
| `tables/results-for-excel.csv` | What `esttab … using "tables/results.csv", replace` writes without `plain`: each cell as `="…"`, so that Excel keeps it as text. Ream shows those signs as they are. |
| `figures/plot.pdf` | A graph, as `graph export "figures/plot.pdf", replace` writes one. This one is drawn with pgfplots. |
| `data/survey.csv` | A sheet saved from Excel as CSV with English settings: commas and decimal points. |
| `data/survey-semicolons.csv` | The same sheet saved as *CSV UTF-8* with Belgian or other settings that write a decimal comma: semicolons between the cells, and a mark at the start that says it is UTF-8. |
| `main.tex`, `main.typ` | A document that uses the table and the graph, in LaTeX and in Typst. |
