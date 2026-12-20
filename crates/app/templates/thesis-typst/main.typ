#let title = "The Title of Your Thesis"
#let author = "@AUTHOR@"

#set document(title: title, author: author)
// The language decides on hyphenation and words such as "Chapter".
#set text(lang: "@LANG@", region: "@REGION@", size: 11pt)
#set page(paper: "a4", margin: (left: 3cm, rest: 2.5cm))
#set par(justify: true, leading: 0.8em)
#set math.equation(numbering: "(1)")
#show figure.where(kind: table): set figure.caption(position: top)

// Chapters start on a page of their own.
#set heading(numbering: "1.1", supplement: [Section])
#show heading.where(level: 1): set heading(supplement: [Chapter])
#show heading.where(level: 1): it => {
  pagebreak(weak: true)
  v(2cm)
  text(20pt, it)
  v(1cm)
}

#page(align(center)[
  #v(3cm)
  #text(24pt, strong(title))
  #v(2cm)
  #text(14pt, author)
  #v(1fr)
  A thesis submitted for the degree of \
  Master of Science

  #v(1cm)
  Supervisor: Name of Your Supervisor

  #v(1cm)
  Name of Your University \
  #datetime.today().display("[day padding:none] [month repr:long] [year]")
])

#set page(numbering: "i")
#counter(page).update(1)

#heading(numbering: none)[Abstract]

Summarise the whole thesis on one page: the question, the method, the results
and what they mean.

#outline()

#pagebreak(weak: true)
#set page(numbering: "1")
#counter(page).update(1)

#include "chapters/introduction.typ"
#include "chapters/background.typ"
#include "chapters/method.typ"
#include "chapters/results.typ"
#include "chapters/conclusion.typ"

#bibliography("references.bib")

#set heading(numbering: "A.1")
#show heading.where(level: 1): set heading(supplement: [Appendix])
#counter(heading).update(0)

#include "chapters/appendix.typ"
