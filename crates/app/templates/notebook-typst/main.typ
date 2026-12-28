// The language decides on hyphenation and words such as "Section".
#set text(lang: "@LANG@", region: "@REGION@", size: 11pt)
#set par(justify: true)
#show figure.where(kind: table): set figure.caption(position: top)

// Courses start on a page of their own.
#set heading(numbering: "1.1")
#show heading.where(level: 1): it => {
  pagebreak(weak: true)
  text(20pt, it)
  v(0.5cm)
}

// Paper, margins, spacing, page numbers and the title page are in
// created/page.typ: change them with Document → Page Design….
#import "created/page.typ": page-design, title-page
#show: page-design
#title-page()

#outline(depth: 2)

// Each course has a heading here and a folder with its notes. A new note gets
// a line below the other notes of its course. The blocks for definitions,
// questions and so on are in notebook.typ.

= Linear Algebra

#include "linear-algebra/2026-09-07-vector-spaces.typ"
#include "linear-algebra/2026-09-14-linear-maps.typ"

= Mechanics

#include "mechanics/2026-09-08-motion.typ"
