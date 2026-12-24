// The language decides on hyphenation and words such as "Chapter".
#set text(lang: "@LANG@", region: "@REGION@", size: 11pt)
#set par(justify: true)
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

// Paper, margins, spacing, page numbers and the title page are in
// created/page.typ: change them with Document → Page Design….
#import "created/page.typ": page-design, title-page
#show: page-design
#title-page()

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
