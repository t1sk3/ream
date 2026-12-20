#let title = "The Title of Your Paper"
#let author = "@AUTHOR@"

#set document(title: title, author: author)
// The language decides on hyphenation and words such as "Figure".
#set text(lang: "@LANG@", region: "@REGION@", size: 11pt)
#set page(paper: "a4", margin: 2.5cm, numbering: "1")
#set par(justify: true)
#set heading(numbering: "1.1")
#set math.equation(numbering: "(1)")
#show figure.where(kind: table): set figure.caption(position: top)

#align(center)[
  #text(17pt, strong(title))

  #author

  #datetime.today().display("[day padding:none] [month repr:long] [year]")
]

#align(center, box(width: 85%)[
  *Abstract* \
  #align(left)[
    Say in a few sentences what you asked, how you looked for an answer, and
    what you found.
  ]
])

= Introduction <sec:introduction>

Tell the reader what the problem is and why it matters. Sources are in
`references.bib`, and you cite them like this @knuth1984.

= Method <sec:method>

Formulas can stand in the text, such as $a^2 + b^2 = c^2$, or on their own:

$ macron(x) = 1 / n sum_(i=1)^n x_i $ <eq:mean>

= Results <sec:results>

@tab:results shows the means that follow from @eq:mean.

#figure(
  caption: [An example of a table.],
  table(
    columns: 2,
    align: (left, right),
    stroke: none,
    table.hline(),
    table.header([Group], [Mean]),
    table.hline(stroke: 0.5pt),
    [First], [4.2],
    [Second], [5.1],
    table.hline(),
  ),
) <tab:results>

= Conclusion <sec:conclusion>

Answer the question from @sec:introduction.

#bibliography("references.bib")
