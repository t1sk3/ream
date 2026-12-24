# Figures

At the end you have a figure with two pictures side by side, each with its own caption, (a) and (b), and one caption for both; one picture cropped, and an arrow and a word drawn on the other. You write no `subfigure`, `adjustbox` or TikZ code; Ream writes it.

You need a document that is open in Ream; [your first document](first-document.md) will do. The example pictures are [before.png](examples/figures/before.png) and [after.png](examples/figures/after.png), a seedling and the plant it became. The [user guide](../guide.md#figures) lists every option.

## 1. Put the pictures in the project

Copy `before.png` and `after.png` into your project folder, for example into a folder `figures`. Do this first: the figure refers to the pictures where they are, and Typst can only read files inside the project folder. A picture from elsewhere shows in the window of the figure, but not in a Typst document.

## 2. Two pictures side by side

1. Put the caret where the figure goes, and choose *Insert → Figure…*.
2. Click *Add pictures…* and choose both pictures; or drop them on the window.
3. *Side by side* says how many go in a row: 2. More pictures go on the next row.
4. The list on the right holds the pictures in their order. Click *before.png* and type *Its own caption*: "Week 1". Click *after.png* and type "Week 6". In the document they become "(a) Week 1" and "(b) Week 6".
5. Below, type the *Caption* for the whole figure, "A bean plant over six weeks", and the *Label* `fig:plant`.

The arrows in the list (*Move earlier*, *Move later*) change the order; the bin (*Remove the picture*) takes one out.

## 3. Crop a picture

1. Click *after.png* in the list. It is shown large on the left.
2. Choose *Crop* above the large view, and drag over the part to keep: the plant, without most of the sky. What is cut away turns darker.
3. A single click, or *Whole picture*, keeps the whole picture again.

The file itself stays as it is; only the figure shows less of it.

## 4. Draw an arrow and a word on it

1. Still on *after.png*, choose *Arrow*, and drag from an empty spot of the sky to the flower.
2. Choose *Text*, click next to where the arrow starts, and type "first flower" in the field *Text on the picture* below.
3. Pick a colour while the arrow or the text is selected to colour it; the next ones you draw get that colour too.

Click an arrow or a text to select it, and drag it to move it. As on the diagram canvas, Delete removes it, the arrow keys move it a little, Ctrl+D (Cmd+D on macOS) copies it, Tab goes to the next one, and Ctrl+Z (Cmd+Z) undoes. With nothing selected, Delete removes the picture. Arrows and text stay in their place on the picture when you crop it.

## 5. Insert it

1. *More options* adds a label for each picture, such as `fig:plant-late`, so that you can refer to one of them, the width of the figure as a percentage of the width of the text, and the code beside the preview.
2. Click *Insert* (Ctrl+Enter).

Ream writes the figure to `created/figures/plant.typ` or `.tex` and includes it at the caret. Refer to it with `@fig:plant`, or to one picture with its own label; a reference to a single picture reads "1b" in both languages. To change it later, put the caret on its line and click *Edit figure…* in the status bar, or right-click the line or its file.

## Typst and LaTeX differ here

- **LaTeX** uses the packages `subcaption` for the pictures side by side, `adjustbox` for cropping and TikZ for arrows and text, and Ream adds them to the preamble. It reads PNG, JPEG and PDF pictures; for another format, such as SVG, the window says "LaTeX cannot show … : save it as PNG, JPEG or PDF".
- **Typst** needs no package, and also reads GIF, SVG and WebP.

## When it does not work

- **The figure looks right in its window, but the Typst document says it cannot read a picture.** The picture is outside the project folder. Since 0.8.1, Ream copies such pictures into the folder `pictures` of the project when you save the figure, and the status bar says so; for a figure saved before, open *Edit figure…* and *Save* once.
- **LaTeX says it does not know the picture's format.** Save it as PNG or PDF. A picture dropped straight into the text of a LaTeX document is converted for you; one in a figure is not.
- **The picture changed, and the figure did not follow.** The figure refers to the file, and Ream builds again when a file of the project changes. A picture outside the project folder is not watched. Ream copied it into `pictures` when you saved the figure: change that copy, or replace it.
- **A crop or an arrow is in the wrong place after you replaced the picture with one of another size.** Crops and marks are kept as parts of the picture's width and height. Open *Edit figure…* and adjust them.
