# Getting LaTeX to build

Typst is built into Rustex and needs nothing else. LaTeX needs a TeX distribution, and there are three ways to get one.

## Which one

- **The LaTeX you already have.** TeX Live, MacTeX or MiKTeX on your `PATH` is found and used, with `latexmk`.
- **Tectonic**, which Rustex offers to download when it finds no LaTeX. It is small and fetches the packages a document needs while it builds, so the first build of a document needs the internet and takes longer. For `biblatex` it also needs Biber, which *Tools → Programs…* downloads too (not for Linux or Windows on ARM; Fedora, RHEL and Arch Linux also need their package `libxcrypt-compat`).
- **TeX Live inside Rustex**, under *Tools → Programs…*, in three sizes from 250 MB to 1.8 GB. It needs no administrator rights and stays in Rustex's own folder. A missing package then gets an *Install the package* button at its error. On Linux it needs Perl.

For a thesis with many packages, the large TeX Live is the least trouble. For an occasional document, Tectonic is enough.

## Choosing pdfLaTeX, XeLaTeX or LuaLaTeX

Rustex starts with pdfLaTeX and switches by itself when the log says that the document needs another one, as with `fontspec`. To decide yourself, put this line at the top of the main file:

```latex
% !TEX program = lualatex
```

## Common problems

- **"File `something.sty` not found"**: a package is missing. With TeX Live in Rustex, use the button at the message. With your own TeX Live, install it with `tlmgr install something` or the package manager of your system. Tectonic fetches it by itself if it is online.
- **A font is missing**: the message has a button that downloads a free font, or one with the same widths, into the project's `fonts` folder. Font files in that folder work for everyone in the project.
- **The bibliography stays empty**: `biblatex` needs Biber; `natbib` and `\bibliography` need BibTeX. With Tectonic, download Biber under *Tools → Programs…*.
- **`minted`, `svg` or other packages that run programs fail**: Rustex turns off shell escape, because a document could otherwise run any program on your computer. Use `listings` instead of `minted`, and convert SVG files to PDF; Rustex does that by itself for SVG files you drop into a LaTeX document.
- **Rustex builds the wrong file**: right-click the main file in the file list and choose *Main file*, or put `% !TEX root = ../thesis.tex` at the top of a chapter.
