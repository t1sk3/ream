# Slides for a talk

At the end you have a talk: a title slide, an outline, sections, slides with points that come up one at a time, two columns, a picture, and a last slide with the one thing to remember, with notes for yourself, and you give it full screen with *Present Slides*. You write no Beamer or Typst code; Ream writes it.

The [user guide](../guide.md#slides) lists every option.

## 1. Start from the template

1. *File → New from Template…* (Ctrl+Shift+N) and choose *Slides in Typst* or *Slides in LaTeX*. The LaTeX one uses Beamer.
2. Choose where the project goes and its folder name, such as `talk`. Ream makes the folder and opens `main.typ` or `main.tex`.

The slides themselves are in `created/slides/talk.typ` or `created/slides/talk.tex`. Put the caret on the line of the main file that includes them and click *Edit slides…* in the status bar, or right-click the line or the file in the file list and choose *Edit slides…*.

To add slides to a document of your own instead, put the caret where they go and choose *Insert → Slides…*. In LaTeX this needs a Beamer document, one that starts with `\documentclass{beamer}`.

## 2. The window

On the left is the list of slides. Click one to change it; the arrows move it earlier or later, and the bin removes it. *Add slide* adds one after the selected slide. In the middle is the selected slide, and on the right its preview.

1. Click the first slide, *Title*. Type the *Title* of your talk, and the *Subtitle*, *Author*, *Institution* and *Date* if you want them; without a date it shows the day it is built. *Colour* colours titles and points on every slide.
2. Above the fields, the layout of the slide: *Title*, *Section* (a heading that starts a part of the talk), *Outline* (the sections), *Points*, *Two columns*, *Picture* and *Key message* (one sentence, large).

## 3. Points

Click *Add slide*, keep *Points*, and type a *Title* and the text:

```text
- Say it in the title
  - and once more, under it
- Show the rest of it with a picture
1. First step
2. Second step
A line without a dash is plain text, with a formula: $x^2$
```

A line that starts with `- ` is a point, `1. ` a numbered one, and two spaces in front put it under the one before. `*bold*` is bold. Formulas go between dollars, written as the document's language writes them: `$x^2$` in both, `$\alpha$` in LaTeX but `$alpha$` in Typst.

*One point at a time* makes the points come up one by one, each on a page of its own. The preview shows the slide with all its points.

## 4. Two columns, a picture, a key message

- *Two columns*: the left and the right column each have a field of their own.
- *Picture*: *Choose picture…* picks a PNG or JPEG file. Text in the field goes on the left, and the picture on the right; without text the picture fills the slide. A picture from outside the project is copied into its `pictures` folder when you save.
- *Key message*: the text, large and centred.

## 5. Notes

*Notes* under each slide are for you: they do not show on the slides, only in the player. In LaTeX they also go into Beamer's `\note`.

Click *Insert* or *Save* (Ctrl+Enter).

## 6. Give the talk

Choose *Document → Present Slides* (F5). It starts from the first page of the preview. It also plays a PDF from elsewhere, such as slides saved as PDF from another program: open the PDF in Ream, then choose *Present Slides*. When the pages are higher than they are wide, Ream asks first: "This document does not look like slides. Present anyway?"

- **One screen**: the slides fill the screen. S switches between the slide and your view.
- **Two screens**, such as a laptop and a projector: the slides fill the other screen, and your view is on this one. S swaps the two, and D moves the slides to the next screen when there are more than two.
- **Two screens on Linux with Wayland**, such as GNOME: Ream cannot choose the screen of a window there. The slides open in a window that says "Drag this window to the projector, then press F". Drag it to the projector and press F: it fills that screen. Your view opens on its own.

Your view shows the slide, the next one, the notes, a clock, the time on this slide, and a strip of the slides around this one: click one to go there.

Keys: → or Space for the next page, ← to go back, Home and End for the first and last, a number and Enter to go to that slide, B for a black screen, F for full screen or back, R to start the clock from zero, and Esc to stop.

## 7. Rehearse

*Document → Rehearse Slides* opens your view in a window of its own, without the slides full screen. Under each slide in the strip it shows how long that slide was shown, so you see where the time goes. R starts again from zero.

## Limits

- The player shows the notes when the main file includes one set of slides made by Ream, and nothing else that makes pages. With other pages, the slides still show, without notes.
- The player shows the pages of the PDF as they are: there are no transitions or videos.
- On Linux with Wayland, such as GNOME, Ream cannot choose the screen of a window, so you drag the slides to the projector yourself, and D does nothing there.
- The player has been tried with test windows, not yet with two real screens.
- In Typst, slides are pages that Ream writes without a package, in 16:9. In LaTeX, the look comes from the Beamer theme in the main file, such as `\usetheme{Madrid}`; the colour from the window colours titles and points.
- The preview in the window is made by Typst, also for LaTeX slides.

## When it does not work

- **"Slides go into a Beamer document".** The LaTeX document is not a Beamer document. Start from *Slides in LaTeX*, or put the slides in a document that starts with `\documentclass{beamer}`.
- **"Build the slides first".** The preview has no PDF yet. In LaTeX, save to build it, then present.
- **A formula does not build.** Formulas are written in the document's language: `$\frac{1}{2}$` in LaTeX is `$1/2$` in Typst.
