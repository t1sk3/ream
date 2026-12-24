#set page(paper: "a4", margin: 2cm)

// Typst cannot read the .tex table that esttab writes: this one reads the
// CSV file that esttab writes with the plain option.
#let results = csv("tables/results.csv")

@tab:wages shows the two models, and @fig:wages the data.

#figure(
  table(
    columns: 3,
    align: (left, right, right),
    stroke: none,
    table.hline(),
    table.header(..results.first()),
    table.hline(stroke: 0.5pt),
    ..results.slice(1).flatten(),
    table.hline(),
  ),
  caption: [Log hourly wage and education],
) <tab:wages>

#figure(
  image("figures/plot.pdf", width: 60%),
  caption: [Education and wages],
) <fig:wages>
