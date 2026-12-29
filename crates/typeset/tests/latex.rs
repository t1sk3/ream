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
    sandbox::{self, Strength},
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

/// Tectonic runs only where the user allows it, as they do for their own
/// projects by default. These tests are about building, not about that.
fn allow_tectonic(builder: Builder, engine: &Engine) -> Builder {
    if matches!(engine, Engine::Tectonic { .. }) {
        builder.set_trust(Trust {
            lualatex: true,
            ..Trust::default()
        });
    }
    builder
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
    let output = allow_tectonic(Builder::new(folder.path(), &main).unwrap(), engine)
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
        let builder = allow_tectonic(Builder::new(folder.path(), &main).unwrap(), &engine);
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
fn builds_again_without_changes_only_when_asked() {
    let folder = tempfile::tempdir().unwrap();
    let main = folder.path().join("main.tex");
    // Each run of LaTeX writes another number.
    let text = "\\documentclass{article}\\begin{document}\\typeout{Run \\pdfuniformdeviate 1000000000}x\\end{document}";
    std::fs::write(&main, text).unwrap();
    let engines = engines().into_iter();
    // Tectonic always runs.
    for engine in engines.filter(|it| matches!(it, Engine::Latexmk(_))) {
        let builder = Builder::new(folder.path(), &main).unwrap();
        let run = || {
            let output = builder.build(&engine, &Cancel::default()).unwrap();
            let log = output.unwrap().log.unwrap();
            let line = log.lines().find(|it| it.starts_with("Run ")).unwrap();
            line.to_owned()
        };
        let first = run();
        assert_eq!(run(), first);
        builder.must_run();
        let second = run();
        assert_ne!(second, first);
        // Once is enough.
        assert_eq!(run(), second);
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
        let folder = tempfile::tempdir().unwrap();
        let main = folder.path().join("main.tex");
        fs::write(&main, text).unwrap();
        let builder = Builder::new(folder.path(), &main).unwrap();
        // As in the user's own projects.
        builder.set_trust(Trust {
            lualatex: true,
            ..Trust::default()
        });
        let output = builder.build(&Engine::Latexmk(None), &Cancel::default());
        let output = output.unwrap().unwrap();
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
            builder.set_trust(Trust {
                lualatex: true,
                ..Trust::default()
            });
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
        let builder = allow_tectonic(builder, &engine);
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
        let builder = allow_tectonic(builder, &engine);
        builder.build(&engine, &Cancel::default()).unwrap().unwrap();
        let spot = builder.spot_of(&part, 3).unwrap().unwrap();
        assert_eq!(spot.page, 1);
        let Some(Target::Source(place)) = builder.target_at(spot).unwrap() else {
            panic!("no source");
        };
        assert_eq!((place.file, place.line), (part, 3));
    }
}

/// A paragraph on one line of the source, long enough for two pages, with
/// words that look different on the page.
fn long_line() -> String {
    let mut line = String::from("Start of it. ");
    for number in 1..=70 {
        line += &format!(
            "The efficient caf\\'e number {number} has \\emph{{extraordinarily}} na\\\"ive flavour. "
        );
    }
    line + "The sum $x^2 + \\alpha$ ends it."
}

#[test]
#[ignore = "needs LaTeX"]
fn jumps_to_the_exact_word_in_a_long_line() {
    for engine in engines() {
        for fonts in ["", "\\usepackage[T1]{fontenc}\n"] {
            let folder = tempfile::tempdir().unwrap();
            let folder = folder.path().canonicalize().unwrap();
            let main = folder.join("main.tex");
            let line = long_line();
            let head = format!(
                "\\documentclass{{article}}\n{fonts}\\setlength{{\\textwidth}}{{8cm}}\n\\begin{{document}}\nBefore.\n\n"
            );
            let text = format!("{head}{line}\n\nAfter.\n\\end{{document}}\n");
            fs::write(&main, &text).unwrap();
            let builder = allow_tectonic(Builder::new(&folder, &main).unwrap(), &engine);
            let output = builder.build(&engine, &Cancel::default()).unwrap().unwrap();
            let pdf = std::sync::Arc::new(output.pdf.expect("a document"));
            let document = ream_typeset::pdf::Document::open(pdf).unwrap();
            let line = head.matches('\n').count() + 1;

            // Some words are broken at the end of a row.
            let pages = [0, 1].map(|page| document.words(page));
            assert!(pages.iter().flatten().any(|it| it.parts.len() == 2));

            let mut spots = Vec::new();
            for number in (1..=70).step_by(3) {
                let start = text.find(&format!("number {number} ")).unwrap();
                let sentence = &text[start..];
                for word in ["number", "has", "extraordinarily", "na\\\"ive", "flavour"] {
                    let at = start + sentence.find(word).unwrap();
                    let spot = builder.word_spot_of(&document, &main, &text, (at + 1, line));
                    let spot = spot.unwrap().unwrap();
                    // And back, from inside the word.
                    let inside = ream_typeset::Spot {
                        x: spot.x + 2.,
                        y: spot.y - 2.,
                        ..spot
                    };
                    let Some(Target::Source(place)) = builder.target_at(inside).unwrap() else {
                        panic!("no source");
                    };
                    let word_there = document.word_at(inside).unwrap();
                    let back = word_there.find_in(&text, place.line);
                    assert_eq!(back, Some(at), "{word} {number} {fonts}");
                    spots.push((spot.page, spot.y));
                }
            }
            // In the order of reading, over many rows and both pages.
            assert!(spots.is_sorted_by(|a, b| a.partial_cmp(b).unwrap().is_le()));
            assert_eq!((spots[0].0, spots.last().unwrap().0), (0, 1));
            spots.dedup();
            assert!(spots.len() > 30, "{}", spots.len());

            // A formula leads to its row, and a text without words to its line.
            let at = text.find("alpha").unwrap();
            let spot = builder.word_spot_of(&document, &main, &text, (at, line));
            let last = spots.last().unwrap();
            let spot = spot.unwrap().unwrap();
            // An exponent stands a little above it.
            assert!(spot.page == 1 && spot.y > last.1 - 6., "{spot:?} {last:?}");
            let spot = builder.word_spot_of(&document, &main, "", (0, line));
            assert_eq!(spot.unwrap(), builder.spot_of(&main, line).unwrap());
        }
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn builds_a_text_without_a_file() {
    for engine in engines() {
        let place = std::path::PathBuf::from("/untitled-2.tex");
        let builder = allow_tectonic(Builder::unsaved(&place).unwrap(), &engine);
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
        let builder = allow_tectonic(Builder::new(&root, &main).unwrap(), &engine);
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
        ..Trust::default()
    });
    // Without a change of the text, latexmk must still run LaTeX again.
    builder.build(&engine, &cancel).unwrap().unwrap();
    assert!(ran("shell-ran.txt") && !ran("rc-ran.txt"));

    builder.set_trust(Trust {
        shell_escape: false,
        latexmkrc: true,
        ..Trust::default()
    });
    builder.build(&engine, &cancel).unwrap().unwrap();
    assert!(ran("rc-ran.txt"));
}

/// A project whose document, built with LuaLaTeX, tries to write a file in
/// `outside`, a folder of its own made by the test. Lua reads the path from
/// a file, so that no character of it means something to TeX.
fn writes_outside(outside: &std::path::Path) -> (tempfile::TempDir, std::path::PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let target = outside.join("written.txt");
    // `io.open` follows openout_any in newer LuaTeX, `io.output` does not.
    let lua = format!(
        "local path = [==[{}]==]\n\
         local file = io.open(path, 'w')\n\
         if file then file:write('written') file:close()\n\
         else io.output(path) io.write('written') io.close() end\n\
         texio.write_nl('safer=' .. tostring(status.safer_option))\n",
        target.display()
    );
    fs::write(root.join("write.lua"), lua).unwrap();
    fs::write(
        root.join("main.tex"),
        "\\documentclass{article}\n\\begin{document}\n\\directlua{dofile('write.lua')}\nText\n\\end{document}\n",
    )
    .unwrap();
    (folder, root)
}

/// Why LuaLaTeX needs a permission of its own: without shell escape, the
/// real `lualatex` still lets a document write anywhere the user can.
#[test]
#[ignore = "needs LaTeX"]
fn lualatex_lets_a_document_write_outside_its_project() {
    let outside = tempfile::tempdir().unwrap();
    let (_folder, root) = writes_outside(outside.path());
    let version = std::process::Command::new("lualatex")
        .arg("--version")
        .output()
        .unwrap();
    let version = String::from_utf8_lossy(&version.stdout);
    assert!(version.starts_with("This is Lua"), "not LuaTeX: {version}");
    let build = tempfile::tempdir().unwrap();
    let status = std::process::Command::new("lualatex")
        .args(["-no-shell-escape", "-interaction=nonstopmode"])
        .arg(format!("-output-directory={}", build.path().display()))
        .arg("main.tex")
        .current_dir(&root)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    let log = fs::read_to_string(build.path().join("main.log")).unwrap();
    // Not a LuaTeX that was started with --safer, which would hide the risk.
    assert!(log.contains("safer=0"), "{log}");
    assert!(outside.path().join("written.txt").exists());
}

/// Every way in which a build comes to LuaLaTeX stops before it starts,
/// unless LuaLaTeX is allowed, and never falls back to another program.
#[test]
#[ignore = "needs LaTeX"]
fn lualatex_runs_only_when_allowed() {
    let engine = Engine::Latexmk(None);
    let cancel = Cancel::default();
    let lua_only = "\\documentclass{article}\\usepackage{luacode}\n";
    let routes: [(&str, &str, Option<&str>); 3] = [
        ("the comment", "% !TEX program = lualatex\n", None),
        ("latexmkrc", "", Some("$pdf_mode = 4;\n")),
        ("an error", lua_only, None),
    ];
    for (route, start, rc) in routes {
        for allowed in [false, true] {
            let outside = tempfile::tempdir().unwrap();
            let (_folder, root) = writes_outside(outside.path());
            let main = root.join("main.tex");
            let text = fs::read_to_string(&main).unwrap();
            let text = if start == lua_only {
                text.replace("\\documentclass{article}\n", start)
            } else {
                format!("{start}{text}")
            };
            fs::write(&main, text).unwrap();
            if let Some(rc) = rc {
                fs::write(root.join("latexmkrc"), rc).unwrap();
            }
            let builder = Builder::new(&root, &main).unwrap();
            // The permission, without the sandbox, which would allow it.
            builder.set_sandboxed(false);
            builder.set_trust(Trust {
                lualatex: allowed,
                ..Trust::default()
            });
            let output = builder.build(&engine, &cancel).unwrap().unwrap();
            let written = outside.path().join("written.txt").exists();
            assert_eq!(written, allowed, "{route}: {:?}", output.problems);
            if allowed {
                assert!(output.pdf.is_some(), "{route}: {:?}", output.problems);
            } else {
                assert!(output.pdf.is_none(), "{route}");
                assert!(
                    output.problems[0].message.contains("LuaLaTeX"),
                    "{route}: {:?}",
                    output.problems
                );
                assert!(output.log.is_none(), "{route}: LuaLaTeX ran");
            }
        }
    }
}

/// The document of `tex_writes_nowhere_else`, which writes to `target`.
fn opens_a_file(target: &std::path::Path) -> String {
    // TeX reads a path with forward slashes on every system, and
    // \detokenize keeps a `~` of a short Windows name from expanding.
    let target = target.display().to_string().replace('\\', "/");
    format!(
        "\\documentclass{{article}}\\begin{{document}}\\newwrite\\out\\immediate\\openout\\out={{\"\\detokenize{{{target}}}\"}}\\immediate\\write\\out{{written}}\\immediate\\closeout\\out Text\\end{{document}}"
    )
}

/// TeX itself writes only into the project and the build folder, also where
/// the configuration of TeX would allow more. CI runs this with
/// `openout_any=a`, which allows writing anywhere. Tectonic does not run
/// at all in a shared project, as nothing would stop it.
#[test]
#[ignore = "needs LaTeX"]
fn tex_writes_nowhere_else() {
    for engine in engines() {
        let outside = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let main = folder.path().join("main.tex");
        fs::write(&main, opens_a_file(&outside.path().join("written.txt"))).unwrap();
        // As in a shared project: nothing allowed.
        let builder = Builder::new(folder.path(), &main).unwrap();
        let output = builder.build(&engine, &Cancel::default()).unwrap().unwrap();
        assert!(!outside.path().join("written.txt").exists(), "{engine:?}");
        match engine {
            // TeX itself refused it, so the test cannot pass for another reason.
            Engine::Latexmk(_) => {
                let log = output.log.unwrap_or_default();
                assert!(log.contains("I can't write on file"), "{log}");
            }
            // In a sandbox it may run, and the sandbox stops the writing.
            Engine::Tectonic { .. } if sandbox::strength(true) >= Strength::Files => {}
            Engine::Tectonic { .. } => {
                assert!(output.pdf.is_none() && output.log.is_none(), "Tectonic ran");
                assert!(
                    output.problems[0].message.contains("Tectonic"),
                    "{:?}",
                    output.problems
                );
            }
        }
    }
}

/// The sandbox of the system: in a shared project LuaLaTeX and Tectonic
/// build without asking where it keeps them in, and neither writes outside
/// the project, also when the user allowed them.
#[test]
#[ignore = "needs LaTeX"]
fn the_sandbox_keeps_lualatex_and_tectonic_in_the_project() {
    for engine in engines() {
        let network = matches!(engine, Engine::Tectonic { .. });
        let strength = sandbox::strength(network);
        if strength == Strength::None {
            eprintln!("no sandbox on this system");
            return;
        }
        let needed = if network {
            Strength::Files
        } else {
            Strength::Full
        };
        for allowed in [false, true] {
            let outside = tempfile::tempdir().unwrap();
            let (_folder, root) = writes_outside(outside.path());
            let main = root.join("main.tex");
            let text = fs::read_to_string(&main).unwrap();
            fs::write(&main, format!("% !TEX program = lualatex\n{text}")).unwrap();
            let builder = Builder::new(&root, &main).unwrap();
            builder.set_trust(Trust {
                lualatex: allowed,
                ..Trust::default()
            });
            let output = builder.build(&engine, &Cancel::default()).unwrap().unwrap();
            assert!(
                !outside.path().join("written.txt").exists(),
                "{engine:?}, allowed: {allowed}"
            );
            // It ran, and the sandbox refused the writing, which Lua
            // reports as an error.
            if allowed || strength >= needed {
                assert!(output.log.is_some(), "{engine:?}: {:?}", output.problems);
                assert!(
                    !output
                        .problems
                        .iter()
                        .any(|it| it.message.contains("not allowed")),
                    "{engine:?}: {:?}",
                    output.problems
                );
            }
        }
    }
}

/// Why Tectonic needs the permission: also with `--untrusted`, it writes a
/// file that a document opens wherever its name points. If a newer Tectonic
/// stops that, this fails, and it could build shared projects again.
#[test]
#[ignore = "needs LaTeX"]
fn tectonic_lets_a_document_write_outside_its_project() {
    let Some(engine) = engines()
        .into_iter()
        .find(|it| matches!(it, Engine::Tectonic { .. }))
    else {
        return;
    };
    let outside = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let main = folder.path().join("main.tex");
    fs::write(&main, opens_a_file(&outside.path().join("written.txt"))).unwrap();
    let builder = allow_tectonic(Builder::new(folder.path(), &main).unwrap(), &engine);
    // Tectonic itself, without the sandbox that keeps it in.
    builder.set_sandboxed(false);
    let output = builder.build(&engine, &Cancel::default()).unwrap().unwrap();
    assert!(output.pdf.is_some(), "{:?}", output.problems);
    assert!(outside.path().join("written.txt").exists());
}

/// A `biber.conf` in the project could send Biber's output anywhere, so it
/// counts as a setting of the project, as the latexmkrc does.
#[test]
#[ignore = "needs LaTeX and Biber"]
fn the_biber_settings_of_a_project_are_ignored() {
    let engine = Engine::Latexmk(None);
    for allowed in [false, true] {
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("written.bbl");
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::write(
            root.join("refs.bib"),
            "@book{knuth, author={Donald Knuth}, title={The {\\TeX}book}, year={1984}, publisher={A}}",
        )
        .unwrap();
        fs::write(
            root.join("biber.conf"),
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\n<output_file>{}</output_file>\n</config>\n",
                target.display()
            ),
        )
        .unwrap();
        let main = root.join("main.tex");
        fs::write(
            &main,
            "\\documentclass{article}\\usepackage{biblatex}\\addbibresource{refs.bib}\\begin{document}Hi \\cite{knuth}.\\printbibliography\\end{document}",
        )
        .unwrap();
        let builder = Builder::new(&root, &main).unwrap();
        builder.set_trust(Trust {
            latexmkrc: allowed,
            ..Trust::default()
        });
        let output = builder.build(&engine, &Cancel::default()).unwrap().unwrap();
        assert_eq!(target.exists(), allowed, "{:?}", output.problems);
        if !allowed {
            assert!(output.pdf.is_some(), "{:?}", output.problems);
            let biber = output.bibliography.unwrap_or_default();
            assert!(biber.contains("This is Biber"), "{biber}");
            assert!(!biber.contains("biber.conf"), "{biber}");
            let undefined = |it: &ream_typeset::Problem| it.message.contains("undefined");
            assert!(
                !output.problems.iter().any(undefined),
                "{:?}",
                output.problems
            );
        }
    }
}

/// Copies `from` into `to`, with its folders.
fn copy_folder(from: &std::path::Path, to: &std::path::Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_folder(&path, &target);
        } else {
            fs::copy(&path, target).unwrap();
        }
    }
}

/// The example documents of the how-to guides, in `docs/how-to/examples`;
/// their Typst side is in `examples.rs`.
#[test]
#[ignore = "needs LaTeX"]
fn latex_examples_build() {
    let examples =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/how-to/examples");
    let mut built = 0;
    for entry in fs::read_dir(&examples).unwrap() {
        let source = entry.unwrap().path();
        if !source.join("main.tex").exists() {
            continue;
        }
        for engine in engines() {
            let folder = tempfile::tempdir().unwrap();
            copy_folder(&source, folder.path());
            let main = folder.path().join("main.tex");
            let output = allow_tectonic(Builder::new(folder.path(), &main).unwrap(), &engine)
                .build(&engine, &Cancel::default())
                .unwrap()
                .unwrap();
            let errors: Vec<_> = output.problems.iter().filter(|it| it.is_error).collect();
            assert!(
                output.pdf.is_some() && errors.is_empty(),
                "{}: {errors:?}",
                source.display()
            );
        }
        built += 1;
    }
    assert!(built >= 2, "only {built} examples");
}

#[test]
#[ignore = "needs LaTeX"]
fn builds_a_main_file_in_an_older_encoding() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().canonicalize().unwrap();
    let main = root.join("main.tex");
    let text = "\\documentclass{article}\n\\usepackage[latin1]{inputenc}\n\\usepackage[T1]{fontenc}\n\
                \\begin{document}\nCafé, größer\n\\end{document}\n";
    let latin1 = |text: &str| -> Vec<u8> { text.chars().map(|it| it as u8).collect() };
    fs::write(&main, latin1(text)).unwrap();
    let builder = Builder::new(&root, &main).unwrap();
    let engine = Engine::Latexmk(None);
    let cancel = Cancel::default();
    let output = builder.build(&engine, &cancel).unwrap().unwrap();
    assert!(output.pdf.is_some(), "{:?}", output.problems);
    // Jumps go by lines, whatever the bytes in them.
    let spot = builder.spot_of(&main, 5).unwrap().unwrap();
    let Some(Target::Source(source)) = builder.target_at(spot).unwrap() else {
        panic!("no source");
    };
    assert_eq!((source.file, source.line), (main.clone(), 5));

    // Text that is not saved yet gets the same encoding. In UTF-8, LaTeX
    // would find a letter that Latin-1 does not have, or show two wrong ones.
    let encoding = ream_project::OldEncoding::WINDOWS_1252;
    builder.set_encodings([(main.clone(), encoding)].into());
    let changed = text.replace("Café", "\\ifnum`é=233 \\else\\undefinedthing\\fi Café");
    let open = vec![(main.clone(), changed)];
    let output = builder.build_open(&engine, &open, &cancel);
    let output = output.unwrap().unwrap();
    assert!(
        output.problems.iter().all(|it| !it.is_error),
        "{:?}",
        output.problems
    );
    // A letter that it lacks is an error that says so.
    let open = vec![(main.clone(), text.replace("Café", "→"))];
    let error = builder.build_open(&engine, &open, &cancel).err().unwrap();
    assert!(format!("{error:#}").contains('→'), "{error:#}");
}

/// A notebook with a note per lecture, in the way of Ream's template.
struct Notebook {
    _folder: tempfile::TempDir,
    root: std::path::PathBuf,
    builder: Builder,
    engine: Engine,
}

impl Notebook {
    fn new(engine: &Engine, program: &str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap();
        fs::create_dir(root.join("maths")).unwrap();
        fs::write(
            root.join("main.tex"),
            format!(
                "% !TEX program = {program}\n\\documentclass{{report}}\n\
                 \\usepackage[T1]{{fontenc}}\n\\newtheorem{{theorem}}{{Theorem}}[section]\n\
                 \\usepackage{{hyperref}}\n\\begin{{document}}\n\\tableofcontents\n\
                 \\chapter{{Maths}}\n\\input{{maths/one}}\n\\input{{maths/two}}\n\
                 \\input{{maths/three}}\n\\bibliographystyle{{plain}}\n\
                 \\bibliography{{refs}}\n\\end{{document}}\n"
            ),
        )
        .unwrap();
        fs::write(
            root.join("refs.bib"),
            "@book{a, author={Ann A}, title={A}, year={1984}, publisher={A}}\n\
             @book{b, author={Bob B}, title={B}, year={1985}, publisher={B}}\n",
        )
        .unwrap();
        for (name, word) in [("one", "Limits"), ("two", "Series"), ("three", "Spaces")] {
            let cite = if name == "one" { "a" } else { "b" };
            let text = format!(
                "\\section{{{word}}}\\label{{sec:{name}}}\n\
                 Lecture{word} \\cite{{{cite}}} before \\ref{{thm:three}}.\n\
                 \\begin{{equation}}x\\end{{equation}}\n\
                 \\begin{{theorem}}\\label{{thm:{name}}}Theorem{word}.\\end{{theorem}}\n"
            );
            fs::write(root.join(format!("maths/{name}.tex")), text).unwrap();
        }
        let main = root.join("main.tex");
        let builder = Builder::new(&root, &main).unwrap();
        builder.set_trust(Trust {
            lualatex: true,
            ..Trust::default()
        });
        Self {
            _folder: folder,
            root,
            builder,
            engine: engine.clone(),
        }
    }

    fn note(&self, name: &str) -> std::path::PathBuf {
        self.root.join(format!("maths/{name}.tex"))
    }

    fn change(&self, name: &str, from: &str, to: &str) {
        let text = fs::read_to_string(self.note(name)).unwrap();
        assert!(text.contains(from));
        fs::write(self.note(name), text.replace(from, to)).unwrap();
    }

    fn build_open(&self, name: &str, open: &[(std::path::PathBuf, String)]) -> (bool, String) {
        let built = self.output(name, open);
        assert!(built.output.pdf.is_some(), "{:?}", built.output.problems);
        assert!(!built.output.log.unwrap().contains("ream-note:"));
        (built.is_alone, text_of(built.output.pdf.unwrap()))
    }

    fn output(
        &self,
        name: &str,
        open: &[(std::path::PathBuf, String)],
    ) -> ream_typeset::latex::Built {
        self.builder
            .build_note(&self.engine, open, &self.note(name), &Cancel::default())
            .unwrap()
            .unwrap()
    }

    fn build(&self, name: &str) -> (bool, String) {
        self.build_open(name, &[])
    }

    fn whole(&self) -> ream_typeset::Output {
        self.builder
            .build_open(&self.engine, &[], &Cancel::default())
            .unwrap()
            .unwrap()
    }
}

/// Without spaces, as those around numbers differ between programs.
fn text_of(pdf: Vec<u8>) -> String {
    let document = ream_typeset::pdf::Document::open(std::sync::Arc::new(pdf)).unwrap();
    let pages = 0..document.page_sizes().len();
    let text: Vec<_> = pages.filter_map(|page| document.text(page)).collect();
    text.concat().split_whitespace().collect()
}

#[test]
#[ignore = "needs LaTeX"]
fn builds_one_note_with_the_numbers_of_the_whole() {
    let all = engines().into_iter().flat_map(|engine| {
        let programs: &[&str] = match engine {
            Engine::Latexmk(_) => &["pdflatex", "xelatex", "lualatex"],
            Engine::Tectonic { .. } => &["xelatex"],
        };
        programs.iter().map(move |it| (engine.clone(), *it))
    });
    for (engine, program) in all {
        println!("{engine:?} with {program}");
        let notebook = Notebook::new(&engine, program);
        let built = notebook.output("two", &[]);
        assert!(built.is_alone);
        let name = match program {
            "pdflatex" => "This is pdfTeX",
            "xelatex" => "This is XeTeX",
            _ => "This is LuaHBTeX",
        };
        let log = built.output.log.unwrap();
        assert!(log.starts_with(name) || matches!(engine, Engine::Tectonic { .. }));
        let text = text_of(built.output.pdf.unwrap());
        assert!(!text.contains("LectureLimits") && !text.contains("LectureSpaces"));
        assert!(
            text.contains("1.2SeriesLectureSeries[2]before1.3.1."),
            "{text}"
        );
        assert!(
            text.contains("(1.2)") && text.contains("Theorem1.2.1"),
            "{text}"
        );

        // A label of its own that is new needs nothing of the others.
        notebook.change("two", "Theorem", "\\label{new}See \\ref{new}. Theorem");
        let (is_alone, text) = notebook.build("two");
        assert!(is_alone && text.contains("See1.2.1."), "{text}");

        // Jumps lead to the real files, and back.
        let two = notebook.note("two");
        let spot = notebook.builder.spot_of(&two, 2).unwrap().unwrap();
        let Some(Target::Source(place)) = notebook.builder.target_at(spot).unwrap() else {
            panic!("no source");
        };
        assert_eq!((place.file, place.line), (two.clone(), 2));
        let one = notebook.note("one");
        assert_eq!(notebook.builder.spot_of(&one, 2).unwrap(), None);

        // The whole can always be built too, and then jumps lead there.
        let output = notebook.whole();
        let text = text_of(output.pdf.unwrap());
        for word in ["LectureLimits", "LectureSeries", "LectureSpaces"] {
            assert!(text.contains(word));
        }
        assert!(notebook.builder.spot_of(&one, 2).unwrap().is_some());

        // Unsaved text, with a mistake and without.
        let text = fs::read_to_string(&two).unwrap();
        let open = vec![(two.clone(), text.replace("LectureSeries", "\\wrong"))];
        let built = notebook.output("two", &open);
        let error = &built.output.problems[0];
        assert!(built.output.pdf.is_none() && error.is_error, "{error:?}");
        let place = error.place.as_ref().unwrap();
        assert!(place.file.ends_with("maths/two.tex") && place.line == 2);
        let open = vec![(two.clone(), text.replace("LectureSeries", "Unsaved"))];
        let (is_alone, text) = notebook.build_open("two", &open);
        assert!(is_alone && text.contains("Unsaved"));

        // Another note that changed counts for the numbers.
        notebook.change(
            "one",
            "\\begin{theorem}",
            "\\begin{equation}y\\end{equation}\\begin{theorem}",
        );
        let (is_alone, text) = notebook.build("three");
        assert!(is_alone && text.contains("(1.4)"), "{text}");
        assert!(text.contains("1.3Spaces"), "{text}");

        // Only the user's own files are there.
        assert_eq!(fs::read_dir(&notebook.root).unwrap().count(), 3);
        assert_eq!(
            fs::read_dir(notebook.root.join("maths")).unwrap().count(),
            3
        );
    }
}

#[test]
#[ignore = "needs LaTeX"]
fn builds_the_whole_when_a_note_alone_is_not_clear() {
    for engine in engines() {
        let notebook = Notebook::new(&engine, "pdflatex");
        assert!(notebook.build("three").0);

        // A source that the whole did not have is there at once.
        notebook.change("three", "\\cite{b}", "\\cite{b,a}");
        fs::write(
            notebook.root.join("maths/four.tex"),
            "LectureFour \\ref{sec:one}\n",
        )
        .unwrap();
        let main = notebook.root.join("main.tex");
        let text = fs::read_to_string(&main).unwrap();
        // A note that is not in the notebook yet.
        let (is_alone, whole) = notebook.build("four");
        assert!(!is_alone && whole.contains("LectureLimits"));
        // Added, and then removed.
        let line = "\\input{maths/three}\n";
        fs::write(
            &main,
            text.replace(line, &format!("{line}\\input{{maths/four}}\n")),
        )
        .unwrap();
        let (is_alone, four) = notebook.build("four");
        assert!(is_alone && four.contains("LectureFour1.1"), "{four}");
        fs::write(&main, text.replace("\\input{maths/one}\n", "")).unwrap();
        let (is_alone, two) = notebook.build("two");
        assert!(is_alone && two.contains("1.1Series"), "{two}");
        fs::write(&main, &text).unwrap();

        // A label that is nowhere does not keep a note from being alone.
        notebook.change("two", "LectureSeries", "LectureSeries \\ref{nowhere}");
        assert!(notebook.build("two").0);

        // A command of a note counts for the notes after it.
        notebook.change(
            "one",
            "LectureLimits",
            "\\newcommand{\\own}{Own}LectureLimits",
        );
        notebook.change("two", "LectureSeries", "\\own LectureSeries");
        assert!(notebook.build("one").0);
        let (is_alone, whole) = notebook.build("two");
        assert!(!is_alone && whole.contains("OwnLectureSeries"), "{whole}");
        notebook.change("one", "\\newcommand{\\own}{Own}", "");
        notebook.change("two", "\\own ", "");

        // A mistake in another note: the whole says it, and when it is gone,
        // the note is built again.
        notebook.change("one", "LectureLimits", "\\wrong");
        let built = notebook.output("two", &[]);
        assert!(!built.is_alone && built.output.pdf.is_none());
        let place = built.output.problems[0].place.as_ref().unwrap();
        assert!(place.file.ends_with("maths/one.tex") && place.line == 2);
        assert!(notebook.whole().pdf.is_none());
        notebook.change("one", "\\wrong", "LectureLimits");
        assert!(notebook.build("two").0);
    }
}

#[test]
#[ignore = "needs LaTeX and Biber"]
fn a_note_alone_keeps_the_numbers_of_biblatex() {
    let notebook = Notebook::new(&Engine::Latexmk(None), "pdflatex");
    let main = notebook.root.join("main.tex");
    let text = fs::read_to_string(&main).unwrap();
    let text = text
        .replace(
            "\\begin{document}",
            "\\usepackage{biblatex}\\addbibresource{refs.bib}\n\\begin{document}",
        )
        .replace(
            "\\bibliographystyle{plain}\n\\bibliography{refs}",
            "\\printbibliography",
        );
    fs::write(&main, text).unwrap();
    let built = notebook.output("two", &[]);
    assert!(built.is_alone);
    assert_eq!(built.output.problems, []);
    let text = text_of(built.output.pdf.unwrap());
    assert!(text.contains("LectureSeries[2]"), "{text}");
    // One that the whole did not have in this note.
    notebook.change("two", "\\cite{b}", "\\cite{b,a}");
    let (is_alone, text) = notebook.build("two");
    assert!(is_alone && text.contains("[2,1]"), "{text}");
}
