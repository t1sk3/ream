# Getting LaTeX to build

Typst is built into Ream and needs nothing else. LaTeX needs a TeX distribution, and there are three ways to get one.

## Which one

- **The LaTeX you already have.** TeX Live, MacTeX or MiKTeX on your `PATH` is found and used, with `latexmk`. On macOS, Ream also looks where MacTeX, BasicTeX, TeX Live and Homebrew put their programs, as apps opened from the Dock do not know the `PATH` of your terminal. BasicTeX comes without `latexmk`; add it with `sudo tlmgr install latexmk`. If your LaTeX is somewhere else, see [LaTeX in another folder](#latex-in-another-folder).
- **Tectonic**, which Ream offers to download when it finds no LaTeX. It is small and fetches the packages a document needs while it builds, so the first build of a document needs the internet and takes longer. For `biblatex` it also needs Biber, which *Tools → Programs…* downloads too (not for Linux on ARM; on Windows on ARM both are the programs for x86-64, which Windows runs through its emulation; Fedora, RHEL and Arch Linux also need their package `libxcrypt-compat`).
- **TeX Live inside Ream**, under *Tools → Programs…*, in three sizes from 250 MB to 1.8 GB. It needs no administrator rights and stays in Ream's own folder. A missing package then gets an *Install the package* button at its error. On Linux it needs Perl.

For a thesis with many packages, the large TeX Live is the least trouble. For an occasional document, Tectonic is enough.

## LaTeX in another folder

If Ream does not find your LaTeX, or you have several and want a certain one, open *Settings → Running programs* and fill in *Folder with the LaTeX programs*. Give the whole path of the folder that has `latexmk` and `pdflatex` in it, such as `/usr/local/texlive/2026/bin/x86_64-linux`; `~` works for your home folder. In a terminal, `which latexmk` shows it, or `where latexmk` on Windows.

The text under the setting says whether `latexmk` is there. If it is, Ream uses this LaTeX before any other, also before a TeX Live that Ream installed. If it is not, Ream looks elsewhere as before. A project that asks for a version of Tectonic still gets Tectonic. Ream cannot install packages into a LaTeX that you chose here; use its own package manager.

## Choosing pdfLaTeX, XeLaTeX or LuaLaTeX

Ream starts with pdfLaTeX and switches by itself when the log says that the document needs another one, as with `fontspec`. To decide yourself, put this line at the top of the main file:

```latex
% !TEX program = lualatex
```

LuaLaTeX lets a document read and write any of your files while it builds, also without shell escape, and Tectonic lets it write them. Ream allows both in your own projects, including ones you downloaded, and not in shared projects: there the build stops with "LuaLaTeX is not allowed for this project" or "Tectonic is not allowed for this project". A shared project builds with an installed LaTeX, such as TeX Live, unless it asks for a version of Tectonic. If you trust everyone who can change the project, allow it under *Settings → Running programs*. To be safe with downloaded projects, turn it off for your own projects there too.

On Linux and macOS a sandbox of the system keeps every LaTeX build from writing outside the project and TeX's own folders, and in shared projects from reading the rest of your home folder. With Linux 6.7 or newer, or macOS, LuaLaTeX and Tectonic then build shared projects without being allowed (with Linux 6.2 to 6.6, only Tectonic). The top of *Settings → Running programs* says what your computer has. A document of your own that writes a file outside its project, which is rare, cannot do so any more; with shell escape or a `latexmkrc` allowed, there is no sandbox.

## Building only the open note

The preview of a LaTeX document is built when you save, and the whole of a long one takes a while: a notebook of thirty lectures took about 5 to 10 seconds with TeX Live and 15 with Tectonic, and one note of it 1 to 2 seconds.

Open the project folder and one of its LaTeX files, and choose *Document → Build Only the Open Note*. Ream remembers it for this project folder on this computer; choose it again to turn it off. It is on already in a new [notebook from the template](notebook.md). From then on:

- The preview shows the note that is open, and the status bar ends in "Only this note". When you go to another note, that one is built. The main file shows the whole document.
- Chapters, sections, theorems, formulas and sources have the numbers of the whole document, and references to other notes work. The contents list only the open note. The lines of the main file between the notes, such as the title page and the headings of other chapters, stay.
- Exporting, printing, presenting, and an AI agent that checks the document or asks for its PDF build the whole first. The preview then shows the whole until the next build.

For this, the main file brings in at least two notes, each with a line of its own and nothing else on it:

```latex
\chapter{Analysis}
\input{analysis/limits}
\input{analysis/series}
```

Your files stay as they are: Ream builds from a copy of the main file that leaves out the other notes. Whenever it is not sure that the numbers would be right, it builds the whole and then the note, or only the whole; the status bar then ends in "The whole document". That is so:

- the first time, with *Build Now*, and after another LaTeX or BibTeX file of the project changed, such as another note;
- when the note refers to a label or source that Ream does not know yet;
- always, for a note after one that defines commands or sets something for the rest, such as `\newcommand` or `\appendix`. Put those in the main file or a style file;
- always, for parts brought in with `\include`, or by a file that is not the main file, and when the main file contains `\includeonly`, `verbatim`, a listing or a comment block;
- always, when a folder in the project is a link to another place;
- always, with Tectonic and `biblatex`. `\bibliography` with BibTeX works.

Numbers of the notes after the open one, and page numbers, can be a little behind until the whole is built again. A mistake in another note shows when the whole is built.

## Older files that are not in UTF-8

LaTeX files from before about 2010 are often in Latin-1 or Windows-1252 instead of UTF-8. Ream opens a `.tex`, `.ltx`, `.bib`, `.sty` or `.cls` file like that, builds it, and keeps its encoding when you save. The status bar says which encoding it took, with a button such as *Windows-1252: convert to UTF-8…*.

Ream takes the encoding that `\usepackage[latin1]{inputenc}` or a similar line names, in the file itself or in its main file, and otherwise Windows-1252, which has all letters of Latin-1. It knows Latin-1, 2, 4, 5, 9 and 10, Windows-1250, 1251 and 1252, Mac Roman, KOI8-R, KOI8-U and CP866. If you see wrong letters, the file is in another encoding: do not convert it then. A file with only plain letters, without é or ß, is the same in all of them; if its document names an older encoding, letters that you add are saved in that one.

An older encoding has few letters. If you type one that it lacks, such as →, saving says so and leaves the file on disk as it is; your text stays open.

The button converts all LaTeX files of the project that are not in UTF-8 yet, as LaTeX reads all files of a document in one encoding. It first shows which files those are. The lines that name the old encoding change along: `\usepackage[latin1]{inputenc}` becomes `\usepackage[utf8]{inputenc}`, also with `\RequirePackage`, and so do `\inputencoding` and the option `bibencoding` of `biblatex`. An encoding among the options of `\documentclass` you have to change yourself. Files that Git ignores and hidden files are converted only when you open them and click the button there.

- In a [live session](working-live.md), a file that is not in UTF-8 goes to the others as a whole each time it is saved. You do not see each other type in it until it is converted.
- In a project in a [shared folder](shared-folders.md) or kept sealed on a server, such a file also travels as a whole. If two people save it before they have each other's version, only one of the two stays. If one of the two converted it, that one stays, and the other goes to the trash of the person who saved it. Once it is converted, what everyone writes is combined, as in other texts.
- Tectonic, XeLaTeX and LuaLaTeX expect UTF-8 and show wrong letters for older files, unless the document says otherwise. Convert the files, or build with pdfLaTeX.

## Common problems

- **"LaTeX was not found"**: the message in the status bar lists the folders where Ream looked for `latexmk`; point at it with the mouse to read all of it. If you have LaTeX, see [LaTeX in another folder](#latex-in-another-folder). If you do not, choose *Get LaTeX…* beside the message.
- **"File `something.sty` not found"**: a package is missing. With TeX Live in Ream, use the button at the message. With your own TeX Live, install it with `tlmgr install something` or the package manager of your system. Tectonic fetches it by itself if it is online.
- **A font is missing**: the message has a button that downloads a free font, or one with the same widths, into the project's `fonts` folder. Font files in that folder work for everyone in the project.
- **The bibliography stays empty**: `biblatex` needs Biber; `natbib` and `\bibliography` need BibTeX. With Tectonic, download Biber under *Tools → Programs…*.
- **`minted`, `svg` or other packages that run programs fail**: Ream turns off shell escape, because a document could otherwise run any program on your computer. Use `listings` instead of `minted`, and convert SVG files to PDF; Ream does that by itself for SVG files you drop into a LaTeX document.
- **"LuaLaTeX is not allowed for this project"**: the project is shared, and the document asks for LuaLaTeX, or a package in it needs LuaLaTeX. See [Choosing pdfLaTeX, XeLaTeX or LuaLaTeX](#choosing-pdflatex-xelatex-or-lualatex).
- **"Tectonic is not allowed for this project"**: the project is shared, and Tectonic is the only LaTeX that Ream has, or the project asks for a version of Tectonic under *Tools → Versions for This Project…*. In the first case, install TeX Live, for example under *Tools → Programs…*; in the second, remove the version of Tectonic there, and TeX Live builds it. If you trust everyone who can change the project, see [Choosing pdfLaTeX, XeLaTeX or LuaLaTeX](#choosing-pdflatex-xelatex-or-lualatex).
- **"Invalid UTF-8 byte", or wrong letters in the PDF**: the document is in an older encoding, or only some of its files are. See [Older files that are not in UTF-8](#older-files-that-are-not-in-utf-8).
- **Ream builds the wrong file**: right-click the main file in the file list and choose *Main file*, or put `% !TEX root = ../thesis.tex` at the top of a chapter.
