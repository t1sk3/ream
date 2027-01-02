# Using Ream with a screen reader

Ream reads out the pages that your document becomes, in Typst and in LaTeX. At the end of this guide, you go through them paragraph by paragraph, without seeing the window, and know how Ream tells you what is wrong in the text.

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

## Hear what is wrong in the document

Ream tells you by itself when a build finds a new problem, after a short pause: whether it is an error or a warning, what it is, and the file and line. With more than one, it says how many there are, and then the first error, or the first warning if there is no error. When the last one is gone, it says "No problems". The same problems are not said again, and a mistake in a half-written word is not mentioned if it is gone within the pause.

Typst documents are built while you type, and LaTeX documents when they are saved.

Press F8 to go to the next problem, and Shift+F8 for the previous one. The caret goes to its line in the text, and you hear the problem again, with where it is now.

## What does not work

In the preview:

- Fractions, roots and matrices lose their shape: *a* over *b* is read as "a b". The source text says it better.
- Pictures are not described, also not when the document has a description for them. The words in a diagram are read as loose words.
- Two columns are read one after the other, and notes at the foot of a page after its text. In a PDF that another program made, the order may be different.
- A word with a hyphen of its own that is split at that hyphen loses it.
- Some fonts do not say which letters they have. That text is missing.
- Only the pages near the one that you are on have their text, to keep long documents fast. The others get it when you come near.

In the rest of the window:

- Suggestions while you type are not said: neither that the list is there, nor which one Enter takes. Escape closes the list ([#203](https://github.com/t1sk3/ream/issues/203)).
- The field of the *Find* bar in the text and most of its buttons have no name, and the number of matches is not said ([#204](https://github.com/t1sk3/ream/issues/204)).
- The buttons that fold a part of the text have no name. For a number in the settings, such as *Size of the source text*, you hear only the number when Tab goes there ([#205](https://github.com/t1sk3/ream/issues/205)).
- The explanations below the settings are not said. One of them is what is wrong with a [theme of your own](themes.md).

## When it does not work

- **The keys do nothing.** Ream may not have noticed the screen reader. Start the screen reader first, and then Ream.
- **You hear the number of the page, but no text.** The text of a page is read in the background. Wait a moment, and press the key again.
