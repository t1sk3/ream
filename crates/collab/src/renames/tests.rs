use super::*;

fn renames(all: &[(&str, &str)]) -> Renames {
    let all = all.iter();
    Renames::from_all(all.map(|(from, to)| FolderRename::new(from, to, [1]).unwrap()))
}

fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
    let all = all.iter();
    all.map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

#[test]
fn a_file_tells_which_folders_were_renamed() {
    let known = renames(&[("a", "b"), ("b", "c"), ("p", "q"), ("q/s", "q/t")]);
    let of = |old, new| known.of_file(1, old, new);
    assert_eq!(of("a/x", "b/x"), pairs(&[("a", "b")]));
    // Several at once, also for someone who saw none of them.
    assert_eq!(of("a/d/x", "c/d/x"), pairs(&[("a/d", "c/d"), ("a", "c")]));
    assert_eq!(of("p/s/x", "q/t/x"), pairs(&[("p/s", "q/t"), ("p", "q")]));
    // The file had to give way to another one there.
    assert_eq!(of("a/x", "b/x 2"), pairs(&[("a", "b")]));
    // Single files that someone moved, also back to where they were.
    for (old, new) in [("a/x", "d/x"), ("b/x", "a/x"), ("a/x", "x"), ("x", "b/x")] {
        assert_eq!(of(old, new), [], "{old} {new}");
    }
    assert_eq!(known.of_file(2, "a/x", "b/x"), []);
    // "ab" is not in "a".
    assert_eq!(of("ab/x", "bb/x"), []);
}

#[test]
fn renames_that_cross_are_understood() {
    // Here it was "c", and the others settled on "b".
    let known = renames(&[("a", "c"), ("a", "b")]);
    assert_eq!(known.of_file(1, "c/x", "b/x"), pairs(&[("c", "b")]));
    let is_there = |it: &str| it == "b";
    assert_eq!(known.of_folder("c", &is_there), pairs(&[("c", "b")]));
}

#[test]
fn nonsense_from_others_is_refused_and_bounded() {
    for (from, to) in [
        ("a", "a"),
        ("a", "a/b"),
        ("a/b", "a"),
        ("", "b"),
        ("a", "../b"),
        ("a", "/b"),
        (".git", "b"),
        ("a", ".git/hooks"),
        ("a/.git", "b"),
    ] {
        assert!(FolderRename::new(from, to, []).is_none(), "{from} {to}");
        let sent = FolderRename {
            from: from.into(),
            to: to.into(),
            files: vec![1],
        };
        assert!(!Renames::default().add(sent), "{from} {to}");
    }
    // Names that grow with each step.
    let known = renames(&[("a", "b/a"), ("b", "a/b"), ("a", "c/a"), ("c", "a/c")]);
    assert_eq!(known.of_file(1, "a/x", "z/x"), []);
    let mut known = Renames::default();
    for number in 0..300 {
        let rename = FolderRename::new("a", &format!("b{number}"), 0..1000);
        assert!(known.add(rename.unwrap()));
    }
    assert_eq!(known.all().len(), MAX_FILES / 1000);
    assert_eq!(known.all().last().unwrap().to, "b299");
    // Told again, it is still one.
    let last = known.all().last().unwrap().clone();
    known.add(last);
    assert_eq!(known.all().len(), MAX_FILES / 1000);
}

#[test]
fn only_a_folder_that_is_gone_was_renamed() {
    let root = tempfile::tempdir().unwrap();
    for folder in ["b/s", "c", "still"] {
        fs::create_dir_all(root.path().join(folder)).unwrap();
    }
    let seen = |old, new| {
        let all = seen_on_disk(root.path(), [(1, old, new)]);
        let all = all.into_iter().map(|it| (it.from, it.to));
        all.collect::<Vec<_>>()
    };
    assert_eq!(seen("a/s/x", "b/s/x"), pairs(&[("a", "b")]));
    assert_eq!(seen("still/x", "c/x"), []);
    assert_eq!(seen("a/x", "x"), []);
    assert_eq!(seen("x", "c/x"), []);
    assert_eq!(seen("a/x", "c/y"), []);
}

#[test]
fn nothing_is_overwritten_or_leaves_the_project() {
    let root = tempfile::tempdir().unwrap();
    let place = |name: &str| root.path().join(name);
    let write = |name: &str| {
        fs::create_dir_all(place(name).parent().unwrap()).unwrap();
        fs::write(place(name), name).unwrap();
    };
    let read = |name: &str| fs::read_to_string(place(name)).ok();
    for name in [
        "a/.same",
        "b/.same",
        "a/.only",
        "a/s/.deep",
        "a/s/.same",
        "b/s/.same",
        "a/.git/config",
        "a/gone.tex",
        "a/.x/file",
        "b/.x",
    ] {
        write(name);
    }
    let stays = |it: &Path| it.ends_with("gone.tex");
    let moved = bring_rest(root.path(), "a", "b", &stays);
    assert_eq!(moved.len(), 3, "{moved:?}");
    for (name, was) in [
        ("b/.same", "b/.same"),
        ("a/.same", "a/.same"),
        ("b/.only", "a/.only"),
        ("b/s/.deep", "a/s/.deep"),
        ("b/s/.same", "b/s/.same"),
        ("a/s/.same", "a/s/.same"),
        ("b/.git/config", "a/.git/config"),
        ("a/gone.tex", "a/gone.tex"),
        ("a/.x/file", "a/.x/file"),
        ("b/.x", "b/.x"),
    ] {
        assert_eq!(read(name).as_deref(), Some(was), "{name}");
    }

    for (from, to) in [
        ("a", "../out"),
        ("a", ".git"),
        ("../a", "b"),
        ("missing", "new"),
    ] {
        assert_eq!(bring_rest(root.path(), from, to, &|_| false), []);
        assert!(!place("new").exists());
    }
    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join(".mine"), "mine").unwrap();
        std::os::unix::fs::symlink(outside.path(), place("link")).unwrap();
        assert_eq!(bring_rest(root.path(), "link", "b", &|_| false), []);
        assert_eq!(bring_rest(root.path(), "a", "link", &|_| false), []);
        assert_eq!(bring_rest(root.path(), "a", "link/in", &|_| false), []);
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
        // A link goes along as a link.
        write("c/x");
        std::os::unix::fs::symlink(outside.path(), place("c/.link")).unwrap();
        bring_rest(root.path(), "c", "d", &|_| false);
        assert!(fs::symlink_metadata(place("d/.link")).unwrap().is_symlink());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
    }
}

#[test]
fn only_the_case_of_a_name_can_change() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("p/part")).unwrap();
    fs::write(root.path().join("p/part/.hidden"), "x").unwrap();
    let moved = bring_rest(root.path(), "p/part", "p/Part", &|_| false);
    assert_eq!(moved.len(), 1);
    fs::remove_dir(root.path().join("p/part")).ok();
    let names = fs::read_dir(root.path().join("p")).unwrap();
    let names: Vec<_> = names.map(|it| it.unwrap().file_name()).collect();
    assert_eq!(names, ["Part"]);
    assert!(root.path().join("p/Part/.hidden").exists());
}
