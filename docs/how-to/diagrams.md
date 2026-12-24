# Diagrams

At the end you have a small flowchart of making tea in your document, made with the mouse and then changed with the keyboard, and you know how to open it again later. You write no TikZ or Fletcher code; Ream writes it.

You need a document that is open in Ream; [your first document](first-document.md) will do. The [user guide](../guide.md#diagrams) lists every button.

## 1. Start from a flowchart

1. Put the caret where the diagram goes, and choose *Insert → Diagram…*. A canvas opens with a flowchart to start from: *Start*, *Do something*, *Done?*, *End*, and *Change it* with an arrow back. Below the canvas is the text field, and below that the diagram as it will look in the document.
2. *Start from:* at the top offers a *Tree*, a *Mind map* and a *State machine* instead. Keep the *Flowchart*.

## 2. Change it with the mouse

1. Click *Do something*. Its text appears in the field below the canvas: replace it with "Boil water".
2. Click *Done?* and type "Is it hot?". Click *Change it* and type "Wait a minute".
3. Click *End* and type "Drink it".
4. Add a step between "Is it hot?" and "Drink it":
   1. Click the arrow from "Is it hot?" to "Drink it" (the one marked *yes*), and press Delete.
   2. Click "Is it hot?", then *Add shape* at the top. A new shape appears below the others, with an arrow from "Is it hot?". Type "Pour into the cup".
   3. With the new shape still selected, click *Arrow to…*, then click "Drink it".
   4. Click the arrow from "Is it hot?" to "Pour into the cup", and type "yes" in the text field below the canvas.
5. Click *Tidy up*. Ream puts each shape below the ones that lead to it; the arrow back from "Wait a minute" is left out of that, as it is a loop.
6. Drag a shape to move it; it snaps to the grid. Drag the empty canvas, or scroll, to move around; *Show all* brings everything back into view.

The buttons at the top choose the shape of the selected one, or of the next new one: *Box*, *Rounded*, *Circle*, *Ellipse*, *Diamond* or *Text only*. The colours colour the selected shape. A selected arrow offers *Arrow at the end*, *Arrow at the start*, *Arrows at both ends*, *No arrowheads*, *Bend left*, *Bend right* and *Turn around*.

Double-clicking an empty spot also adds a shape, there, but without an arrow to it.

## 3. Change it with the keyboard

Click an empty spot of the canvas once, so that it has the keyboard. Then:

| Keys | What they do |
| --- | --- |
| Tab, Shift+Tab | Select the next or previous shape |
| Arrow keys | Move the selected shape by half a step |
| Enter | Edit its text; Escape goes back to the canvas |
| Ctrl+D (Cmd+D on macOS) | Duplicate it |
| Delete or Backspace | Remove it, or the selected arrow |
| Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y | Undo, redo |
| Escape | Let go of the selection; with nothing selected, close the window |
| Ctrl+Enter | Insert the diagram, also while you type in a field |

Try it: press Tab until "Wait a minute" is selected, press Enter, change it to "Wait two minutes", press Escape, and move it one step to the right with the Right key, twice.

Adding a shape that is joined to another, and drawing an arrow between two shapes, still need *Add shape* and *Arrow to…*, which you reach with the mouse.

## 4. Insert it, and open it again

1. Type a *Caption*, such as "How to make tea", and a *Label*, `fig:tea`.
2. Click *Insert* (Ctrl+Enter).

Ream writes the diagram to `created/diagrams/tea.typ` or `.tex` and includes it at the caret. In LaTeX it is drawn with TikZ, and Ream adds `\usepackage{tikz}` and the libraries it needs to the preamble; in Typst with the package Fletcher, which Typst downloads the first time.

To change it later, put the caret on the line that includes it and click *Edit diagram…* in the status bar, or right-click the line, or the file in the file list, and choose *Edit diagram…*. Change it and click *Save*.

*More options* adds dashed and dotted arrows, thick lines, the exact place of a shape, the distances of the grid, *To front* and *To back*, and the code beside the preview. A formula in a shape goes between dollar signs, such as `$x^2$`.

## When it does not work

- **The keys do nothing.** The canvas does not have the keyboard: click an empty spot of it first. While you type in the text field, the keys type there; Escape goes back to the canvas.
- **The new shape has no arrow.** It was made by double-clicking, or nothing was selected. Select the shape it should come from, click *Arrow to…*, then the new shape.
- **The window closed on Escape.** Escape closes it when nothing is selected. Choose *Edit diagram…* to open the diagram again; what was inserted is kept, what was not inserted is gone.
- **The Typst preview stays empty the first time.** Typst downloads Fletcher, which needs the internet once.
- **Someone changed the diagram's code by hand.** Ream says so when you open it, and replaces those changes only if you *Save* again.
