//! Folders that hold files which only one computer has.

use super::*;

impl Trio {
    fn hide(&self, who: usize, name: &str) {
        fs::write(self.file(who, name), format!("{name} of {who}")).unwrap();
    }

    /// What a hidden file has in it.
    fn hidden(&self, who: usize, name: &str) -> Option<String> {
        fs::read_to_string(self.file(who, name)).ok()
    }

    /// Like [`Self::settle`], without the empty folders: one with a hidden
    /// file in it is not empty, which differs between them.
    fn settle_files(&mut self) -> Vec<(String, String)> {
        let mut states = self.arrive();
        for state in &mut states {
            state.retain(|it| !it.0.ends_with('/'));
        }
        assert_eq!(states[0], states[1]);
        assert_eq!(states[0], states[2]);
        states.remove(0)
    }
}

fn thesis() -> Trio {
    Trio::new(|folder| {
        fs::create_dir_all(folder.join("parts/deep")).unwrap();
        for name in ["main.tex", "parts/a.tex", "parts/deep/b.tex"] {
            fs::write(folder.join(name), name).unwrap();
        }
    })
}

#[test]
fn hidden_files_go_along_when_someone_renames_their_folder() {
    let mut trio = thesis();
    for who in 0..3 {
        trio.hide(who, "parts/.gitignore");
        trio.hide(who, "parts/deep/.notes");
    }
    trio.rename(1, "parts", "chapters");
    // Nobody hears which hidden files there are.
    let said = format!("{:?}", trio.to_host);
    assert!(!said.contains(".gitignore") && !said.contains(".notes"));
    trio.settle_files();
    for who in 0..3 {
        assert!(!trio.file(who, "parts").exists(), "copy {who}");
        let ours = trio.hidden(who, "chapters/.gitignore").unwrap();
        assert_eq!(ours, format!("parts/.gitignore of {who}"));
        assert!(trio.hidden(who, "chapters/deep/.notes").is_some());
    }
    // Back again, by the host, and into another folder.
    trio.rename(0, "chapters", "parts");
    trio.settle_files();
    fs::create_dir(trio.file(2, "old")).unwrap();
    trio.look(2);
    trio.rename(2, "parts/deep", "old/deep");
    trio.settle_files();
    for who in 0..3 {
        assert!(!trio.file(who, "chapters").exists());
        assert!(trio.hidden(who, "parts/.gitignore").is_some());
        assert!(trio.hidden(who, "old/deep/.notes").is_some());
        assert!(!trio.file(who, "parts/deep").exists());
    }
}

#[test]
fn moving_the_last_file_out_is_no_rename() {
    let mut trio = thesis();
    trio.hide(0, "parts/deep/.notes");
    trio.rename(1, "parts/deep/b.tex", "parts/b.tex");
    trio.settle_files();
    assert!(trio.hidden(0, "parts/deep/.notes").is_some());
    // Also if a rename of its new folder follows.
    trio.rename(1, "parts", "chapters");
    trio.settle_files();
    assert!(trio.hidden(0, "chapters/deep/.notes").is_some());
}

#[test]
fn a_folder_of_which_nobody_knows_is_not_mentioned() {
    let mut trio = thesis();
    fs::create_dir(trio.file(1, "private")).unwrap();
    trio.hide(1, "private/.diary");
    trio.look(1);
    trio.settle_files();
    trio.rename(1, "private", "secret");
    assert!(trio.to_host.is_empty(), "{:?}", trio.to_host);
    // Nor what a folder is called that is hidden from now on.
    trio.rename(1, "parts", ".parts");
    let said = format!("{:?}", trio.to_host);
    assert!(!said.contains(".parts"), "{said}");
}

#[test]
fn both_rename_the_same_folder() {
    // Who sends first, and who is heard first.
    for (one, two) in [(1, 2), (2, 1), (0, 1), (1, 0)] {
        let mut trio = thesis();
        for who in 0..3 {
            trio.hide(who, "parts/.gitignore");
        }
        trio.rename(one, "parts", "one");
        trio.rename(two, "parts", "two");
        let state = trio.settle_files();
        let folder = state.iter().find(|it| it.0.ends_with("/a.tex")).unwrap();
        let folder = folder.0.split('/').next().unwrap();
        for who in 0..3 {
            let name = format!("{folder}/.gitignore");
            let place = trio.hidden(who, &name);
            assert!(place.is_some(), "copy {who}, {one} and {two}, {state:?}");
            for old in ["parts", "one", "two"].iter().filter(|it| **it != folder) {
                assert!(!trio.file(who, old).exists(), "{old} at {who}");
            }
        }
    }
}

#[test]
fn a_folder_and_the_one_around_it_are_renamed_at_once() {
    for (one, two) in [(1, 2), (2, 1)] {
        let mut trio = thesis();
        for who in 0..3 {
            trio.hide(who, "parts/.gitignore");
            trio.hide(who, "parts/deep/.notes");
        }
        trio.rename(one, "parts", "chapters");
        trio.rename(two, "parts/deep", "parts/low");
        trio.settle_files();
        for folder in &trio.folders {
            let all = walk(folder.path());
            let count = |name: &str| all.iter().filter(|it| it.ends_with(name)).count();
            assert_eq!((count(".gitignore"), count(".notes")), (1, 1), "{all:?}");
        }
    }
}

fn walk(folder: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
}

#[test]
fn what_is_in_the_way_stays_and_so_does_the_hidden_file() {
    let mut trio = thesis();
    trio.hide(0, "parts/.gitignore");
    trio.hide(0, "parts/.other");
    fs::create_dir(trio.file(0, "chapters")).unwrap();
    trio.hide(0, "chapters/.gitignore");
    trio.rename(1, "parts", "chapters");
    trio.settle_files();
    let read = |name| trio.hidden(0, name).unwrap();
    assert_eq!(read("chapters/.gitignore"), "chapters/.gitignore of 0");
    assert_eq!(read("parts/.gitignore"), "parts/.gitignore of 0");
    assert_eq!(read("chapters/.other"), "parts/.other of 0");
}

#[test]
fn a_folder_that_others_still_use_keeps_its_hidden_files() {
    let mut trio = thesis();
    trio.hide(0, "parts/.gitignore");
    // While one renames it, the other adds something.
    fs::write(trio.file(2, "parts/new.tex"), "new").unwrap();
    trio.look(2);
    trio.rename(1, "parts", "chapters");
    let state = trio.settle_files();
    assert!(state.iter().any(|it| it.0 == "parts/new.tex"));
    assert!(trio.hidden(0, "parts/.gitignore").is_some());
}

#[test]
fn a_rename_can_change_only_the_case() {
    let mut trio = thesis();
    for who in 0..3 {
        trio.hide(who, "parts/.gitignore");
    }
    trio.rename(1, "parts", "Parts");
    let state = trio.settle_files();
    assert!(state.iter().any(|it| it.0 == "Parts/a.tex"), "{state:?}");
    for who in 0..3 {
        let names = fs::read_dir(trio.folders[who].path()).unwrap();
        let names = names.map(|it| it.unwrap().file_name().into_string().unwrap());
        let names: BTreeSet<_> = names.collect();
        assert_eq!(names, ["Parts", "main.tex"].map(String::from).into());
        assert!(trio.hidden(who, "Parts/.gitignore").is_some());
    }
}

#[test]
fn an_empty_folder_and_renames_by_other_programs_count_too() {
    let mut trio = thesis();
    fs::create_dir_all(trio.file(1, "empty/in")).unwrap();
    trio.look(1);
    trio.settle_files();
    trio.hide(2, "empty/in/.mine");
    trio.rename(1, "empty", "full");
    trio.settle_files();
    assert!(trio.hidden(2, "full/in/.mine").is_some());
    assert!(!trio.file(2, "empty").exists());

    trio.hide(2, "parts/.gitignore");
    fs::rename(trio.file(1, "parts"), trio.file(1, "chapters")).unwrap();
    trio.look(1);
    trio.settle_files();
    assert!(trio.hidden(2, "chapters/.gitignore").is_some());
    assert!(!trio.file(2, "parts").exists());
}

#[test]
fn older_versions_still_work() {
    // A host from before does not pass it on, and an older guest never says it.
    let mut trio = thesis();
    trio.hide(2, "parts/.gitignore");
    trio.rename(1, "parts", "chapters");
    trio.to_host
        .retain(|it| !matches!(it.1, Message::FolderMoved(_)));
    let state = trio.settle_files();
    assert!(state.iter().any(|it| it.0 == "chapters/deep/b.tex"));
    assert!(trio.hidden(2, "parts/.gitignore").is_some());
}

#[test]
fn a_hostile_rename_changes_nothing() {
    let mut trio = thesis();
    trio.hide(0, "parts/.gitignore");
    let ids: Vec<_> = trio.copies[0].files.keys().copied().collect();
    for (from, to) in [
        ("parts", "../out"),
        ("parts", ".git/hooks"),
        ("../other", "parts"),
        (".git", "parts"),
    ] {
        let rename = FolderRename {
            from: from.into(),
            to: to.into(),
            files: ids.clone(),
        };
        let message = Message::FolderMoved(rename);
        assert!(trio.copies[0].take(message).is_err());
    }
    // Nor does one that is not true: nothing has moved.
    let rename = FolderRename::new("parts", "elsewhere", ids).unwrap();
    let taken = trio.copies[0].take(Message::FolderMoved(rename)).unwrap();
    assert_eq!(taken.changes, []);
    assert!(trio.hidden(0, "parts/.gitignore").is_some());
    assert!(!trio.file(0, "elsewhere").exists());
}

#[test]
fn hidden_files_are_never_lost() {
    const FOLDERS: [&str; 5] = ["a", "b", "c", "a/in", "b/in"];
    for seed in 1..=300u64 {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut random = |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 20) as usize % below
        };
        let mut trio = Trio::new(|folder| {
            for name in ["a/in", "b"] {
                fs::create_dir_all(folder.join(name)).unwrap();
                fs::write(folder.join(name).join("x.tex"), name).unwrap();
            }
        });
        let mut hidden = [0; 3];
        for step in 0..60 {
            let who = random(3);
            let (from, to) = (FOLDERS[random(5)], FOLDERS[random(5)]);
            let (old, new) = (trio.file(who, from), trio.file(who, to));
            match random(8) {
                0 if old.is_dir() => {
                    let place = old.join(format!(".{}", ["same", "other"][random(2)]));
                    if !place.exists() {
                        fs::write(place, format!("{step}")).unwrap();
                        hidden[who] += 1;
                    }
                }
                1 if old.is_dir() => {
                    fs::write(old.join(format!("{step}.tex")), format!("{step}")).unwrap();
                    trio.look(who);
                }
                2 | 3 => {
                    let has_room = new.parent().is_some_and(Path::is_dir) && !new.exists();
                    if old.is_dir() && has_room && !new.starts_with(&old) {
                        trio.copies[who].write_files(&NONE).unwrap();
                        trio.rename(who, from, to);
                    }
                }
                _ => trio.deliver_one(random(3)),
            }
        }
        trio.settle_files();
        for (who, expected) in hidden.into_iter().enumerate() {
            let all = walk(trio.folders[who].path());
            let is_hidden = |it: &&PathBuf| {
                let name = it.file_name().unwrap();
                name == ".same" || name == ".other"
            };
            let found = all.iter().filter(is_hidden).count();
            assert_eq!(found, expected, "seed {seed}, copy {who}: {all:?}");
        }
    }
}

#[test]
fn those_who_were_away_catch_up() {
    let pair = Pair::new();
    for name in ["parts/in/a.tex", "plain/b.tex"] {
        fs::create_dir_all(pair.file(0, name).parent().unwrap()).unwrap();
        fs::write(pair.file(0, name), name).unwrap();
    }
    pair.meet(true);
    fs::write(pair.file(1, "parts/.gitignore"), "mine").unwrap();
    fs::write(pair.file(1, "parts/in/.notes"), "mine").unwrap();
    fs::write(pair.file(1, "plain/.keep-me"), "mine").unwrap();
    // The host goes on alone: twice another name, seen only on disk.
    for (from, to) in [("parts", "chapters"), ("chapters/in", "chapters/out")] {
        fs::rename(pair.file(0, from), pair.file(0, to)).unwrap();
        let store = Some(pair.stores[0].path());
        let mut host = SharedProject::share(pair.folders[0].path(), &[], store).unwrap();
        host.save(true).unwrap();
    }
    // And moves a single file.
    fs::write(pair.file(0, "plain/.keep-me"), "host").unwrap();
    fs::rename(pair.file(0, "plain/b.tex"), pair.file(0, "b.tex")).unwrap();
    pair.meet(true);
    assert!(pair.file(1, "chapters/.gitignore").exists());
    assert!(pair.file(1, "chapters/out/.notes").exists());
    assert!(!pair.file(1, "parts").exists());
    assert!(pair.file(1, "plain/.keep-me").exists());

    // The guest renames one alone, and tells it on coming back.
    fs::write(pair.file(0, "chapters/.host"), "host").unwrap();
    fs::rename(pair.file(1, "chapters"), pair.file(1, "parts")).unwrap();
    pair.meet(true);
    assert!(pair.file(0, "parts/.host").exists());
    assert!(!pair.file(0, "chapters").exists());
}
