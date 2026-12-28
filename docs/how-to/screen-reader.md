# Reading the preview with a screen reader

Ream reads out the pages that your document becomes, in Typst and in LaTeX. At the end of this guide, you go through them paragraph by paragraph, without seeing the window.

This was tried with Orca on Linux. VoiceOver on macOS and NVDA on Windows get the same names and texts, but nobody has tried them with Ream yet.

## Go through the pages

1. Start your screen reader, and then open a document.
2. Press F6 until you hear that you are in the preview. It says which page you are on, and how many there are.
3. Press Ctrl+Down for the first paragraph, and again for each next one. After the last paragraph of a page comes the next page, with its number.
4. Press Ctrl+Up to go back.
5. Press F6 until you are in the text again.

On macOS the system uses Ctrl with the arrows itself. Press Option+Down and Option+Up there. Alt with the arrows does the same on Linux and Windows.

These keys only do this while a screen reader runs. The other keys work as always: the arrows scroll, Page Down goes further, and Home and End go to the first and last page.

When you change the document, the pages change with it. Nothing is read again by itself: you stay where you were, and hear the new text when you go on.

## What you hear

- Words that are split at the end of a line are whole again.
- Lists come item by item, and tables row by row.
- A formula on a line of its own starts with "Formula". Its signs come in the order in which they are on the page, with ^ before what is raised and _ before what is lowered.
- A page without text, such as a scan, says that there is only a picture or nothing.

## What does not work

- Fractions, roots and matrices lose their shape: *a* over *b* is read as "a b". The source text says it better.
- Pictures are not described, also not when the document has a description for them. The words in a diagram are read as loose words.
- Two columns are read one after the other, and notes at the foot of a page after its text. In a PDF that another program made, the order may be different.
- A word with a hyphen of its own that is split at that hyphen loses it.
- Some fonts do not say which letters they have. That text is missing.
- Only the pages near the one that you are on have their text, to keep long documents fast. The others get it when you come near.

## When it does not work

- **The keys do nothing.** Ream may not have noticed the screen reader. Start the screen reader first, and then Ream.
- **You hear the number of the page, but no text.** The text of a page is read in the background. Wait a moment, and press the key again.
