#let title = "The Title of Your Talk"
#let author = "@AUTHOR@"
#let accent = rgb("#1f4e79")

#set document(title: title, author: author)
#set text(lang: "@LANG@", region: "@REGION@", size: 22pt)
#set page(
  paper: "presentation-16-9",
  margin: (x: 2cm, top: 2cm, bottom: 1.6cm),
  footer: context align(right, text(12pt, gray, counter(page).display())),
)
#set list(spacing: 1em)

// Every heading starts a slide.
#show heading.where(level: 1): it => {
  pagebreak(weak: true)
  block(below: 1.2em, text(30pt, accent, it.body))
}

#page(footer: none, align(center + horizon)[
  #text(38pt, accent, strong(title))

  #author

  #text(18pt, datetime.today().display("[day padding:none] [month repr:long] [year]"))
])

= One message for each slide

- Say it in the title.
- Support it with a few short points.
- Leave out what you will say anyway.

= Two things side by side

#grid(
  columns: (1fr, 1fr),
  gutter: 1cm,
  align: horizon,
  [
    A short explanation goes here, next to the formula or picture that it is
    about.
  ],
  $ macron(x) = 1 / n sum_(i=1)^n x_i $,
)

= What to remember

#block(fill: accent.lighten(88%), inset: 1em, radius: 6pt, width: 100%)[
  *The main point* \
  End with the one thing that everybody should take home.
]
