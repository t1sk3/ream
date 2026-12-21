# Moving a project from Overleaf

1. In Overleaf, open the project, then *Menu → Download → Source*. You get a zip file with all files.
2. Unpack it into a folder of its own, for example `Documents/Thesis`.
3. In Rustex, *File → Open Folder…* and choose that folder.
4. Open the main file, usually `main.tex`, and save with Ctrl+S to build it.

## What to check

- **The compiler.** Overleaf's *Menu → Compiler* says which one the project used. If it is XeLaTeX or LuaLaTeX, put `% !TEX program = xelatex` (or `lualatex`) at the top of the main file. pdfLaTeX needs nothing.
- **The main file.** If Overleaf's *Main document* is not `main.tex`, right-click the right file in Rustex's file list and choose *Main file*.
- **Packages.** Overleaf has every package. Rustex uses the LaTeX you have, Tectonic, or its own TeX Live; see [getting LaTeX to build](latex.md). The large TeX Live in Rustex comes closest to Overleaf.
- **`latexmkrc`.** Rustex never runs it, as it can run programs; it only reads which engine it asks for.
- **Shell escape.** Overleaf allows it, Rustex does not. Documents with `minted` need `listings` instead, and SVG figures need to be PDF.

## Working together as on Overleaf

- **At the same time**: a [live session](working-live.md), with each other's carets and a chat.
- **At any time, with a service you already have**: share the folder through Dropbox, Google Drive, OneDrive or another [synced folder](shared-folders.md), and tick *Connect to others who have it open* to get changes within seconds while you both work.
- **At any time, on a computer of your own**: [your own server](own-server.md).
- Comments work in all three.
