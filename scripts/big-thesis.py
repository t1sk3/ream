#!/usr/bin/env python3
"""Writes a thesis of about 150 pages, in Typst and in LaTeX, to see whether
Rustex stays quick with documents that size:

    python3 scripts/big-thesis.py target/big-thesis

It makes FOLDER/typst and FOLDER/latex, with the same twelve chapters of
about 6000 words each, equations, tables, figures and 200 references. The
text is made of plain English sentences, so that spelling has little to
mark. The same seed always gives the same thesis.
"""

import random
import sys
from pathlib import Path

CHAPTERS = 12
SECTIONS = 5
PARAGRAPHS = 14
SOURCES = 200

SENTENCES = [
    "The results of the first experiment were close to what the model predicted.",
    "We repeated each measurement five times and report the mean with its spread.",
    "This approach has been used before, but never at this scale.",
    "Several earlier studies found a similar effect in smaller groups.",
    "The difference between the two methods is small but consistent.",
    "A closer look at the data shows a second, weaker pattern.",
    "None of the participants knew which condition they were in.",
    "The sample was drawn from three schools in different regions.",
    "We expected the effect to grow with time, and it did.",
    "Other explanations cannot be ruled out entirely.",
    "The analysis was written down before the data were collected.",
    "Figures in this chapter use the same scale, so that they can be compared.",
    "Most of the variation comes from the first two factors.",
    "It is worth asking why the third group behaved differently.",
    "The method is simple to apply and needs little equipment.",
    "These numbers should be read with some care.",
    "In practice, the limits of the instrument matter more than the theory.",
    "The following section explains how the parameters were chosen.",
    "Readers who are familiar with the field may skip this part.",
    "The same reasoning applies to the general case as well.",
    "Table and figure below summarise the main findings.",
    "We return to this question in the final chapter.",
    "A full description of the procedure is given in the appendix.",
    "This choice keeps the calculation short without losing precision.",
]

TOPICS = [
    "Introduction", "Background", "Related work", "Methods", "Data", "Models",
    "Experiments", "Results", "Analysis", "Discussion", "Limitations", "Conclusion",
]


def paragraph(rng, sources):
    words = []
    for _ in range(rng.randint(6, 10)):
        words.append(rng.choice(SENTENCES))
    if rng.random() < 0.5:
        words.insert(rng.randint(0, len(words)), "@" + rng.choice(sources))
    return " ".join(words)


def latex_paragraph(text):
    out = []
    for word in text.split(" "):
        out.append("\\cite{%s}" % word[1:] if word.startswith("@") else word)
    return " ".join(out)


def figure_svg(index):
    bars = "".join(
        '<rect x="%d" y="%d" width="30" height="%d" fill="#5b6ee1"/>'
        % (20 + i * 40, 180 - h, h)
        for i, h in enumerate([(index * 37 + i * 53) % 150 + 10 for i in range(8)])
    )
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" width="360" height="200">'
        '<rect width="360" height="200" fill="white"/>%s</svg>' % bars
    )


def main():
    folder = Path(sys.argv[1] if len(sys.argv) > 1 else "target/big-thesis")
    rng = random.Random(1)
    sources = ["source%03d" % i for i in range(SOURCES)]
    typst, latex = folder / "typst", folder / "latex"
    for root in (typst, latex):
        (root / "chapters").mkdir(parents=True, exist_ok=True)
        (root / "figures").mkdir(exist_ok=True)

    bib = []
    for i, key in enumerate(sources):
        bib.append(
            "@article{%s,\n  author = {Author, Some and Other, Person},\n"
            "  title = {A study of effect number %d},\n  journal = {Journal of Studies},\n"
            "  year = {%d},\n  volume = {%d},\n  pages = {%d--%d},\n}\n"
            % (key, i, 1990 + i % 35, i % 40 + 1, i * 3 + 1, i * 3 + 20)
        )
    for root in (typst, latex):
        (root / "references.bib").write_text("\n".join(bib))

    figure = 0
    words = 0
    for c in range(CHAPTERS):
        name = "chapter%02d" % (c + 1)
        t = ["= %s <%s>\n" % (TOPICS[c], name)]
        l = ["\\chapter{%s}\\label{%s}\n" % (TOPICS[c], name)]
        for s in range(SECTIONS):
            title = "Part %d of %s" % (s + 1, TOPICS[c].lower())
            t.append("\n== %s\n" % title)
            l.append("\n\\section{%s}\n" % title)
            for p in range(PARAGRAPHS):
                text = paragraph(rng, sources)
                words += len(text.split())
                t.append("\n" + text + "\n")
                l.append("\n" + latex_paragraph(text) + "\n")
                if p == 3:
                    t.append("\n$ sum_(i=1)^n x_i^2 = integral_0^1 f(x) dif x + %d $\n" % (c * 10 + s))
                    l.append(
                        "\n\\begin{equation}\n  \\sum_{i=1}^n x_i^2 = \\int_0^1 f(x)\\,dx + %d\n\\end{equation}\n"
                        % (c * 10 + s)
                    )
                if p == 6 and s % 2 == 0:
                    figure += 1
                    svg = figure_svg(figure)
                    (typst / "figures" / ("figure%02d.svg" % figure)).write_text(svg)
                    (latex / "figures" / ("figure%02d.svg" % figure)).write_text(svg)
                    t.append(
                        '\n#figure(image("../figures/figure%02d.svg", width: 70%%), caption: [Measured values, series %d.]) <fig%d>\n'
                        % (figure, figure, figure)
                    )
                    # SVG would need Inkscape in LaTeX; a drawn box keeps the
                    # build self-contained and the page count the same.
                    l.append(
                        "\n\\begin{figure}[htbp]\\centering\\fbox{\\rule{0pt}{4cm}\\rule{7cm}{0pt}}"
                        "\\caption{Measured values, series %d.}\\label{fig%d}\\end{figure}\n" % (figure, figure)
                    )
                if p == 8 and s % 2 == 1:
                    rows = [(i, i * 1.5, i * i) for i in range(1, 9)]
                    t.append(
                        "\n#table(columns: 3, [Case], [Mean], [Square], %s)\n"
                        % ", ".join("[%d], [%.1f], [%d]" % row for row in rows)
                    )
                    l.append(
                        "\n\\begin{center}\\begin{tabular}{rrr}\nCase & Mean & Square \\\\\n\\hline\n%s\\end{tabular}\\end{center}\n"
                        % "".join("%d & %.1f & %d \\\\\n" % row for row in rows)
                    )
        (typst / "chapters" / (name + ".typ")).write_text("".join(t))
        (latex / "chapters" / (name + ".tex")).write_text("".join(l))

    includes = "\n".join('#include "chapters/chapter%02d.typ"' % (c + 1) for c in range(CHAPTERS))
    (typst / "main.typ").write_text(
        '#set document(title: "A long thesis")\n#set page(numbering: "1")\n'
        "#set heading(numbering: \"1.1\")\n#set par(justify: true)\n\n"
        '#align(center)[#text(24pt)[A long thesis]]\n#pagebreak()\n#outline()\n#pagebreak()\n\n'
        + includes
        + '\n\n#bibliography("references.bib")\n'
    )
    includes = "\n".join("\\include{chapters/chapter%02d}" % (c + 1) for c in range(CHAPTERS))
    (latex / "main.tex").write_text(
        "\\documentclass[12pt]{report}\n\\usepackage{amsmath}\n\\usepackage{graphicx}\n"
        "\\title{A long thesis}\n\\author{Someone}\n\\begin{document}\n\\maketitle\n\\tableofcontents\n\n"
        + includes
        + "\n\n\\bibliographystyle{plain}\n\\bibliography{references}\n\\end{document}\n"
    )
    print("%d words, %d figures, %d references in %s" % (words, figure, SOURCES, folder))


if __name__ == "__main__":
    main()
