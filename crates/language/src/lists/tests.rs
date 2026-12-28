use super::*;

/// `|` stands for the caret.
fn enter(marked: &str, language: &str) -> Option<String> {
    let at = marked.find('|').expect("a caret");
    let text = marked.replacen('|', "", 1);
    let step = Lists::read(&text, language)?.enter(at)?;
    let touches = |it: &TextEdit| it.range.start <= at && at <= it.range.end;
    assert!(step.edits.iter().any(touches), "{marked}");
    let mut new = text.clone();
    let (place, more) = step.caret;
    let mut caret = place + more;
    for edit in step.edits.iter().rev() {
        new.replace_range(edit.range.clone(), &edit.new_text);
        if edit.range.start < place {
            caret = caret + edit.new_text.len() - edit.range.len();
        }
    }
    new.insert(caret, '|');
    Some(new)
}

#[track_caller]
fn check(language: &str, before: &str, after: &str) {
    assert_eq!(enter(before, language).as_deref(), Some(after), "{before}");
}

#[track_caller]
fn check_plain(language: &str, texts: &[&str]) {
    for text in texts {
        assert_eq!(enter(text, language), None, "{text}");
    }
}

#[test]
fn typst_items_go_on() {
    let check = |before, after| check("typst", before, after);
    check("- één|", "- één\n- |");
    check("+ a|\n\nb", "+ a\n+ |\n\nb");
    check("9. a|", "9. a\n10. |");
    check("/ Term: a|", "/ Term: a\n/ |");
    check("- a \n  - b |", "- a \n  - b \n  - |");
    check("\t- a|", "\t- a\n\t- |");
    // In the middle, and right behind the marker.
    check("- one| two\n- b", "- one\n- |two\n- b");
    check("- |a", "- \n- |a");
    // Of several lines.
    check("- a\n  b|\n  c", "- a\n  b\n- |\n  c");
    check("- a\n\n  b|", "- a\n\n  b\n- |");
    // Behind something that ended.
    check("- *a*|", "- *a*\n- |");
    check("- $a$|", "- $a$\n- |");
    check("- `a` |", "- `a` \n- |");
    check("- see #x|", "- see #x\n- |");
    check("- #f(a)|", "- #f(a)\n- |");
    check("- https://a.b|", "- https://a.b\n- |");
    // Inside of other things.
    check("#box[- a|]", "#box[- a\n     - |]");
    check("- + a|", "- + a\n  + |");
}

#[test]
fn typst_lists_end() {
    let check = |before, after| check("typst", before, after);
    check("- a\n- |", "- a\n|");
    check("- a\n-|", "- a\n|");
    check("+ a\n+ |  \n+ b", "+ a\n|\n+ b");
    check("1. a\n2. |", "1. a\n|");
    check("/ a: b\n/ |", "/ a: b\n|");
    check("#[\n  - a\n  - |\n]", "#[\n  - a\n  |\n]");
    // One level out first.
    check("- a\n  - b\n  - |", "- a\n  - b\n- |");
    check("3. a\n   - |\n", "3. a\n4. |\n");
    check("- a\n  + b\n    - |", "- a\n  + b\n  + |");
    check("- - |", "- |");
}

#[test]
fn typst_text_is_no_list() {
    check_plain(
        "typst",
        &[
            "|",
            "a - b|",
            "-a|",
            "a\n|- b",
            "a\n  |  - b",
            "- a\n  |",
            "- a\n  |b",
            "- a\n\nb|",
            "1|. a",
            "- $a|$",
            "- $a|",
            "- `a|`",
            "```\n- a|\n```",
            "// - a|",
            "- a // b|",
            "/* - a| */",
            "#{ - 1| }",
            "#(\n  - 1|\n)",
            "$ - a| $",
            "- *a|*",
            "- #box[a|]",
            "- #f(a|)",
            "/ Te|rm: a",
            "/ Term|",
            "\\- a|",
            "= a|",
            // It says something on the next line.
            "- |\n  a",
        ],
    );
}

#[test]
fn latex_items_go_on() {
    let check = |before: &str, after: &str| {
        for name in ["itemize", "enumerate", "compactitem", "enumerate*"] {
            let around = |text: &str| format!("\\begin{{{name}}}[x]\n{text}\n\\end{{{name}}}");
            check("latex", &around(before), &around(after));
        }
    };
    check("  \\item één|", "  \\item één\n  \\item |");
    check(
        "  \\item one| two\n  \\item b",
        "  \\item one\n  \\item |two\n  \\item b",
    );
    check("  \\item |a", "  \\item \n  \\item |a");
    check("\\item a\n  b|\n  c", "\\item a\n  b\n\\item |\n  c");
    check("\\item<1-> a|", "\\item<1-> a\n\\item |");
    check("\\item \\textbf{a}|", "\\item \\textbf{a}\n\\item |");
    check("\\item $a$|", "\\item $a$\n\\item |");
    check("\\item 5\\%|", "\\item 5\\%\n\\item |");
    check("\\item \\verb+a%+|", "\\item \\verb+a%+\n\\item |");
    check(
        "\\item a\n\\begin{verbatim}\n\\item\n\\end{verbatim}\nb|",
        "\\item a\n\\begin{verbatim}\n\\item\n\\end{verbatim}\nb\n\\item |",
    );
}

#[test]
fn latex_items_have_labels() {
    let check = |before: &str, after: &str| check("latex", before, after);
    check(
        "\\begin{description}\n  \\item[a] b|\n\\end{description}",
        "\\begin{description}\n  \\item[a] b\n  \\item[|]\n\\end{description}",
    );
    check(
        "\\begin{description}\n  \\item[a] b| c\n\\end{description}",
        "\\begin{description}\n  \\item[a] b\n  \\item[|] c\n\\end{description}",
    );
    check(
        "\\begin{description}\n  \\item[a] b\n  \\item[|]\n\\end{description}\n",
        "\\begin{description}\n  \\item[a] b\n\\end{description}\n|",
    );
    // An own sign for one item, and a list of a package.
    check(
        "\\begin{itemize}\n\\item[{]}] a|\n\\end{itemize}",
        "\\begin{itemize}\n\\item[{]}] a\n\\item |\n\\end{itemize}",
    );
    check(
        "\\begin{terms}\n\\item[a]|\n\\end{terms}",
        "\\begin{terms}\n\\item[a]\n\\item[|]\n\\end{terms}",
    );
}

#[test]
fn latex_lists_end() {
    let check = |before: &str, after: &str| check("latex", before, after);
    let list = "\\begin{itemize}\n  \\item a\n";
    for (before, after) in [
        // A line that is free is used, others stay below the caret.
        ("\\end{itemize}", "\\end{itemize}\n|"),
        ("\\end{itemize}\n", "\\end{itemize}\n|"),
        ("\\end{itemize}\n\n\nb", "\\end{itemize}\n|\n\nb"),
        ("\\end{itemize}\n\nb", "\\end{itemize}\n|\n\nb"),
        ("\\end{itemize}\nb", "\\end{itemize}\n|\nb"),
        ("\\end{itemize} b", "\\end{itemize}\n|b"),
        ("\\end{itemize} % b", "\\end{itemize} % b\n|"),
    ] {
        check(
            &format!("{list}  \\item |\n{before}"),
            &format!("{list}{after}"),
        );
    }
    check(
        "\\begin{itemize}\n  \\item a\n  \\item|\n\n\\end{itemize}",
        "\\begin{itemize}\n  \\item a\n\\end{itemize}\n|",
    );
    check(
        "\\begin{itemize}\\item a\\item |\\end{itemize}",
        "\\begin{itemize}\\item a\\end{itemize}\n|",
    );
    check(
        "\\begin{itemize}\\item a\\item |\n\\end{itemize}",
        "\\begin{itemize}\\item a\n\\end{itemize}\n|",
    );
}

#[test]
fn latex_lists_without_items_go_away() {
    let check = |before: &str, after: &str| check("latex", before, after);
    check(
        "a\n  \\begin{itemize}[nosep]\n    \\item |\n  \\end{itemize}\nb",
        "a\n  |\nb",
    );
    check("\\begin{itemize}\n  \\item |", "|");
    // Something would be lost.
    check_plain(
        "latex",
        &[
            "\\begin{itemize}\n\\small\n\\item |\n\\end{itemize}",
            "\\begin{itemize}\n\\item |\n\\end{itemize} b",
        ],
    );
}

#[test]
fn latex_lists_end_one_level_out() {
    let check = |before: &str, after: &str| check("latex", before, after);
    check(
        "\\begin{enumerate}\n  \\item a\n  \\begin{itemize}\n    \\item b\n    \\item |\n  \
         \\end{itemize}\n\\end{enumerate}",
        "\\begin{enumerate}\n  \\item a\n  \\begin{itemize}\n    \\item b\n  \
         \\end{itemize}\n  \\item |\n\\end{enumerate}",
    );
    check(
        "\\begin{enumerate}\n  \\item a\n  \\begin{itemize}\n    \\item |\n  \
         \\end{itemize}\n\\end{enumerate}",
        "\\begin{enumerate}\n  \\item a\n  \\item |\n\\end{enumerate}",
    );
}

#[test]
fn latex_lists_without_an_end_get_one() {
    let check = |before: &str, after: &str| check("latex", before, after);
    check(
        "\\begin{itemize}\n  \\item a\n  \\item |\n\ntext",
        "\\begin{itemize}\n  \\item a\n\\end{itemize}\n|\n\ntext",
    );
    check(
        "\\begin{document}\n\\begin{itemize}\n  \\item a\n  \\item |\n\\end{document}",
        "\\begin{document}\n\\begin{itemize}\n  \\item a\n\\end{itemize}\n|\n\\end{document}",
    );
    check(
        "{\\begin{itemize}\\item a\\item |}",
        "{\\begin{itemize}\\item a\n\\end{itemize}\n|}",
    );
}

#[test]
fn latex_text_is_no_list() {
    let list = |text| format!("\\begin{{itemize}}\n\\item a\n{text}\n\\end{{itemize}}");
    let inside = [
        "|",
        "|\\item b",
        "  |\\item b",
        "\\it|em b",
        "\\item[b|] c",
        "\\item| [b] c",
        "\\item[|] c",
        "\\item[b|",
        "\\item \\textbf{b|}",
        "\\item $b|$",
        "\\item \\[ b| \\]",
        "\\item \\verb+b|+",
        "% \\item b|",
        "\\item b % c|",
        "\\item \\begin{center} b| \\end{center}",
        "\\begin{verbatim}\n\\item b|\n\\end{verbatim}",
        "\\begin{lstlisting}\n- b|\n\\end{lstlisting}",
        "\\begin{equation}\nb|\n\\end{equation}",
        // More follows.
        "\\item |\n\\item b",
        "\\item |\n  b",
        "\\item |\n\n  b",
    ]
    .map(list);
    check_plain("latex", &inside.each_ref().map(String::as_str));
    check_plain(
        "latex",
        &[
            "a|",
            "\\item a|",
            "\\begin{itemize}|\n\\item a\n\\end{itemize}",
            "\\begin{itemize}\n\\item a\n\\end{itemize} b|",
            "\\begin{document}\n\\item a|\n\\end{document}",
            "% \\begin{itemize}\n\\item a|",
        ],
    );
    check_plain("text", &["- a|"]);
}

#[test]
fn no_caret_is_too_strange() {
    let latex = "é\\begin{itemize}[é]\n\\item<é\\item[é {]} é\\begin{description}\\item [é]\n\n \
         \\item\\end{itemize}é}\\verb+é\\begin{minted}{é}\\item\\é\\end{minted}\\item é%é\n\\item \n\
         {\\end{description}\\begin\\end{\\item\\";
    let typst = "é- é\n- - \n  + é\n    3. /é\n\t/ é: é\n  - #f(é[\n- é\n  ]\n+ $é #[- ]\n`- ";
    for (whole, language) in [(latex, "latex"), (typst, "typst")] {
        let ends = whole.char_indices().map(|it| it.0);
        for end in ends.chain([whole.len()]) {
            let text = &whole[..end];
            for at in (0..=end).filter(|it| text.is_char_boundary(*it)) {
                enter(&format!("{}|{}", &text[..at], &text[at..]), language);
            }
        }
    }
}
