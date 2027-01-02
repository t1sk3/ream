// The blocks for notes. Every note starts with
//
//   #import "../notebook.typ": *
//
// and then writes them with or without a title:
//
//   #definition[A set is …]
//   #theorem[Pythagoras][In a right triangle, …]
//
// Change the words and colours here, for the whole notebook at once.

#let note-block(word, color, ..parts) = {
  let parts = parts.pos()
  assert(
    parts.len() in (1, 2),
    message: "write [text] or [title][text] after the name of the block",
  )
  let tint = std.color.mix((color, 7%), (white, 93%), space: rgb)
  block(width: 100%, fill: tint, stroke: (left: 2.5pt + color), inset: 8pt)[
    #block(sticky: true, below: 0.65em, text(fill: color, strong({
      word
      if parts.len() == 2 and parts.first() != [] [: #parts.first()]
    })))
    #parts.last()
  ]
}

#let definition = note-block.with("Definition", rgb("#1f4e9c"))
#let theorem = note-block.with("Theorem", rgb("#6a2c91"))
#let example = note-block.with("Example", rgb("#1d6b3a"))
#let question = note-block.with("Question", rgb("#944400"))
#let todo = note-block.with("To do", rgb("#a8142b"))
#let summary = note-block.with("Summary", rgb("#444444"))
