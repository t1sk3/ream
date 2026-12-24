//! Every created table compiles: Typst with the built-in compiler, always;
//! LaTeX with an installed LaTeX, like the other LaTeX tests:
//! `cargo test --workspace --test latex -- --ignored`.

use std::{env, fs};

use ream_creators::{
    Language,
    diagram::{Arrow, Dash, Diagram, Edge, Node, Shape, Start},
    figure::{self, Crop, Figure, Panel},
    imports,
    listing::{Kind as ListingKind, Listing},
    page::{self, Font, Line, PageDesign, Spacing, TitlePage},
    plot::{Data, Kind, LineStyle, Look, Mark, Plot, Range, Series},
    slides::{Deck, Layout, Slide},
    table::{Align, Fill, Lines, Span, Table},
    write,
};
use ream_typeset::{
    latex::{Builder, Cancel, Engine, Trust},
    typst::Compiler,
};

/// Builds as in the user's own projects, where Tectonic may run.
fn own_builder(folder: &std::path::Path, main: &std::path::Path) -> Builder {
    let builder = Builder::new(folder, main).unwrap();
    builder.set_trust(Trust {
        lualatex: true,
        ..Trust::default()
    });
    builder
}

const SIGNS: &str = "50% & $5 #1 *a* _b_ {c} ~d ^e \\f [g] <h> @i =j -k +l /m 'n' \"o\"";

fn tables() -> Vec<Table> {
    let mut full = Table::new(3, 3);
    full.rows = vec![
        vec!["Method".into(), "Score".into(), "Notes".into()],
        vec!["Ours".into(), "0.93".into(), SIGNS.into()],
        vec!["Theirs".into()],
    ];
    full.align = vec![Align::Left, Align::Right, Align::Center];
    full.caption = format!("Results with {SIGNS}");
    full.label = "tab:results".into();
    let mut plain = Table::new(2, 2);
    plain.header_rows = 0;
    let mut headers = Table::new(4, 2);
    headers.header_rows = 2;
    headers.caption = "Two header rows".into();
    // Numbers at their point with the signs of other languages.
    let mut commas = Table::new(4, 3);
    commas.rows = vec![
        vec!["Region".into(), "Mean".into(), "Total".into()],
        vec!["North".into(), "0,62".into(), "1,234.5".into()],
        vec!["South".into(), "1.234,5".into(), "12".into()],
        vec!["East".into(), "-3".into(), "0.5".into()],
    ];
    commas.align = vec![Align::Left, Align::Decimal, Align::Decimal];
    vec![
        full,
        plain,
        headers,
        merged(Lines::Booktabs),
        merged(Lines::Grid),
        long(),
        commas,
    ]
}

/// Merged and coloured cells, numbers at their decimal point, a fixed
/// width and notes.
fn merged(lines: Lines) -> Table {
    let mut table = Table::new(5, 4);
    table.rows = vec![
        vec![
            "Group".into(),
            "Results".into(),
            "".into(),
            "Comment".into(),
        ],
        vec![
            "A".into(),
            "1.5".into(),
            "12.25".into(),
            "A long comment that wraps in its column".into(),
        ],
        vec!["".into(), "-3".into(), "n/a".into(), SIGNS.into()],
        vec!["B".into(), "100.125".into(), "0.5".into(), "".into()],
        vec!["C".into(), "".into(), "7".into(), "".into()],
    ];
    table.align = vec![Align::Left, Align::Decimal, Align::Decimal, Align::Center];
    table.widths = vec![None, None, None, Some(3.5)];
    table.spans = vec![
        Span {
            row: 0,
            column: 1,
            rows: 1,
            columns: 2,
        },
        Span {
            row: 1,
            column: 0,
            rows: 2,
            columns: 1,
        },
        Span {
            row: 3,
            column: 2,
            rows: 2,
            columns: 2,
        },
    ];
    table.fills = vec![
        Fill {
            row: 0,
            column: 1,
            color: "#ffeeaa".into(),
        },
        Fill {
            row: 4,
            column: 0,
            color: "aaccff".into(),
        },
    ];
    table.lines = lines;
    table.notes = format!("Source: a survey. {SIGNS}");
    table.caption = "Merged".into();
    table
}

/// Over several pages, with a caption and notes.
fn long() -> Table {
    let mut table = Table::new(0, 2);
    table.rows = (0..120)
        .map(|it| vec![format!("Row {it}"), format!("{}", it * 7)])
        .collect();
    table.long = true;
    table.caption = "Long".into();
    table.notes = "Numbers made up.".into();
    table
}

#[test]
fn tables_compile_in_typst() {
    for table in tables() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::create_dir(root.join("tables")).unwrap();
        let written = write(&table, Language::Typst, "../packages.typ").unwrap();
        fs::write(root.join("tables/table.typ"), &written.text).unwrap();
        let main = root.join("main.typ");
        let reference = if table.label.is_empty() {
            ""
        } else {
            "See @tab:results.\n"
        };
        fs::write(&main, format!("{reference}#include \"tables/table.typ\"\n")).unwrap();
        let output = Compiler::new(&root, &main).unwrap().compile(&[]);
        assert!(
            output.pdf.is_some(),
            "{:?}\n{}",
            output.problems,
            written.text
        );
    }
}

#[test]
fn linked_tables_read_their_file_in_typst() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("created/tables")).unwrap();
    fs::write(root.join("data.csv"), "Name,Score\nOurs,0.93\n\"A, B\",1\n").unwrap();
    let mut table = Table::new(1, 2);
    table.source = "../../data.csv".into();
    table.caption = "Linked".into();
    let written = write(&table, Language::Typst, "../packages.typ").unwrap();
    assert!(written.code.lost.is_empty());
    fs::write(root.join("created/tables/linked.typ"), &written.text).unwrap();
    let main = root.join("main.typ");
    fs::write(&main, "#include \"created/tables/linked.typ\"\n").unwrap();
    let output = Compiler::new(&root, &main).unwrap().compile(&[]);
    assert!(
        output.pdf.is_some(),
        "{:?}\n{}",
        output.problems,
        written.text
    );

    // A file with fewer rows than the header still works.
    fs::write(root.join("data.csv"), "").unwrap();
    let output = Compiler::new(&root, &main).unwrap().compile(&[]);
    assert!(output.pdf.is_some(), "{:?}", output.problems);
}

/// Spreadsheets in many languages, such as Dutch or German, separate cells
/// with semicolons, as the decimal point is a comma.
#[test]
fn linked_tables_with_semicolons_read_their_cells_in_typst() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("created/tables")).unwrap();
    fs::write(root.join("data.csv"), "Name;Score\nOurs;0,93\nTheirs;1,5\n").unwrap();
    let mut table = Table::new(1, 2);
    table.source = "../../data.csv".into();
    table.delimiter = ";".into();
    let written = write(&table, Language::Typst, "../packages.typ").unwrap();
    assert!(
        written.text.contains("delimiter: \";\""),
        "{}",
        written.text
    );
    fs::write(root.join("created/tables/linked.typ"), &written.text).unwrap();
    let main = root.join("main.typ");
    fs::write(&main, "#include \"created/tables/linked.typ\"\n").unwrap();
    let output = Compiler::new(&root, &main).unwrap().compile(&[]);
    let pdf = output.pdf.expect("compiles");
    let text = ream_typeset::pdf::Document::open(std::sync::Arc::new(pdf))
        .unwrap()
        .text(0)
        .unwrap();
    assert!(text.contains("0,93") && text.contains("Theirs"), "{text}");
    assert!(!text.contains(';'), "cells were not split: {text}");
}

/// The example of the guide to Stata and Excel: saved by Excel as "CSV
/// UTF-8" with a decimal comma, so with semicolons and a byte order mark.
#[test]
fn linked_tables_read_a_csv_file_from_excel_in_typst() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("created/tables")).unwrap();
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/how-to/examples/stata-and-excel/data/survey-semicolons.csv");
    fs::copy(example, root.join("survey.csv")).unwrap();
    let mut table = Table::new(1, 3);
    table.source = "../../survey.csv".into();
    table.delimiter = ";".into();
    table.align = vec![Align::Left, Align::Right, Align::Decimal];
    let written = write(&table, Language::Typst, "../packages.typ").unwrap();
    fs::write(root.join("created/tables/survey.typ"), &written.text).unwrap();
    let main = root.join("main.typ");
    fs::write(&main, "#include \"created/tables/survey.typ\"\n").unwrap();
    let output = Compiler::new(&root, &main).unwrap().compile(&[]);
    let pdf = output.pdf.expect("compiles");
    let text = ream_typeset::pdf::Document::open(std::sync::Arc::new(pdf))
        .unwrap()
        .text(0)
        .unwrap();
    assert!(text.contains("Region") && text.contains("0,62"), "{text}");
    assert!(!text.contains(';'), "{text}");
}

#[test]
#[ignore = "needs LaTeX"]
fn tables_compile_in_latex() {
    let tectonic = env::var_os("REAM_TECTONIC").map(|path| Engine::Tectonic {
        program: path.into(),
        biber: None,
    });
    for engine in [Engine::Latexmk(None)].into_iter().chain(tectonic) {
        for table in tables() {
            let folder = tempfile::tempdir().unwrap();
            fs::create_dir(folder.path().join("tables")).unwrap();
            let written = write(&table, Language::Latex, "").unwrap();
            fs::write(folder.path().join("tables/table.tex"), &written.text).unwrap();
            let main = "\\documentclass{article}\n\\begin{document}\nSee \\ref{tab:results}.\n\
                        \\input{tables/table}\n\\end{document}\n";
            let plan = imports::latex::plan(main, &written.code.needs, &|_| None);
            let main_text = imports::latex::apply(main, &plan);
            let main = folder.path().join("main.tex");
            fs::write(&main, &main_text).unwrap();
            let output = own_builder(folder.path(), &main)
                .build(&engine, &Cancel::default())
                .unwrap()
                .unwrap();
            let log = tail(&output);
            let errors: Vec<_> = output.problems.iter().filter(|it| it.is_error).collect();
            assert!(
                output.pdf.is_some() && errors.is_empty(),
                "{errors:?}\n{log}\n{main_text}\n{}",
                written.text
            );
        }
    }
}

/// Every shape, arrow and line, with colour, thickness, bends, a loop, a
/// formula, two lines of text and signs.
fn diagram() -> Diagram {
    let shapes = [
        Shape::Rectangle,
        Shape::Rounded,
        Shape::Circle,
        Shape::Ellipse,
        Shape::Diamond,
        Shape::Text,
    ];
    let nodes = shapes
        .iter()
        .enumerate()
        .map(|(index, shape)| Node {
            id: index as u32 * 10,
            x: (index % 3) as f32,
            y: (index / 3) as f32 * 1.5,
            text: if index == 0 {
                format!("Start\n{SIGNS}")
            } else {
                format!("Step {index}")
            },
            shape: *shape,
            fill: (index == 1).then(|| "#d6e6ff".to_owned()),
            thick: index == 2,
        })
        .collect();
    let arrows = [Arrow::Forward, Arrow::Back, Arrow::Both, Arrow::None];
    let dashes = [Dash::Solid, Dash::Dashed, Dash::Dotted];
    let mut edges: Vec<_> = (0..5)
        .map(|index| Edge {
            from: index * 10,
            to: (index + 1) * 10,
            text: if index == 2 {
                // A formula that reads the same in both languages.
                "yes, $x^2$".into()
            } else {
                String::new()
            },
            arrow: arrows[index as usize % 4],
            bend: if index == 3 { 30.0 } else { 0.0 },
            dash: dashes[index as usize % 3],
            thick: index == 1,
        })
        .collect();
    edges.push(Edge {
        from: 40,
        to: 40,
        text: "again".into(),
        arrow: Arrow::Forward,
        bend: 0.0,
        dash: Dash::Solid,
        thick: false,
    });
    Diagram {
        nodes,
        edges,
        caption: format!("A flow with {SIGNS}"),
        label: "fig:flow".into(),
        ..Diagram::default()
    }
}

#[test]
fn diagrams_compile_in_typst() {
    for diagram in [diagram(), Diagram::default()]
        .into_iter()
        .chain(Start::ALL.map(Start::diagram))
    {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("created/diagrams")).unwrap();
        let written = write(&diagram, Language::Typst, "../packages.typ").unwrap();
        assert!(written.code.lost.is_empty(), "{:?}", written.code.lost);
        let packages = imports::typst::update(None, &written.code.needs, &[]);
        fs::write(root.join("created/packages.typ"), packages).unwrap();
        fs::write(root.join("created/diagrams/flow.typ"), &written.text).unwrap();
        let main = root.join("main.typ");
        fs::write(&main, "#include \"created/diagrams/flow.typ\"\n").unwrap();
        let output = Compiler::new(&root, &main).unwrap().compile(&[]);
        assert!(
            output.pdf.is_some(),
            "{:?}\n{}",
            output.problems,
            written.text
        );
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn diagrams_compile_in_latex() {
    let tectonic = env::var_os("REAM_TECTONIC").map(|path| Engine::Tectonic {
        program: path.into(),
        biber: None,
    });
    for engine in [Engine::Latexmk(None)].into_iter().chain(tectonic) {
        for diagram in [diagram(), Diagram::default()]
            .into_iter()
            .chain(Start::ALL.map(Start::diagram))
        {
            let folder = tempfile::tempdir().unwrap();
            fs::create_dir(folder.path().join("figures")).unwrap();
            let written = write(&diagram, Language::Latex, "").unwrap();
            fs::write(folder.path().join("figures/flow.tex"), &written.text).unwrap();
            let main = "\\documentclass{article}\n\\begin{document}\nSee \\ref{fig:flow}.\n\\input{figures/flow}\n\\end{document}\n";
            let plan = imports::latex::plan(main, &written.code.needs, &|_| None);
            let main_text = imports::latex::apply(main, &plan);
            let main = folder.path().join("main.tex");
            fs::write(&main, &main_text).unwrap();
            let output = own_builder(folder.path(), &main)
                .build(&engine, &Cancel::default())
                .unwrap()
                .unwrap();
            let log = tail(&output);
            let errors: Vec<_> = output.problems.iter().filter(|it| it.is_error).collect();
            assert!(
                output.pdf.is_some() && errors.is_empty(),
                "{errors:?}\n{log}\n{main_text}\n{}",
                written.text
            );
        }
    }
}

/// Data with a header, and a column of errors.
const CSV: &str = "time,value,error\n0,1,0.1\n1,2.5,0.2\n2,,0.1\n3,4.5,0.3\n4,8,0.2\n";

/// Every kind of series, from a file and from formulas, with a log scale,
/// ranges, colours, a legend and signs.
fn plots() -> Vec<Plot> {
    let file = |kind: Kind, error: Option<usize>| Series {
        kind,
        data: Data::File {
            path: "../../data.csv".into(),
            x: 0,
            y: 1,
            error,
            header: true,
            delimiter: ',',
        },
        label: format!("{kind:?} with {SIGNS}"),
        color: (kind == Kind::Bars).then(|| "#d62728".to_owned()),
        bins: 4,
        look: Default::default(),
    };
    let mut full = Plot {
        series: Kind::ALL.iter().map(|it| file(*it, None)).collect(),
        title: format!("All of {SIGNS}"),
        x_label: "Time (s)".into(),
        y_label: "Value $v$".into(),
        caption: format!("A plot with {SIGNS}"),
        label: "fig:plot".into(),
        ..Plot::default()
    };
    full.series.push(file(Kind::Both, Some(2)));
    let formulas = Plot {
        series: vec![
            Series::formula("x^2 - 2x", -1.0, 3.0),
            Series::formula("sin(2pi x) + atan(x)", -1.0, 3.0),
            Series {
                kind: Kind::Histogram,
                ..Series::formula("exp(-x^2)", -2.0, 2.0)
            },
            Series {
                kind: Kind::Both,
                look: Look {
                    mark: Some(Mark::Star),
                    mark_size: Some(6.0),
                    line_width: Some(1.5),
                    line_style: LineStyle::DashDotted,
                    smooth: true,
                },
                ..Series::formula("x / 2", -1.0, 3.0)
            },
        ],
        y_log: false,
        x_range: Range {
            min: Some(-1.0),
            max: None,
        },
        ..Plot::default()
    };
    let log = Plot {
        series: vec![Series::formula("10^x", 0.0, 3.0)],
        y_log: true,
        y_range: Range {
            min: Some(0.5),
            max: Some(2000.0),
        },
        ..Plot::default()
    };
    let bare = Plot {
        series: vec![Series {
            data: Data::File {
                path: "../../bare.csv".into(),
                x: 0,
                y: 1,
                error: None,
                header: false,
                delimiter: ';',
            },
            ..Series::formula("x", 0.0, 1.0)
        }],
        ..Plot::default()
    };
    vec![full, formulas, log, bare]
}

/// A project with the data files, the plot and a main file that includes it.
fn plot_project(plot: &Plot, language: Language) -> (tempfile::TempDir, String, String) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("created/plots")).unwrap();
    fs::write(root.join("data.csv"), CSV).unwrap();
    fs::write(root.join("bare.csv"), "1;2\n2;3\n3;5\n").unwrap();
    let packages = if language == Language::Typst {
        "../packages.typ"
    } else {
        ""
    };
    let written = write(plot, language, packages).unwrap();
    assert!(written.code.lost.is_empty(), "{:?}", written.code.lost);
    let main = match language {
        Language::Typst => {
            let packages = imports::typst::update(None, &written.code.needs, &[]);
            fs::write(root.join("created/packages.typ"), packages).unwrap();
            fs::write(root.join("created/plots/plot.typ"), &written.text).unwrap();
            "#include \"created/plots/plot.typ\"\n".to_owned()
        }
        Language::Latex => {
            fs::write(root.join("created/plots/plot.tex"), &written.text).unwrap();
            let main = "\\documentclass{article}\n\\begin{document}\nSee \\ref{fig:plot}.\n\\input{created/plots/plot}\n\\end{document}\n";
            let plan = imports::latex::plan(main, &written.code.needs, &|_| None);
            imports::latex::apply(main, &plan)
        }
    };
    (folder, main, written.text)
}

#[test]
fn plots_compile_in_typst() {
    for plot in plots() {
        let (folder, main_text, text) = plot_project(&plot, Language::Typst);
        let root = folder.path().canonicalize().unwrap();
        let main = root.join("main.typ");
        fs::write(&main, &main_text).unwrap();
        let output = Compiler::new(&root, &main).unwrap().compile(&[]);
        assert!(output.pdf.is_some(), "{:?}\n{text}", output.problems);
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn plots_compile_in_latex() {
    let tectonic = env::var_os("REAM_TECTONIC").map(|path| Engine::Tectonic {
        program: path.into(),
        biber: None,
    });
    for engine in [Engine::Latexmk(None)].into_iter().chain(tectonic) {
        for plot in plots() {
            let (folder, main_text, text) = plot_project(&plot, Language::Latex);
            let main = folder.path().join("main.tex");
            fs::write(&main, &main_text).unwrap();
            let output = own_builder(folder.path(), &main)
                .build(&engine, &Cancel::default())
                .unwrap()
                .unwrap();
            let log = tail(&output);
            let errors: Vec<_> = output.problems.iter().filter(|it| it.is_error).collect();
            assert!(
                output.pdf.is_some() && errors.is_empty(),
                "{errors:?}\n{log}\n{main_text}\n{text}"
            );
        }
    }
}

/// 1.5 asks that a plot of 10,000 rows stays quick to edit. Changed, it
/// compiles again in tens of milliseconds; the bound leaves room for slow
/// machines.
#[test]
fn a_plot_of_ten_thousand_rows_stays_quick() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("created/plots")).unwrap();
    let mut csv = String::from("x,y\n");
    for at in 0..10_000 {
        let x = f64::from(at) * 0.01;
        csv += &format!("{x},{}\n", x.sin());
    }
    fs::write(root.join("data.csv"), csv).unwrap();
    let mut plot = Plot {
        series: vec![Series {
            data: Data::File {
                path: "../../data.csv".into(),
                x: 0,
                y: 1,
                error: None,
                header: true,
                delimiter: ',',
            },
            ..Series::formula("x", 0.0, 1.0)
        }],
        ..Plot::default()
    };
    let main = root.join("main.typ");
    fs::write(&main, "#include \"created/plots/p.typ\"\n").unwrap();
    let plot_file = root.join("created/plots/p.typ");
    let mut compiler = None;
    for title in ["First", "Second"] {
        plot.title = title.into();
        let written = write(&plot, Language::Typst, "../packages.typ").unwrap();
        let packages = imports::typst::update(None, &written.code.needs, &[]);
        fs::write(root.join("created/packages.typ"), packages).unwrap();
        let compiler = compiler.get_or_insert_with(|| Compiler::new(&root, &main).unwrap());
        let start = std::time::Instant::now();
        let output = compiler.compile(&[(plot_file.clone(), written.text)]);
        assert!(output.pdf.is_some(), "{:?}", output.problems);
        if title == "Second" {
            let took = start.elapsed();
            assert!(took.as_secs_f64() < 3.0, "{took:?}");
        }
    }
}

/// Four pictures, cropped and drawn on, and one by itself.
fn figures() -> Vec<Figure> {
    let mut four = Figure {
        caption: format!("Four views {SIGNS}"),
        label: "fig:figure".into(),
        ..Figure::default()
    };
    for name in ["north", "east", "south", "west"] {
        let mut panel = Panel::new(&format!("../../pictures/{name}.png"));
        panel.caption = format!("{name} {SIGNS}");
        panel.label = format!("fig:{name}");
        four.panels.push(panel);
    }
    four.panels[1].crop = Crop {
        left: 0.1,
        top: 0.2,
        right: 0.3,
        bottom: 0.05,
    };
    four.panels[2].marks = vec![
        figure::Mark::Arrow {
            from: [0.1, 0.1],
            to: [0.6, 0.7],
            color: None,
        },
        figure::Mark::Text {
            at: [0.7, 0.2],
            text: SIGNS.into(),
            color: Some("#0000ff".into()),
        },
    ];
    four.panels[3].crop.left = 0.2;
    four.panels[3].marks = four.panels[2].marks.clone();
    let one = Figure {
        panels: vec![Panel::new("../../pictures/north.png")],
        width: 0.6,
        label: "fig:figure".into(),
        ..Figure::default()
    };
    vec![four, one]
}

fn figure_project(figure: &Figure, language: Language) -> (tempfile::TempDir, String, String) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("created/figures")).unwrap();
    fs::create_dir_all(root.join("pictures")).unwrap();
    let picture = fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/picture.png"
    ))
    .unwrap();
    for name in ["north", "east", "south", "west"] {
        fs::write(root.join(format!("pictures/{name}.png")), &picture).unwrap();
    }
    let written = write(figure, language, "../packages.typ").unwrap();
    assert!(written.code.lost.is_empty(), "{:?}", written.code.lost);
    let several = figure.panels.len() > 1;
    let main = match language {
        Language::Typst => {
            fs::write(root.join("created/figures/figure.typ"), &written.text).unwrap();
            let part = if several { " and @fig:east" } else { "" };
            format!("See @fig:figure{part}.\n#include \"created/figures/figure.typ\"\n")
        }
        Language::Latex => {
            fs::write(root.join("created/figures/figure.tex"), &written.text).unwrap();
            let part = if several { " and \\ref{fig:east}" } else { "" };
            let main = format!(
                "\\documentclass{{article}}\n\\begin{{document}}\nSee \\ref{{fig:figure}}{part}.\n\\input{{created/figures/figure}}\n\\end{{document}}\n"
            );
            let plan = imports::latex::plan(&main, &written.code.needs, &|_| None);
            imports::latex::apply(&main, &plan)
        }
    };
    (folder, main, written.text)
}

#[test]
fn figures_compile_in_typst() {
    for figure in figures() {
        let (folder, main_text, text) = figure_project(&figure, Language::Typst);
        let root = folder.path().canonicalize().unwrap();
        let main = root.join("main.typ");
        fs::write(&main, &main_text).unwrap();
        let output = Compiler::new(&root, &main).unwrap().compile(&[]);
        let problems: Vec<_> = output.problems.iter().collect();
        assert!(
            output.pdf.is_some() && problems.is_empty(),
            "{problems:?}\n{text}"
        );
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn figures_compile_in_latex() {
    let tectonic = env::var_os("REAM_TECTONIC").map(|path| Engine::Tectonic {
        program: path.into(),
        biber: None,
    });
    for engine in [Engine::Latexmk(None)].into_iter().chain(tectonic) {
        for figure in figures() {
            let (folder, main_text, text) = figure_project(&figure, Language::Latex);
            let main = folder.path().join("main.tex");
            fs::write(&main, &main_text).unwrap();
            let output = own_builder(folder.path(), &main)
                .build(&engine, &Cancel::default())
                .unwrap()
                .unwrap();
            let log = tail(&output);
            let errors: Vec<_> = output.problems.iter().filter(|it| it.is_error).collect();
            assert!(
                output.pdf.is_some() && errors.is_empty(),
                "{errors:?}\n{log}\n{main_text}\n{text}"
            );
        }
    }
}

/// Code with marks, accents and signs, code that LaTeX cannot colour,
/// and algorithms with formulas, marks and their own first number.
fn listings() -> Vec<Listing> {
    let python = Listing {
        text: "def squares(n):\n    # café, schön\n    return [i * i for i in range(n)]\n\nprint(squares(4))\n".into(),
        marked: "2-3".into(),
        caption: format!("Squares {SIGNS}"),
        label: "lst:squares".into(),
        ..Listing::default()
    };
    let rust = Listing {
        language: "rust".into(),
        text: "fn main() {\n\tprintln!(\"{}\", 1 + 1); // \\end{lstlisting}\n}".into(),
        numbers: false,
        marked: "2".into(),
        ..Listing::default()
    };
    let plain = Listing {
        language: String::new(),
        text: SIGNS.into(),
        first: 10,
        ..Listing::default()
    };
    let algorithm = Listing {
        kind: ListingKind::Algorithm,
        text: "m = $-infinity$\nfor each $x$ in $A$ do\n  if $x > m$ then\n    m = x\n  end if\nend for\nreturn m\n".into(),
        marked: "4".into(),
        caption: "Find the largest".into(),
        label: "alg:largest".into(),
        ..Listing::default()
    };
    let steps = Listing {
        kind: ListingKind::Algorithm,
        text: format!("repeat\n\tread {SIGNS}\nuntil done"),
        numbers: false,
        first: 3,
        ..Listing::default()
    };
    vec![python, rust, plain, algorithm, steps]
}

/// Keeps the PDF to look at, if `REAM_KEEP_PDF` names a folder.
/// The end of what latexmk printed and of LaTeX's log, for a failure that
/// the problems do not explain, as on a machine of CI.
fn tail(output: &ream_typeset::Output) -> String {
    let last = |text: &Option<String>| {
        let lines: Vec<&str> = text.as_deref().unwrap_or_default().lines().collect();
        lines[lines.len().saturating_sub(40)..].join("\n")
    };
    format!(
        "--- console ---\n{}\n--- log ---\n{}",
        last(&output.console),
        last(&output.log)
    )
}

fn keep(pdf: &[u8], name: &str) {
    if let Some(folder) = env::var_os("REAM_KEEP_PDF") {
        fs::write(std::path::Path::new(&folder).join(name), pdf).unwrap();
    }
}

#[test]
fn listings_compile_in_typst() {
    for (index, listing) in listings().into_iter().enumerate() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("created/listings")).unwrap();
        let mut listing = listing;
        if listing.kind == ListingKind::Algorithm {
            // Typst writes formulas its own way.
            listing.text = listing.text.replace("-infinity", "-oo");
        }
        let written = write(&listing, Language::Typst, "../packages.typ").unwrap();
        assert!(written.code.lost.is_empty(), "{:?}", written.code.lost);
        fs::write(root.join("created/listings/code.typ"), &written.text).unwrap();
        let main = root.join("main.typ");
        let reference = if listing.label.is_empty() {
            String::new()
        } else {
            format!("See @{}.\n", listing.label)
        };
        fs::write(
            &main,
            format!("{reference}#include \"created/listings/code.typ\"\n"),
        )
        .unwrap();
        let output = Compiler::new(&root, &main).unwrap().compile(&[]);
        let pdf = output
            .pdf
            .unwrap_or_else(|| panic!("{:?}\n{}", output.problems, written.text));
        keep(&pdf, &format!("listing-{index}.pdf"));
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn listings_compile_in_latex() {
    let tectonic = env::var_os("REAM_TECTONIC").map(|path| Engine::Tectonic {
        program: path.into(),
        biber: None,
    });
    for engine in [Engine::Latexmk(None)].into_iter().chain(tectonic) {
        for (index, mut listing) in listings().into_iter().enumerate() {
            if listing.kind == ListingKind::Algorithm {
                listing.text = listing.text.replace("-infinity", "-\\infty");
            }
            let folder = tempfile::tempdir().unwrap();
            fs::create_dir(folder.path().join("listings")).unwrap();
            let written = write(&listing, Language::Latex, "").unwrap();
            fs::write(folder.path().join("listings/code.tex"), &written.text).unwrap();
            let main = "\\documentclass{article}\n\\usepackage[T1]{fontenc}\n\\usepackage{lmodern}\n\\begin{document}\nSee \\ref{lst:squares}.\n\\input{listings/code}\n\\end{document}\n";
            let plan = imports::latex::plan(main, &written.code.needs, &|_| None);
            let main_text = imports::latex::apply(main, &plan);
            let main = folder.path().join("main.tex");
            fs::write(&main, &main_text).unwrap();
            let output = own_builder(folder.path(), &main)
                .build(&engine, &Cancel::default())
                .unwrap()
                .unwrap();
            let log = tail(&output);
            let errors: Vec<_> = output.problems.iter().filter(|it| it.is_error).collect();
            assert!(
                output.pdf.is_some() && errors.is_empty(),
                "{errors:?}\n{log}\n{main_text}\n{}",
                written.text
            );
            if let Some(pdf) = &output.pdf {
                keep(pdf, &format!("listing-{index}.tex.pdf"));
            }
        }
    }
}

/// A design that changes everything: paper, margins on two sides, font,
/// size, spacing, headers and footers with every place, headings and a
/// title page.
fn design() -> PageDesign {
    PageDesign {
        paper: page::Paper::A5,
        margins: [2.0, 2.5, 3.0, 1.5],
        two_sided: true,
        font: Font::Libertinus,
        size: 12,
        spacing: Spacing::OneHalf,
        header: Line {
            left: "{chapter}".into(),
            right: "{title}".into(),
            ..Line::default()
        },
        footer: Line {
            center: "Page {page}".into(),
            ..Line::default()
        },
        sans_headings: true,
        heading_color: Some("#1F4E79".into()),
        title_page: Some(TitlePage {
            title: "Designed & Built".into(),
            subtitle: "A test".into(),
            author: "Ann Author".into(),
            kind: "A thesis for the degree of Master of Science".into(),
            supervisor: "Supervisor: Prof. B".into(),
            institution: "University of C".into(),
            date: "June 2027".into(),
        }),
    }
}

/// The thesis template of `language`, filled in as Ream does, in `root`.
fn thesis(root: &std::path::Path, language: Language) -> std::path::PathBuf {
    let templates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/templates");
    let (folder, ending) = match language {
        Language::Typst => ("thesis-typst", "typ"),
        Language::Latex => ("thesis-latex", "tex"),
    };
    fs::create_dir_all(root.join("chapters")).unwrap();
    for entry in fs::read_dir(templates.join(folder).join("chapters")).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), root.join("chapters").join(entry.file_name())).unwrap();
    }
    fs::copy(
        templates.join("references.bib"),
        root.join("references.bib"),
    )
    .unwrap();
    let main = fs::read_to_string(templates.join(folder).join(format!("main.{ending}")))
        .unwrap()
        .replace("@AUTHOR@", "Ann Author")
        .replace("@LANG@", "en")
        .replace("@REGION@", "GB")
        .replace("@BABEL@", "british");
    let path = root.join(format!("main.{ending}"));
    fs::write(&path, main).unwrap();
    path
}

/// The plan's test of the page design: a thesis template changes without
/// its preamble being opened.
#[test]
fn the_page_design_of_the_thesis_template_changes_in_typst() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let main = thesis(&root, Language::Typst);
    let design = design();
    let written = write(&design, Language::Typst, "packages.typ").unwrap();
    assert!(written.code.lost.is_empty(), "{:?}", written.code.lost);
    fs::create_dir_all(root.join("created")).unwrap();
    fs::write(root.join("created/page.typ"), &written.text).unwrap();
    let text = fs::read_to_string(&main).unwrap();
    let text = page::use_in_main(&text, Language::Typst, "created/page", &design);
    fs::write(&main, &text).unwrap();
    let output = Compiler::new(&root, &main).unwrap().compile(&[]);
    let pdf = output
        .pdf
        .unwrap_or_else(|| panic!("{:?}\n{text}\n{}", output.problems, written.text));
    keep(&pdf, "thesis.pdf");
    let document = ream_typeset::pdf::Document::open(std::sync::Arc::new(pdf)).unwrap();
    let first = document.text(0).unwrap_or_default();
    assert!(first.contains("Designed & Built"), "{first}");
    let pages: Vec<String> = (1..8).filter_map(|it| document.text(it)).collect();
    // A page of the introduction has its chapter above and its number below.
    assert!(
        pages
            .iter()
            .any(|it| it.contains("Introduction") && it.contains("Page ")),
        "{pages:?}"
    );
}

#[test]
#[ignore = "needs LaTeX"]
fn the_page_design_of_the_thesis_template_changes_in_latex() {
    let tectonic = env::var_os("REAM_TECTONIC").map(|path| Engine::Tectonic {
        program: path.into(),
        biber: None,
    });
    for engine in [Engine::Latexmk(None)].into_iter().chain(tectonic) {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        let main = thesis(&root, Language::Latex);
        let design = design();
        let written = write(&design, Language::Latex, "").unwrap();
        fs::create_dir_all(root.join("created")).unwrap();
        fs::write(root.join("created/page.tex"), &written.text).unwrap();
        let text = fs::read_to_string(&main).unwrap();
        let text = page::use_in_main(&text, Language::Latex, "created/page", &design);
        let plan = imports::latex::plan(&text, &written.code.needs, &|_| None);
        let text = imports::latex::apply(&text, &plan);
        assert!(
            text.contains("\\documentclass[12pt, a4paper]{report}"),
            "{text}"
        );
        fs::write(&main, &text).unwrap();
        let output = own_builder(&root, &main)
            .build(&engine, &Cancel::default())
            .unwrap()
            .unwrap();
        let log = tail(&output);
        let errors: Vec<_> = output.problems.iter().filter(|it| it.is_error).collect();
        assert!(
            output.pdf.is_some() && errors.is_empty(),
            "{errors:?}\n{log}\n{text}\n{}",
            written.text
        );
        let pdf = output.pdf.unwrap();
        keep(&pdf, "thesis.tex.pdf");
    }
}

/// A talk with every layout, steps, notes, a picture and signs.
fn deck(formula: &str) -> Deck {
    let mut steps = Slide::new(
        Layout::Points,
        "One *message*",
        &format!(
            "- Say it in the title\n  - and once more\n1. first\n2. second\n\nText with {formula} and {SIGNS}"
        ),
    );
    steps.steps = true;
    steps.notes = format!("Mention {SIGNS}\nand smile");
    let mut columns = Slide::new(Layout::Columns, "Side by side", "- left\n- more");
    columns.right = "Right side".into();
    let mut with_text = Slide::new(Layout::Picture, "A seedling", "- small\n- green");
    with_text.picture = "pictures/before.png".into();
    let mut alone = Slide::new(Layout::Picture, "", "");
    alone.picture = "pictures/before.png".into();
    Deck {
        title: format!("A talk with {SIGNS}"),
        subtitle: "About slides".into(),
        author: "Ann Author".into(),
        institution: "University of C".into(),
        slides: vec![
            Slide::new(Layout::Title, "", ""),
            Slide::new(Layout::Outline, "Outline", ""),
            Slide::new(Layout::Section, "Introduction", ""),
            steps,
            columns,
            Slide::new(Layout::Section, "Pictures & more", ""),
            with_text,
            alone,
            Slide::new(Layout::Key, "", "Remember *this*"),
        ],
        ..Deck::default()
    }
}

/// A talk of twenty slides, as the plan for slides asks.
fn long_deck(formula: &str) -> Deck {
    let mut deck = deck(formula);
    while deck.slides.len() < 20 {
        let number = deck.slides.len();
        let mut slide = Slide::new(
            Layout::Points,
            &format!("Point {number}"),
            "- One\n- Two\n  - Under two",
        );
        slide.steps = number.is_multiple_of(2);
        deck.slides.insert(deck.slides.len() - 1, slide);
    }
    deck
}

/// The folder of a talk: the picture, and the slides in created/slides.
fn talk(root: &std::path::Path, deck: &Deck, language: Language) {
    let pictures = root.join("created/slides/pictures");
    fs::create_dir_all(&pictures).unwrap();
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/how-to/examples/figures/before.png");
    fs::copy(&examples, pictures.join("before.png")).unwrap();
    let written = write(deck, language, "../packages.typ").unwrap();
    assert!(written.code.lost.is_empty(), "{:?}", written.code.lost);
    let ending = language.ending();
    fs::write(
        root.join(format!("created/slides/talk.{ending}")),
        &written.text,
    )
    .unwrap();
}

#[test]
fn slides_compile_in_typst() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let deck = long_deck("$x^2$");
    talk(&root, &deck, Language::Typst);
    let main = root.join("main.typ");
    fs::write(&main, "#include \"created/slides/talk.typ\"\n").unwrap();
    let output = Compiler::new(&root, &main).unwrap().compile(&[]);
    let written = fs::read_to_string(root.join("created/slides/talk.typ")).unwrap();
    let pdf = output
        .pdf
        .unwrap_or_else(|| panic!("{:?}\n{written}", output.problems));
    assert!(output.problems.is_empty(), "{:?}", output.problems);
    keep(&pdf, "slides.pdf");
    let document = ream_typeset::pdf::Document::open(std::sync::Arc::new(pdf)).unwrap();
    assert_eq!(document.page_sizes().len(), deck.slide_of_pages().len());
}

#[test]
#[ignore = "needs LaTeX"]
fn slides_compile_in_latex() {
    let tectonic = env::var_os("REAM_TECTONIC").map(|path| Engine::Tectonic {
        program: path.into(),
        biber: None,
    });
    for engine in [Engine::Latexmk(None)].into_iter().chain(tectonic) {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        let deck = long_deck("$x^2$");
        talk(&root, &deck, Language::Latex);
        let main = root.join("main.tex");
        fs::write(
            &main,
            "\\documentclass[aspectratio=169]{beamer}\n\\usepackage[T1]{fontenc}\n\\usepackage{lmodern}\n\\begin{document}\n\\input{created/slides/talk}\n\\end{document}\n",
        )
        .unwrap();
        let output = own_builder(&root, &main)
            .build(&engine, &Cancel::default())
            .unwrap()
            .unwrap();
        let log = tail(&output);
        let errors: Vec<_> = output.problems.iter().filter(|it| it.is_error).collect();
        let written = fs::read_to_string(root.join("created/slides/talk.tex")).unwrap();
        assert!(
            output.pdf.is_some() && errors.is_empty(),
            "{errors:?}\n{log}\n{written}"
        );
        let pdf = output.pdf.unwrap();
        keep(&pdf, "slides.tex.pdf");
        let document = ream_typeset::pdf::Document::open(std::sync::Arc::new(pdf)).unwrap();
        assert_eq!(document.page_sizes().len(), deck.slide_of_pages().len());
    }
}
