# Getting LaTeX to build

Typst is built into Ream and needs nothing else. LaTeX needs a TeX distribution, and there are three ways to get one.

## Which one

- **The LaTeX you already have.** TeX Live, MacTeX or MiKTeX on your `PATH` is found and used, with `latexmk`.
- **Tectonic**, which Ream offers to download when it finds no LaTeX. It is small and fetches the packages a document needs while it builds, so the first build of a document needs the internet and takes longer. For `biblatex` it also needs Biber, which *Tools → Programs…* downloads too (not for Linux on ARM; on Windows on ARM both are the programs for x86-64, which Windows runs through its emulation; Fedora, RHEL and Arch Linux also need their package `libxcrypt-compat`).
- **TeX Live inside Ream**, under *Tools → Programs…*, in three sizes from 250 MB to 1.8 GB. It needs no administrator rights and stays in Ream's own folder. A missing package then gets an *Install the package* button at its error. On Linux it needs Perl.

For a thesis with many packages, the large TeX Live is the least trouble. For an occasional document, Tectonic is enough.

## Choosing pdfLaTeX, XeLaTeX or LuaLaTeX

Ream starts with pdfLaTeX and switches by itself when the log says that the document needs another one, as with `fontspec`. To decide yourself, put this line at the top of the main file:

```latex
% !TEX program = lualatex
```

LuaLaTeX lets a document read and write any of your files while it builds, also without shell escape, and Tectonic lets it write them. Ream allows both in your own projects, including ones you downloaded, and not in shared projects: there the build stops with "LuaLaTeX is not allowed for this project" or "Tectonic is not allowed for this project". A shared project builds with an installed LaTeX, such as TeX Live, unless it asks for a version of Tectonic. If you trust everyone who can change the project, allow it under *Settings → Running programs*. To be safe with downloaded projects, turn it off for your own projects there too.

On Linux and macOS a sandbox of the system keeps every LaTeX build from writing outside the project and TeX's own folders, and in shared projects from reading the rest of your home folder. With Linux 6.7 or newer, or macOS, LuaLaTeX and Tectonic then build shared projects without being allowed (with Linux 6.2 to 6.6, only Tectonic). The top of *Settings → Running programs* says what your computer has. A document of your own that writes a file outside its project, which is rare, cannot do so any more; with shell escape or a `latexmkrc` allowed, there is no sandbox.

## Common problems

- **"File `something.sty` not found"**: a package is missing. With TeX Live in Ream, use the button at the message. With your own TeX Live, install it with `tlmgr install something` or the package manager of your system. Tectonic fetches it by itself if it is online.
- **A font is missing**: the message has a button that downloads a free font, or one with the same widths, into the project's `fonts` folder. Font files in that folder work for everyone in the project.
- **The bibliography stays empty**: `biblatex` needs Biber; `natbib` and `\bibliography` need BibTeX. With Tectonic, download Biber under *Tools → Programs…*.
- **`minted`, `svg` or other packages that run programs fail**: Ream turns off shell escape, because a document could otherwise run any program on your computer. Use `listings` instead of `minted`, and convert SVG files to PDF; Ream does that by itself for SVG files you drop into a LaTeX document.
- **"LuaLaTeX is not allowed for this project"**: the project is shared, and the document asks for LuaLaTeX, or a package in it needs LuaLaTeX. See [Choosing pdfLaTeX, XeLaTeX or LuaLaTeX](#choosing-pdflatex-xelatex-or-lualatex).
- **"Tectonic is not allowed for this project"**: the project is shared, and Tectonic is the only LaTeX that Ream has, or the project asks for a version of Tectonic under *Tools → Versions for This Project…*. In the first case, install TeX Live, for example under *Tools → Programs…*; in the second, remove the version of Tectonic there, and TeX Live builds it. If you trust everyone who can change the project, see [Choosing pdfLaTeX, XeLaTeX or LuaLaTeX](#choosing-pdflatex-xelatex-or-lualatex).
- **Ream builds the wrong file**: right-click the main file in the file list and choose *Main file*, or put `% !TEX root = ../thesis.tex` at the top of a chapter.
