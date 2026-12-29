use super::*;
use crate::Snippet;

/// The text after Tab at `|`, without the places. `None` if there is no code.
fn tab(marked: &str, language: &str) -> Option<String> {
    let offset = marked.find('|').unwrap();
    let text = marked.replacen('|', "", 1);
    let it = expand(BUILT_IN, &text, offset, language, Blocks::default)?;
    let new = Snippet::parse(&it.source).text;
    Some(format!(
        "{}{new}{}",
        &text[..it.range.start],
        &text[offset..]
    ))
}

#[test]
fn blocks_stand_alone_on_a_line() {
    for (text, expected) in [
        ("def|", "*Definition.* "),
        ("é\n  thm|  \nb", "é\n  *Theorem.*   \nb"),
        ("#f[\nque|\n]", "#f[\n*Question.* \n]"),
        ("a\r\ntodo|\r\nb", "a\r\n*To do.* \r\nb"),
    ] {
        assert_eq!(tab(text, "typst").as_deref(), Some(expected), "{text}");
    }
    for text in [
        "undef|",
        "a def|",
        "def| a",
        "de|f",
        "#def|",
        "- def|",
        "Def|",
        "|",
        "/*\ndef|\n*/",
        "```\ndef|\n```",
        "#{\ndef|\n}",
        "$\ndef|\n$",
        "ff|",
        "xsr|",
    ] {
        assert_eq!(tab(text, "typst"), None, "{text}");
    }
    let document = "\\documentclass{a}\n\\begin{document}\ndef|\n\\end{document}";
    assert_eq!(
        tab(document, "latex").unwrap(),
        "\\documentclass{a}\n\\begin{document}\n\\textbf{Definition.} \n\\end{document}"
    );
    for text in [
        "\\def|",
        "% def|",
        "\\documentclass{a}\ndef|\n\\begin{document}",
        "\\begin{verbatim}\ndef|\n\\end{verbatim}",
    ] {
        assert_eq!(tab(text, "latex"), None, "{text}");
    }
    assert_eq!(tab("def|", "bibtex"), None);
    assert_eq!(tab("def|", "text"), None);
}

#[test]
fn codes_in_formulas_stand_alone() {
    for (text, expected) in [
        ("$ff|$", "$frac(a, b)$"),
        ("$2ff|$", "$2 frac(a, b)$"),
        ("$x2ff|$", "$x2 frac(a, b)$"),
        ("$é + sq|$", "$é + sqrt(x)$"),
        ("$sum|$", "$sum_(i = 1)^(n) $"),
        ("$(sum|)$", "$(sum_(i = 1)^(n) )$"),
        ("$ x^ff| $", "$ x^(frac(a, b)) $"),
        ("$ frac(ff|, ) $", "$ frac(frac(a, b), ) $"),
    ] {
        assert_eq!(tab(text, "typst").as_deref(), Some(expected), "{text}");
    }
    for text in [
        "$off|$",
        "$ff|x$",
        "$ff|(x)$",
        "$sum|_1$",
        "$#ff|$",
        "$arrow.ff|$",
        "$\"ff|\"$",
        "$#f(ff|)$",
        "$a$ff|",
        "$ #[ff|] $",
        "$ff |$",
    ] {
        assert_eq!(tab(text, "typst"), None, "{text}");
    }
    for (text, expected) in [
        ("$ff|$", "$\\frac{a}{b}$"),
        ("\\[2ff|\\]", "\\[2\\frac{a}{b}\\]"),
        ("$\\alpha lim|$", "$\\alpha \\lim_{n \\to \\infty} $"),
        ("$x_sq|$", "$x_{\\sqrt{x}}$"),
        (
            "\\begin{align}\na \\\\ff|\n\\end{align}",
            "\\begin{align}\na \\\\\\frac{a}{b}\n\\end{align}",
        ),
    ] {
        assert_eq!(tab(text, "latex").as_deref(), Some(expected), "{text}");
    }
    for text in [
        "$\\ff|$",
        "$\\sum|$",
        "$xff|$",
        "$\\text{ff|}$",
        "$\\label{ff|}$",
        "ff|",
        "$\\frac{a}{b}$ ff|",
    ] {
        assert_eq!(tab(text, "latex"), None, "{text}");
    }
}

#[test]
fn powers_and_indices_need_something_to_add_to() {
    for (text, expected) in [
        ("$xsr|$", "$x^2$"),
        ("$2sr|$", "$2^2$"),
        ("$x sr|$", "$x^2$"),
        ("$alphacb|$", "$alpha^3$"),
        ("$(a + b)pw|$", "$(a + b)^()$"),
        ("$x_1sr|$", "$x_1^2$"),
        ("$x_(i)sr|$", "$x_(i)^2$"),
        ("$x^2ix|$", "$x^2_()$"),
        ("$x'sr|$", "$x'^2$"),
        ("$x^2 + ysr|$", "$x^2 + y^2$"),
        ("$x^(ysr|)$", "$x^(y^2)$"),
    ] {
        assert_eq!(tab(text, "typst").as_deref(), Some(expected), "{text}");
    }
    for text in [
        "$sr|$",
        "$+ sr|$",
        "$(sr|)$",
        "$x^2sr|$",
        "$x^(2)sr|$",
        "$x^2_1sr|$",
        "$x^frac(1, 2)sr|$",
        "$x_1ix|$",
        "$xsr|y$",
        "$x^sr|$",
    ] {
        assert_eq!(tab(text, "typst"), None, "{text}");
    }
    for (text, expected) in [
        ("$xsr|$", "$x^2$"),
        ("$\\alpha sr|$", "$\\alpha^2$"),
        ("$\\alphasr|$", "$\\alpha^2$"),
        ("$\\vec{v}sr|$", "$\\vec{v}^2$"),
        ("$x_{i}sr|$", "$x_{i}^2$"),
        ("$x^2 ysr|$", "$x^2 y^2$"),
        ("$x^23sr|$", "$x^23^2$"),
        ("$x_\\alpha sr|$", "$x_\\alpha^2$"),
    ] {
        assert_eq!(tab(text, "latex").as_deref(), Some(expected), "{text}");
    }
    for text in [
        "$\\sr|$",
        "$x^2sr|$",
        "$x^{2}sr|$",
        "$x^{2}_1sr|$",
        "$x^\\alpha sr|$",
        "$x^\\frac{1}{2}sr|$",
        "$x^\\sqrt[3]{2}sr|$",
        "$\\text{x sr|}$",
    ] {
        assert_eq!(tab(text, "latex"), None, "{text}");
    }
}

#[test]
fn chosen_codes_fit_where_they_go() {
    let insert = |code: &str, marked: &str, language| {
        let offset = marked.find('|').unwrap();
        let text = marked.replacen('|', "", 1);
        let code = BUILT_IN.iter().rfind(|it| it.code == code).unwrap();
        let code = code.insertion(&text, offset, language, &Blocks::default());
        let new = Snippet::parse(&code).text;
        format!("{}{new}{}", &text[..offset], &text[offset..])
    };
    assert_eq!(insert("ff", "a |b", "typst"), "a $frac(a, b)$b");
    assert_eq!(insert("ff", "$a|$", "typst"), "$a frac(a, b)$");
    assert_eq!(insert("ff", "$a|$", "latex"), "$a\\frac{a}{b}$");
    assert_eq!(insert("sr", "a |", "latex"), "a $x^2$");
    assert_eq!(insert("sr", "$y|$", "latex"), "$y^2$");
    assert_eq!(insert("sr", "$y + |$", "typst"), "$y + x^2$");
    assert_eq!(insert("pw", "|", "typst"), "$x^()$");
    assert_eq!(insert("todo", "|", "typst"), "*To do.* ");
}

#[test]
fn each_code_has_one_meaning_in_a_place() {
    let place = |it: &ShortCode| matches!(it.kind, Kind::Block(_));
    for (at, one) in BUILT_IN.iter().enumerate() {
        for other in &BUILT_IN[at + 1..] {
            assert!(one.code != other.code || place(one) != place(other));
        }
    }
}

/// The text after Tab at `|` with a code of the user's own.
fn tab_own(codes: &[(&str, Where, &str)], marked: &str, language: &str) -> Option<String> {
    let own = codes
        .iter()
        .map(|(code, place, text)| ShortCode::own(code, "", *place, text, text));
    let codes = with_built_in(own);
    let offset = marked.find('|').unwrap();
    let text = marked.replacen('|', "", 1);
    let it = expand(&codes, &text, offset, language, Blocks::default)?;
    let new = Snippet::parse(&it.source).text;
    Some(format!(
        "{}{new}{}",
        &text[..it.range.start],
        &text[offset..]
    ))
}

#[test]
fn own_codes_stand_as_words() {
    let codes = [
        ("eg", Where::Text, "for example"),
        ("->", Where::Anywhere, "TO"),
        ("eps", Where::Formula, "epsilon"),
        ("any", Where::Anywhere, "ALL"),
        ("2x", Where::Formula, "TWO"),
    ];
    for (text, expected) in [
        ("eg|", "for example"),
        ("See (eg| this", "See (for example this"),
        ("é eg|, b", "é for example, b"),
        ("a->|b", "aTOb"),
        ("$eps|$", "$epsilon$"),
        ("$3eps|$", "$3 epsilon$"),
        ("$x^eps|$", "$x^(epsilon)$"),
        ("$any|$ b", "$ALL$ b"),
        ("#let a = any|", "#let a = ALL"),
        ("$-2x|$", "$-TWO$"),
    ] {
        assert_eq!(
            tab_own(&codes, text, "typst").as_deref(),
            Some(expected),
            "{text}"
        );
    }
    for text in [
        "beg|",
        "1eg|",
        "eg|g",
        "eg|_1",
        "#eg|",
        "@eg|",
        "@sec:eg|",
        "= A <eg|>",
        "\\eg|",
        "pre-eg|",
        "$eg|$",
        "eps|",
        "$xeps|$",
        "$eps|_1$",
        "$12x|$",
        "-->|",
        "// any|",
        "#f(\"any|\")",
    ] {
        assert_eq!(tab_own(&codes, text, "typst"), None, "{text}");
    }
    // Also before the document, where packages are loaded.
    let preamble = "\\documentclass{a}\neg|\n\\begin{document}";
    assert!(tab_own(&codes, preamble, "latex").is_some());
    assert_eq!(
        tab_own(&codes, "a \\\\eg|", "latex").unwrap(),
        "a \\\\for example"
    );
    assert_eq!(
        tab_own(&codes, "$x_eps|$", "latex").unwrap(),
        "$x_{epsilon}$"
    );
    for text in ["\\eg|", "\\begin{any|}", "$\\label{any|}$"] {
        assert_eq!(tab_own(&codes, text, "latex"), None, "{text}");
    }
    assert_eq!(tab_own(&codes, "eg|", "text"), None);
}

#[test]
fn the_longest_own_code_counts_and_goes_before_those_of_ream() {
    let codes = [
        (">", Where::Text, "ONE"),
        ("->", Where::Text, "TWO"),
        ("f", Where::Text, "F"),
        ("ff", Where::Text, "FF"),
        ("def", Where::Text, "MINE"),
        ("xsr", Where::Formula, "OWN"),
        ("sum", Where::Text, "TOTAL"),
        ("thm", Where::Text, " "),
        ("", Where::Anywhere, "NOTHING"),
        ("a b", Where::Anywhere, "SPACE"),
    ];
    for (text, expected) in [
        ("a ->|", "a TWO"),
        ("a >|", "a ONE"),
        ("ff|", "FF"),
        ("$ff|$", "$frac(a, b)$"),
        ("def|", "MINE"),
        ("$xsr|$", "$OWN$"),
        ("$ysr|$", "$y^2$"),
        ("sum|", "TOTAL"),
        ("$sum|$", "$sum_(i = 1)^(n) $"),
        // Nothing of the user for this language.
        ("thm|", "*Theorem.* "),
    ] {
        assert_eq!(
            tab_own(&codes, text, "typst").as_deref(),
            Some(expected),
            "{text}"
        );
    }
    assert_eq!(tab_own(&codes, "|", "typst"), None);
    assert_eq!(tab_own(&codes, "a b|", "typst"), None);

    let names = |place, typst, language| {
        let own = ShortCode::own("sum", "", place, typst, "x");
        own.hidden(language).map(|it| &*it.name).collect::<Vec<_>>()
    };
    assert_eq!(names(Where::Text, "x", "typst"), ["Summary"]);
    assert_eq!(names(Where::Formula, "x", "typst"), ["Sum"]);
    assert_eq!(names(Where::Anywhere, "x", "typst"), ["Summary", "Sum"]);
    assert!(names(Where::Anywhere, "", "typst").is_empty());
    assert_eq!(names(Where::Text, "", "latex"), ["Summary"]);
}

#[test]
fn only_numbered_dollars_are_places() {
    for (text, expected, places) in [
        ("$x$", "$x$", 0),
        ("$$1$", "$$", 2),
        ("$${1:x}$ and $2", "$x$ and ", 3),
        ("a $0 b", "a  b", 1),
        ("$ x $ ${y} ${1 + 2}$ $", "$ x $ ${y} ${1 + 2}$ $", 0),
        ("\\$1 \\$x \\\\", "$1 \\$x \\\\", 0),
        ("$1 & $2 \\\\$3", " &  \\\\", 4),
        ("\\frac{$1}{${2:\\sqrt{b}}}", "\\frac{}{\\sqrt{b}}", 3),
        ("${1:\\}a} }", "\\}a }", 2),
        ("${1:a", "${1:a", 0),
        ("${1:f(${2:é})}", "f(é)", 3),
        ("{$1} {$1}", "{} {}", 2),
        ("$99999999999", "$99999999999", 0),
    ] {
        let snippet = Snippet::parse(&own::snippet(text));
        assert_eq!(snippet.text, expected, "{text}");
        assert_eq!(snippet.stops.len(), places, "{text}");
    }
    assert_eq!(shown("a $1 b ${2:c} $0"), "a … b c ");
    assert_eq!(shown("{$1} {$1}"), "{…} {…}");
}

#[test]
fn own_codes_from_the_list_fit_their_place() {
    let insert = |place, text: &str, language: &str| {
        let own = ShortCode::own("a", "", place, "T$1", "L$1");
        let at = text.find('|').unwrap();
        let code = own.insertion(&text.replace('|', ""), at, language, &Blocks::default());
        Snippet::parse(&code).text
    };
    assert_eq!(insert(Where::Formula, "|", "typst"), "$T$");
    assert_eq!(insert(Where::Formula, "$x^|$", "latex"), "{L}");
    assert_eq!(insert(Where::Text, "$2|$", "typst"), "T");
    assert_eq!(insert(Where::Anywhere, "|", "latex"), "L");
    assert_eq!(insert(Where::Anywhere, "$2|$", "typst"), " T");
}
