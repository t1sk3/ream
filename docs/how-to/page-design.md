# Page design

At the end the pages of your document have the paper, margins, font and line spacing you chose, the chapter at the top of each page and the page number at the bottom, coloured headings, and a title page. You change none of the document's code yourself; Ream writes the design to a file of its own, which the main file reads after its own settings.

You need a document that is saved and open in Ream: [a thesis from the template](thesis.md), or [your first document](first-document.md). The [user guide](../guide.md#page-design) lists every option.

## 1. Open the page design

Choose *Document → Page Design…*. The window has the settings on the left and the first pages of a sample text with your design on the right; the code it writes is below them.

A thesis from the template opens with its own design: its margins, one and a half lines apart, the page number at the bottom, and its title page. Other documents start from A4, margins of 2.5 cm, 11 points and the page number at the bottom.

## 2. Paper, margins, font and spacing

1. *Paper*: *A4*, *A5* or *Letter*. *Two-sided* mirrors left and right pages for printing on both sides: the margins become *Inner* and *Outer*, and what is left in the header goes to the outside of the page.
2. *Margins (cm)*: type the four margins in centimetres, for example `3` for the left one; `2,5` works as well as `2.5`.
3. *Font*: *Computer Modern* (LaTeX's own), *Libertinus* (Typst's own) or *Sans serif*, and the size: *10 pt*, *11 pt* or *12 pt*. In LaTeX the sans serif is that of Computer Modern. Typst has none of its own, so it uses Source Sans 3; if your computer does not have it, Ream offers to download it, free, from Google Fonts.
4. *Line spacing*: *Single*, *One and a half* or *Double*.

## 3. Headers and footers

*Header* and *Footer* each have three fields: what goes left, in the middle and right. Type text, and these places:

- `{page}` for the page number, such as `Page {page}`
- `{chapter}` for the chapter the page is in
- `{title}` for the title from the title page

For example: the header `{chapter}` on the left and `{title}` on the right, and the footer `{page}` in the middle. Leave all three empty for no header or footer.

## 4. Headings and the title page

1. *Headings*: *Sans serif* sets headings in the sans serif, and a colour colours them; *Black* takes the colour away.
2. *Title page* turns the title page on. Type the *Title*, and as much as you need of *Subtitle*, *Author*, *Kind* (such as "A thesis submitted for the degree of Master of Science"), *Supervisor*, *Institution* and *Date*. Without a date it shows the day the document is built.
3. Click *Apply*.

Ream writes `created/page.tex` or `created/page.typ` next to the main file and changes the main file:

- **LaTeX**: `\input{created/page}` at the end of the preamble, `\reamtitlepage` after `\begin{document}` for the title page, and the size in `\documentclass`. The packages it needs (geometry, setspace, fancyhdr, and libertinus, xcolor or sectsty if you choose them) go into the preamble, marked `% added by Ream`.
- **Typst**: `#import "created/page.typ": page-design, title-page` and `#show: page-design` after the file's own settings, and `#title-page()` for the title page.

Ctrl+Z in the main file takes the change back. To change the design later, choose *Document → Page Design…* again: it opens with what you chose. Right-clicking `created/page` in the file list and choosing *Edit page design…* does the same.

## Limits

- The design is for the standard LaTeX classes article, report and book. Classes with their own page design, such as KOMA-Script's or Beamer, may warn about fancyhdr or sectsty, or ignore them.
- The settings in the design win over those in the main file, because it is read after them. What you set after it, such as page numbers in Roman numerals for the first pages, stays.
- In LaTeX, Ream sees a title page of the document's own, from `\maketitle` or a `titlepage`, and says so: it stays, so take it out or leave *Title page* off. In Typst it cannot tell a title page from other pages.
- The preview is a sample text made by Typst, also for LaTeX documents, so LaTeX's lines break a little differently.

## When it does not work

- **"Save the document first".** The design goes next to the main file, which needs a place on disk: save the document, then try again.
- **Two title pages.** The main file makes one of its own. Take it out, or turn off *Title page* in the design.
- **"Someone changed this file by hand."** Someone edited `created/page` directly. Click *Apply* again to write over it.
