use std::collections::HashMap;

use super::*;

const TYPST: &str = "#let note-block(word, ..parts) = block(parts.pos().last())
#let definition = note-block.with(\"Definition\")
#let todo = note-block.with(\"To do\")
#let summary = \"no function\"";

const STYLE: &str = "% \\notebookblock{question}{Question}{000000}
\\newcommand{\\notebookblock}[3]{\\newenvironment{#1}[1][]{}{}}
\\notebookblock{definition}{Definition}{1F4E9C}
\\notebookblock{todo}{To do}{A8142B}";

fn find(files: &[(&str, &str)], file: &str, main: &str) -> Blocks {
    let files: HashMap<PathBuf, &str> = files
        .iter()
        .map(|(path, text)| (PathBuf::from(path), *text))
        .collect();
    let read = |path: &Path| files.get(path).map(|it| (*it).to_string());
    Blocks::find(&Origin {
        language: if file.ends_with(".typ") {
            "typst"
        } else {
            "latex"
        },
        file: Path::new(file),
        caret: files[Path::new(file)].len(),
        main: Path::new(main),
        project: Some(Path::new("/p")),
        read: &read,
    })
}

#[test]
fn blocks_of_a_typst_notebook() {
    for import in [
        "#import \"../notebook.typ\": *\n",
        "#import \"/notebook.typ\": definition, todo\n",
        "#import \"../more.typ\": *\n",
    ] {
        let files = [
            ("/p/a/note.typ", import),
            ("/p/notebook.typ", TYPST),
            ("/p/more.typ", "#import \"notebook.typ\": *"),
        ];
        let blocks = find(&files, "/p/a/note.typ", "/p/main.typ");
        let code = |it| blocks.code(it, "typst");
        assert_eq!(code(Block::Definition), "#definition[$1][\n  $0\n]");
        assert_eq!(code(Block::Todo), "#todo[\n  $0\n]");
        assert_eq!(code(Block::Summary), "*Summary.* $0");
    }
}

#[test]
fn other_typst_documents() {
    let plain = [
        "",
        "#import \"gone.typ\": *",
        "#import \"@preview/theorems:1.0.0\": *",
        "#import \"notebook.typ\"",
        "#import \"notebook.typ\": todo",
        "#import \"note.typ\": *",
        "#let definition = 5",
        "#let definition(a, b) = a",
        "#let definition(name: none) = name",
        "// #let definition(a) = a",
        "#import \"notebook.typ\": *\n#let definition = 5",
    ];
    for text in plain {
        let files = [("/p/note.typ", text), ("/p/notebook.typ", TYPST)];
        let blocks = find(&files, "/p/note.typ", "/p/note.typ");
        let code = blocks.code(Block::Definition, "typst");
        assert_eq!(code, "*Definition.* $0", "{text}");
    }
    for text in [
        "#let definition(it) = it",
        "#let definition(title: none, it) = it",
        "#let definition(..parts) = parts.pos().last()",
        "#let definition = box.with(width: 5cm)",
    ] {
        let blocks = find(&[("/p/note.typ", text)], "/p/note.typ", "/p/note.typ");
        let code = blocks.code(Block::Definition, "typst");
        assert_eq!(code, "#definition[\n  $0\n]", "{text}");
    }
}

#[test]
fn names_count_only_below_their_definition() {
    let text = "\n#let definition(it) = it";
    let read = |_: &Path| Some(text.to_string());
    let find = |caret| {
        Blocks::find(&Origin {
            language: "typst",
            file: Path::new("/a.typ"),
            caret,
            main: Path::new("/a.typ"),
            project: None,
            read: &read,
        })
    };
    assert_eq!(find(0), Blocks::default());
    assert_ne!(find(text.len()), Blocks::default());
}

#[test]
fn blocks_of_a_latex_notebook() {
    for main in [
        "\\documentclass{report}\n\\usepackage{xcolor, notebook}\n\\begin{document}",
        "\\documentclass{report}\n\\input{preamble}\n\\begin{document}",
    ] {
        let files = [
            ("/p/a/note.tex", "\\section{A}\n"),
            ("/p/main.tex", main),
            ("/p/preamble.tex", "\\usepackage{notebook}"),
            ("/p/notebook.sty", STYLE),
        ];
        let blocks = find(&files, "/p/a/note.tex", "/p/main.tex");
        let code = |it| blocks.code(it, "latex");
        assert_eq!(
            code(Block::Definition),
            "\\begin{definition}[$1]\n  $0\n\\end{definition}"
        );
        assert_eq!(code(Block::Todo), "\\begin{todo}\n  $0\n\\end{todo}");
        // It is only in a comment there.
        assert_eq!(code(Block::Question), "\\textbf{Question.} $0");
    }
}

#[test]
fn other_latex_documents() {
    for (preamble, is_own) in [
        ("", false),
        ("\\usepackage{notebook}", false),
        ("\\input{main}", false),
        ("\\newtheorem{definition}{Definition}[section]", true),
        ("\\newtheorem*{definition}{Definition}", true),
        ("\\declaretheorem[style=plain]{definition}", true),
        ("\\newenvironment{definition}{}{}", true),
        ("\\newenvironment{definition}[1][]{}{}", true),
        ("\\newenvironment{definition}[1]{}{}", false),
        ("\\documentclass{beamer}", true),
        ("\\begin{document}\\newtheorem{definition}{D}", false),
    ] {
        let blocks = find(&[("/p/main.tex", preamble)], "/p/main.tex", "/p/main.tex");
        let expected = if is_own {
            "\\begin{definition}\n  $0\n\\end{definition}"
        } else {
            "\\textbf{Definition.} $0"
        };
        let code = blocks.code(Block::Definition, "latex");
        assert_eq!(code, expected, "{preamble}");
    }
}
