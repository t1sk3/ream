# Sources, spelling and grammar

At the end your document cites a source that Ream filled in from its DOI, has a bibliography, and you have seen how Ream catches a source you add twice, how to cite from Zotero, and how spelling and grammar are checked, also in other languages than English.

You need a document that is open in Ream, saved in a project folder; [your first document](first-document.md) will do. The [user guide](../guide.md#using-ream) has the details.

## 1. A source from its DOI

A DOI is the number that identifies an article, such as `10.1038/nature14539`. You find it on the first page of most articles, or in the link to them.

1. Put the caret where the citation goes, and choose *Insert → New Source…*.
2. Paste `10.1038/nature14539` in the field at the top, *A DOI, ISBN or arXiv number, or a link to one*, and press Enter, or *Fill in*. Ream asks doi.org, says *Looking it up…*, and fills in the form: the authors (LeCun, Yann; Bengio, Yoshua; Hinton, Geoffrey), the title "Deep learning", the journal and the year 2015. The key is made up of the first author, the year and the first word of the title: `lecun2015deep`.
3. Check the form, and correct what is wrong; the entry below shows what will be written.
4. Click *Add and cite* (Ctrl+Enter).

Ream adds the entry to the BibTeX file that the document names. If it names none, Ream makes `references.bib` next to the main file and adds the line that uses it to the main file: `#bibliography("references.bib")` at the end in Typst, and `\bibliographystyle{plain}` with `\bibliography{references}` before `\end{document}` in LaTeX (with biblatex, `\addbibresource` and `\printbibliography`). The citation at the caret is `@lecun2015deep` in Typst, and `\cite{lecun2015deep}` in LaTeX. The status bar says what was added where.

An ISBN, such as `978-0-201-13447-6`, is looked up at Open Library, and an arXiv number, such as `1706.03762`, at arXiv. Only the number goes out. Without one, choose the kind of source, such as *Book* or *Web page*, and fill in its form by hand. Authors are written "Last, First", separated by semicolons.

## 2. The same source twice

1. *Insert → New Source…* again, paste the same DOI, and *Fill in*.
2. Ream says: "This source is in references.bib already, as lecun2015deep. Citing it uses that one."
3. *Add and cite* now cites `lecun2015deep` and adds nothing.

A source counts as the same when it has the same DOI, or the same title, year and authors. *Insert → Import Sources from BibTeX…* checks the same way when it copies the entries of a `.bib` file into the project, and says how many were there already.

## 3. Cite what is already there

*Insert → Citation…* (Ctrl+Shift+C) lists the sources of the project. Type a few letters of an author or the title, and press Enter. To rename a key everywhere, put the caret on it and press F2.

## 4. Cite from Zotero

1. Start Zotero. In its settings, under *Advanced*, turn on "Allow other applications on this computer to communicate with Zotero". This needs to be done once.
2. In Ream, *Insert → Citation from Zotero…*. Ream says *Asking Zotero…*, then lists your library.
3. Choose a source and press Enter. Ream copies it into the project's bibliography, with the same check for one that is there already, and cites it.

Because the source is copied, the others you work with, and Ream on another computer, do not need Zotero. A change you make in Zotero later is not copied again: cite the source from Zotero once more, or change the `.bib` file.

## 5. Spelling

Ream checks spelling as you type, in the language that the document states:

- Typst: `#set text(lang: "nl")` near the top.
- LaTeX: `\usepackage[dutch]{babel}`, or polyglossia.

The first time a language is needed, Ream offers to download its dictionary. Right-click a marked word for suggestions, or *Add “…” to Your Words* if it is right. For a grammar mark, *This Is Right* leaves that place alone. F7 goes to the next mistake.

*Tools → Spelling and Grammar…* lists all languages, downloads dictionaries, sets the language for documents that state none (*Make usual*), and keeps *Your words, and text to leave alone*.

A part in another language is checked in that language, if its dictionary is there: `#text(lang: "de")[…]` in Typst, `\foreignlanguage{german}{…}` or `\begin{otherlanguage}{german}` in LaTeX.

## 6. Grammar, with LanguageTool

In English, Ream checks grammar by itself, on your computer: a green line marks a possible mistake; point at it to read what may be wrong. For other languages, Ream uses [LanguageTool](https://languagetool.org/dev), a free grammar checker that you run on your own computer:

1. Start a LanguageTool server. With Docker or Podman, one line is enough:

   ```sh
   docker run -d -p 8010:8010 erikvl87/languagetool
   ```

   Or download LanguageTool from its website and start its server as its documentation says.
2. In Ream, *Tools → Spelling and Grammar…*, and click *Find it on this computer*. Ream looks for it at `localhost:8081`, where LanguageTool's own server listens, and `localhost:8010`, where the Docker image above does, and uses the one it finds.
3. Grammar mistakes in any language that LanguageTool knows are now marked like English ones.

You can also give the address of another LanguageTool server. Your text then goes to that server, so choose only one you trust. Without one of these steps, Ream never sends your text anywhere.

## When it does not work

- **"This is not a DOI, ISBN or arXiv number."** Check that you pasted the whole number; `10.` starts every DOI. Or fill in the form by hand.
- **"The answer did not have a source in it."** The service knows the number, but gave no usable entry. Fill in the form by hand.
- **Looking up fails without internet.** Lookups need it; the rest of Ream does not.
- **Zotero lists nothing.** Zotero is not running, or the setting in step 4 is off.
- **The bibliography stays empty in LaTeX.** A source only shows once it is cited and the document has been built (saved). `biblatex` needs Biber: see [getting LaTeX to build](latex.md#common-problems).
- **No words are marked.** The document's language has no dictionary yet: *Tools → Spelling and Grammar…*, and *Get* it.
- **LanguageTool is not found.** It must be running, on the same computer, before you click *Find it on this computer*. The Docker image takes a minute to start.

LanguageTool was tried with a stand-in that follows its published interface, not yet with a real LanguageTool server; tell us how it goes.
