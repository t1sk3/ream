//! Need an installed LaTeX:
//! `cargo test --workspace --test latex -- --ignored`
//!
//! They also run with Tectonic if `REAM_TECTONIC` is the path of its program
//! (and `REAM_BIBER` that of a Biber that fits), and with another TeX Live if `REAM_TEXLIVE` is the folder of its programs.

use std::{
    env, fs, thread,
    time::{Duration, Instant},
};

use ream_typeset::{
    Target,
    latex::{Builder, Cancel, Engine, Trust},
    pdf::render_pages,
};

fn engines() -> Vec<Engine> {
    let tectonic = env::var_os("REAM_TECTONIC").map(|path| Engine::Tectonic {
        program: path.into(),
        biber: env::var_os("REAM_BIBER").map(Into::into),
    });
    let texlive = env::var_os("REAM_TEXLIVE").map(|path| Engine::Latexmk(Some(path.into())));
    [Engine::Latexmk(None)]
        .into_iter()
        .chain(tectonic)
        .chain(texlive)
        .collect()
}

fn build(engine: &Engine, text: &str) -> (ream_typeset::Output, tempfile::TempDir) {
    build_named("main file.tex", engine, text)
}

fn build_named(
    name: &str,
    engine: &Engine,
    text: &str,
) -> (ream_typeset::Output, tempfile::TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let main = folder.path().join(name);
    fs::write(&main, text).unwrap();
    fs::write(
        folder.path().join("refs.bib"),
        "@book{knuth, author={Donald Knuth}, title={The {\\TeX}book}, year={1984}, publisher={A}}",
    )
    .unwrap();
    // Must be ignored: this would be a program from the project.
    fs::write(folder.path().join(".latexmkrc"), "die 'ran project code';").unwrap();
    let output = Builder::new(folder.path(), &main)
        .unwrap()
        .build(engine, &Cancel::default())
        .unwrap()
        .unwrap();
    (output, folder)
}

#[test]
#[ignore = "needs LaTeX"]
fn builds_with_a_bibliography_and_leaves_the_project_clean() {
    for engine in engines() {
        let (output, folder) = build(
            &engine,
            "\\documentclass{article}\\begin{document}Hi \\cite{knuth}.\n\\bibliographystyle{plain}\\bibliography{refs}\\end{document}",
        );
        assert_eq!(output.problems, []);
        assert_eq!(render_pages(output.pdf.unwrap(), 1.0).unwrap().len(), 1);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 3);
    }
}

#[test]
#[ignore = "needs LaTeX and Biber"]
fn builds_with_biblatex() {
    let text = "\\documentclass{article}\\usepackage{biblatex}\\addbibresource{refs.bib}\\begin{document}Hi \\cite{knuth}.\\printbibliography\\end{document}";
    // Tectonic needs a Biber of its own, which Ream downloads for users.
    let has_biber = |engine: &Engine| !matches!(engine, Engine::Tectonic { biber: None, .. });
    for engine in engines().into_iter().filter(has_biber) {
        let (output, _folder) = build_named("main.tex", &engine, text);
        assert!(output.pdf.is_some(), "{:?}", output.problems);
        assert_eq!(output.problems, []);
        let (output, _folder) = build(&engine, text);
        if matches!(engine, Engine::Tectonic { .. }) {
            assert!(output.problems[0].message.contains("spaces"));
        } else {
            assert_eq!(output.problems, []);
        }
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn reports_errors_with_their_line() {
    for engine in engines() {
        let (output, _folder) = build(
            &engine,
            "\\documentclass{article}\\begin{document}\nText \\wrong\n\\end{document}",
        );
        assert!(output.pdf.is_none());
        let problem = &output.problems[0];
        assert_eq!(problem.message, "Undefined command \\wrong");
        let place = problem.place.as_ref().unwrap();
        assert_eq!(
            (place.file.to_str().unwrap(), place.line),
            ("main file.tex", 2)
        );
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn tries_again_after_an_error() {
    for engine in engines() {
        let folder = tempfile::tempdir().unwrap();
        let main = folder.path().join("main.tex");
        let text =
            "\\documentclass{article}\\usepackage{reamnew}\\begin{document}Hi\\end{document}";
        fs::write(&main, text).unwrap();
        let builder = Builder::new(folder.path(), &main).unwrap();
        let build = || builder.build(&engine, &Cancel::default()).unwrap().unwrap();
        let message = build().problems[0].message.clone();
        assert!(message.contains("reamnew.sty"), "{message}");
        // The document stays as it is.
        fs::write(folder.path().join("reamnew.sty"), "").unwrap();
        assert!(build().pdf.is_some());
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn finds_the_program_that_packages_need() {
    for package in [
        "fontspec",
        "unicode-math",
        "mathspec",
        "luacode",
        "luamplib",
    ] {
        let text = format!(
            "\\documentclass{{article}}\\usepackage{{{package}}}\\begin{{document}}Hi\\end{{document}}"
        );
        let (output, _folder) = build(&Engine::Latexmk(None), &text);
        assert!(output.pdf.is_some(), "{package}: {:?}", output.problems);
    }
}

#[test]
#[ignore = "needs LaTeX and fonts"]
fn uses_fonts_of_the_project() {
    // Any font that LaTeX does not find by itself: renamed, and elsewhere.
    let font = env::var_os("REAM_TEST_FONT").expect("the path of an .otf file");
    let family = env::var("REAM_TEST_FAMILY").unwrap_or_default();
    for program in ["xelatex", "lualatex"] {
        for by_name in [false, true] {
            if by_name && family.is_empty() {
                continue;
            }
            let root = tempfile::tempdir().unwrap();
            let folder = root.path().join("a part");
            fs::create_dir(&folder).unwrap();
            fs::create_dir(root.path().join("fonts")).unwrap();
            fs::copy(&font, root.path().join("fonts/ownfont.otf")).unwrap();
            let main = folder.join("main.tex");
            let name = if by_name { &family } else { "ownfont.otf" };
            let text = format!(
                "% !TEX program = {program}\n\\documentclass{{article}}\\usepackage{{fontspec}}\\setmainfont{{{name}}}\\begin{{document}}Hi\\end{{document}}"
            );
            fs::write(&main, text).unwrap();
            let builder = Builder::new(root.path(), &main).unwrap();
            let engine = Engine::Latexmk(None);
            let output = builder.build(&engine, &Cancel::default()).unwrap().unwrap();
            assert!(
                output.pdf.is_some(),
                "{program} {name}: {:?}",
                output.problems
            );
        }
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn documents_cannot_run_commands() {
    for engine in engines() {
        let (_, folder) = build(
            &engine,
            "\\documentclass{article}\\begin{document}\\immediate\\write18{touch ran}x\\end{document}",
        );
        assert!(!folder.path().join("ran").exists());
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn endless_documents_can_be_cancelled() {
    for engine in engines() {
        let folder = tempfile::tempdir().unwrap();
        let main = folder.path().join("main.tex");
        fs::write(&main, "\\def\\x{\\x}\\x").unwrap();
        let builder = Builder::new(main.parent().unwrap(), &main).unwrap();
        let cancel = Cancel::default();
        let stop = cancel.clone();
        let start = Instant::now();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(1));
            stop.cancel();
        });
        assert!(builder.build(&engine, &cancel).unwrap().is_none());
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn jumps_between_source_and_pages() {
    for engine in engines() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().canonicalize().unwrap();
        let main = folder.join("main.tex");
        let part = folder.join("part.tex");
        fs::write(
        &main,
        "\\documentclass{article}\n\\begin{document}\nFirst\n\\newpage\n\\input{part}\n\\end{document}",
    )
    .unwrap();
        fs::write(&part, "\n\nSecond page\n").unwrap();
        let builder = Builder::new(main.parent().unwrap(), &main).unwrap();
        builder.build(&engine, &Cancel::default()).unwrap().unwrap();
        let spot = builder.spot_of(&part, 3).unwrap().unwrap();
        assert_eq!(spot.page, 1);
        let Some(Target::Source(place)) = builder.target_at(spot).unwrap() else {
            panic!("no source");
        };
        assert_eq!((place.file, place.line), (part, 3));
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn builds_a_text_without_a_file() {
    for engine in engines() {
        let place = std::path::PathBuf::from("/untitled-2.tex");
        let builder = Builder::unsaved(&place).unwrap();
        let text = "\\documentclass{article}\n\\begin{document}\nHello\n\\end{document}\n";
        let open = vec![(place.clone(), text.to_string())];
        let output = builder.build_open(&engine, &open, &Cancel::default());
        assert!(output.unwrap().unwrap().pdf.is_some());
        // Jumps lead to the place, not to the scratch folder.
        let spot = builder.spot_of(&place, 3).unwrap().unwrap();
        let Some(Target::Source(source)) = builder.target_at(spot).unwrap() else {
            panic!("no source");
        };
        // XeTeX, in Tectonic, files the paragraph under the line that ends it.
        assert_eq!(source.file, place);
        assert!((3..=4).contains(&source.line), "{}", source.line);
        // The next build uses the new text.
        let broken = text.replace("Hello", "\\undefinedthing");
        let open = vec![(place.clone(), broken)];
        let output = builder.build_open(&engine, &open, &Cancel::default());
        let output = output.unwrap().unwrap();
        let error = output.problems.iter().find(|it| it.is_error).unwrap();
        let file = &error.place.as_ref().unwrap().file;
        assert_eq!(std::path::Path::new("/").join(file), place, "{file:?}");
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn builds_with_unsaved_text_of_other_files() {
    for engine in engines() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        let main = root.join("main.tex");
        let chapter = root.join("chapters/one.tex");
        fs::create_dir(root.join("chapters")).unwrap();
        fs::write(
            &main,
            "\\documentclass{article}\n\\begin{document}\nFirst\n\\newpage\n\\input{chapters/one}\n\\end{document}\n",
        )
        .unwrap();
        fs::write(&chapter, "Saved\n").unwrap();
        let builder = Builder::new(&root, &main).unwrap();
        let cancel = Cancel::default();

        // An unsaved mistake is found, in the file where it is.
        let open = vec![(chapter.clone(), "Unsaved\n\\wrong\n".to_string())];
        let output = builder
            .build_open(&engine, &open, &cancel)
            .unwrap()
            .unwrap();
        let error = output.problems.iter().find(|it| it.is_error).unwrap();
        let place = error.place.as_ref().unwrap();
        assert!(place.file.ends_with("chapters/one.tex"), "{:?}", place.file);
        assert_eq!(place.line, 2);
        assert_eq!(fs::read_to_string(&chapter).unwrap(), "Saved\n");

        // Fixed but still unsaved: it builds, and jumps lead to the real file.
        let open = vec![(chapter.clone(), "Unsaved\n\nThird line\n".to_string())];
        let output = builder
            .build_open(&engine, &open, &cancel)
            .unwrap()
            .unwrap();
        assert!(output.pdf.is_some(), "{:?}", output.problems);
        let spot = builder.spot_of(&chapter, 3).unwrap().unwrap();
        assert_eq!(spot.page, 1);
        let Some(Target::Source(source)) = builder.target_at(spot).unwrap() else {
            panic!("no source");
        };
        assert_eq!((source.file, source.line), (chapter.clone(), 3));

        // Saved, the mirror is not needed.
        let open = vec![(chapter.clone(), "Saved\n".to_string())];
        let output = builder
            .build_open(&engine, &open, &cancel)
            .unwrap()
            .unwrap();
        assert!(output.pdf.is_some());
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn programs_run_only_when_allowed() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let main = root.join("main.tex");
    fs::write(
        &main,
        "\\documentclass{article}\n\\begin{document}\n\\immediate\\write18{echo shell > shell-ran.txt}\nText\n\\end{document}\n",
    )
    .unwrap();
    fs::write(
        root.join("latexmkrc"),
        "open(my $f, '>', 'rc-ran.txt'); close($f);\n",
    )
    .unwrap();
    let builder = Builder::new(&root, &main).unwrap();
    let cancel = Cancel::default();
    let engine = Engine::Latexmk(None);
    let ran = |name: &str| root.join(name).exists();

    builder.build(&engine, &cancel).unwrap().unwrap();
    assert!(!ran("shell-ran.txt") && !ran("rc-ran.txt"));

    builder.set_trust(Trust {
        shell_escape: true,
        latexmkrc: false,
    });
    // Without a change of the text, latexmk must still run LaTeX again.
    builder.build(&engine, &cancel).unwrap().unwrap();
    assert!(ran("shell-ran.txt") && !ran("rc-ran.txt"));

    builder.set_trust(Trust {
        shell_escape: false,
        latexmkrc: true,
    });
    builder.build(&engine, &cancel).unwrap().unwrap();
    assert!(ran("rc-ran.txt"));
}
