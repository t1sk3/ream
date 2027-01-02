//! Two running Reams with one settings file, and files that go wrong.

use std::fs;

use gpui_kit::TestAppContext;

use super::*;

/// Another Ream that uses the same file.
fn start(cx: &TestAppContext, path: &Path) -> TestAppContext {
    let other = cx.new_app();
    other.update(|cx| {
        let (settings, trouble) = Settings::load(Some(path.to_path_buf()));
        cx.set_global(settings);
        cx.set_global(Troubles(trouble));
    });
    other
}

fn change(ream: &mut TestAppContext, change: impl FnOnce(&mut Settings)) {
    ream.update(|cx| Settings::update(cx, change));
}

fn trouble(ream: &mut TestAppContext) -> Option<Trouble> {
    ream.update(|cx| cx.default_global::<Troubles>().0.clone())
}

fn saved(path: &Path) -> Settings {
    let (settings, trouble) = Settings::load(Some(path.to_path_buf()));
    assert_eq!(trouble, None);
    settings
}

#[gpui_kit::test]
fn two_reams_keep_what_the_other_changed(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("new").join("settings.json");
    let project = |name: &str| ServerProject {
        invite: name.into(),
        folder: name.into(),
    };
    let mut one = start(cx, &path);
    change(&mut one, |it| it.server_projects.push(project("a")));
    let mut two = start(cx, &path);
    change(&mut one, |it| {
        it.appearance = Appearance::Dark;
        it.shared_shell_escape = true;
        it.server_projects.push(project("b"));
        it.words.insert("one".into());
    });
    change(&mut two, |it| {
        it.vim = true;
        it.server_projects.push(project("c"));
        it.words.insert("two".into());
    });
    let now = saved(&path);
    assert!(now.vim && now.appearance == Appearance::Dark);
    let folders: BTreeSet<_> = now.server_projects.iter().map(|it| &it.folder).collect();
    assert_eq!(folders, ["a", "b", "c"].map(PathBuf::from).iter().collect());
    assert_eq!(now.words.len(), 2);
    // The second one knows about the projects now, but looks as it did, and
    // does not allow what was allowed in a session of the first.
    two.update(|cx| {
        let settings = cx.global::<Settings>();
        assert_eq!(settings.server_projects.len(), 3);
        assert_eq!(settings.appearance, Appearance::System);
        assert!(!settings.shared_shell_escape);
    });
    // Taking away works as well, and does not come back.
    change(&mut two, |it| {
        it.server_projects.retain(|it| it.folder != Path::new("a"));
    });
    change(&mut one, |it| it.autosave = true);
    assert_eq!(saved(&path).server_projects.len(), 2);
    assert!(saved(&path).vim && saved(&path).autosave);
}

/// A Ream that was open before must not turn the popup on again, nor bring
/// back the version that was skipped.
#[gpui_kit::test]
fn what_was_said_about_new_versions_stays(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    let (mut one, mut two) = (start(cx, &path), start(cx, &path));
    change(&mut one, |it| it.no_update_popup = true);
    change(&mut one, |it| it.skipped_version = "9.1.0".into());
    change(&mut two, |it| it.vim = true);
    let next = saved(&path);
    assert!(next.vim && next.no_update_popup);
    assert_eq!(next.skipped_version, "9.1.0");
    // On again, by one that started since.
    let mut three = start(cx, &path);
    change(&mut three, |it| it.no_update_popup = false);
    change(&mut one, |it| it.autosave = true);
    assert!(!saved(&path).no_update_popup && saved(&path).autosave);
}

#[gpui_kit::test]
fn sharing_that_ended_in_one_ream_does_not_start_in_another(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    let mut one = start(cx, &path);
    change(&mut one, |it| {
        it.trusted_shared.insert("a".into());
        it.server_projects.push(ServerProject {
            invite: "a".into(),
            folder: "a".into(),
        });
    });
    let mut two = start(cx, &path);
    let look = |ream: &mut TestAppContext| {
        ream.update(|cx| {
            Settings::look_again(cx);
            cx.global::<Settings>().clone()
        })
    };
    change(&mut one, |it| {
        it.no_sharing_again = true;
        it.trusted_shared.clear();
        it.vim = true;
    });
    let now = look(&mut two);
    assert!(now.no_sharing_again && now.trusted_shared.is_empty() && !now.vim);
    // Turned on again there, it stays off here until the user turns it on
    // here too, or starts Ream again.
    change(&mut one, |it| it.no_sharing_again = false);
    assert!(look(&mut two).no_sharing_again);
    change(&mut two, |it| it.no_sharing_again = false);
    assert!(!look(&mut two).no_sharing_again && !saved(&path).no_sharing_again);
    // Without a file that can be read, all stays as it is.
    for text in [Some("{ nonsense"), None] {
        match text {
            Some(text) => fs::write(&path, text).unwrap(),
            None => fs::remove_file(&path).unwrap(),
        }
        assert_eq!(look(&mut two).server_projects.len(), 1);
    }
}

#[gpui_kit::test]
fn what_a_newer_ream_wrote_stays(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    fs::write(&path, r#"{ "from_the_future": [1, 2], "vim": false }"#).unwrap();
    let mut ream = start(cx, &path);
    change(&mut ream, |it| it.vim = true);
    let text = fs::read_to_string(&path).unwrap();
    let all: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(all["from_the_future"], serde_json::json!([1, 2]));
    assert_eq!(all["vim"], true);
}

#[gpui_kit::test]
fn a_damaged_file_is_put_aside_and_said(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    fs::write(&path, "{ nonsense").unwrap();
    let mut ream = start(cx, &path);
    let old = path.with_extension("json.bad");
    assert_eq!(trouble(&mut ream), Some(Trouble::Damaged(old.clone())));
    assert_eq!(fs::read_to_string(&old).unwrap(), "{ nonsense");
    // It is still said after a change, which writes a new file.
    change(&mut ream, |it| it.vim = true);
    assert_eq!(trouble(&mut ream), Some(Trouble::Damaged(old.clone())));
    // Damaged while Ream runs: it writes all that it knows, and the first
    // damaged one stays too.
    fs::write(&path, "").unwrap();
    change(&mut ream, |it| it.autosave = true);
    let second = path.with_extension("json.bad2");
    assert_eq!(trouble(&mut ream), Some(Trouble::Damaged(second)));
    assert!(old.exists());
    assert!(saved(&path).vim && saved(&path).autosave);
}

#[gpui_kit::test]
fn what_could_not_be_saved_goes_with_the_next_change(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("ream");
    let path = place.join("settings.json");
    let mut ream = start(cx, &path);
    // A file where the folder should be.
    fs::write(&place, "").unwrap();
    change(&mut ream, |it| it.vim = true);
    assert!(matches!(trouble(&mut ream), Some(Trouble::NotSaved(_))));
    fs::remove_file(&place).unwrap();
    // Another Ream was quicker.
    let mut other = start(cx, &path);
    change(&mut other, |it| it.name = "Ada".into());
    change(&mut ream, |it| it.autosave = true);
    assert_eq!(trouble(&mut ream), None);
    let now = saved(&path);
    assert!(now.vim && now.autosave);
    assert_eq!(now.name, "Ada");
    // Nothing else is left behind.
    let mut names: Vec<_> = fs::read_dir(&place)
        .unwrap()
        .map(|it| it.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["settings.json", "settings.json.lock"]);
}

#[gpui_kit::test]
fn short_codes_that_are_not_understood_stay_in_the_file(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("settings.json");
    // One is damaged, one is from a newer Ream, and one has something more.
    let text = r#"{"vim": true, "short_codes": {
        "eg": {"typst": "for example", "colour": "red"},
        "bad": 5,
        "new": {"place": "title", "typst": "x"}
    }}"#;
    fs::write(&path, text).unwrap();
    let (mut one, mut two) = (start(cx, &path), start(cx, &path));
    assert_eq!(trouble(&mut one), None);
    let own = |text: &str| OwnCode {
        latex: text.into(),
        ..OwnCode::default()
    };
    change(&mut one, |it| {
        assert!(it.vim);
        assert_eq!(it.short_codes.len(), 1);
        it.short_codes.insert("a".into(), own("one"));
    });
    // Another Ream that started before that adds one too.
    change(&mut two, |it| {
        it.short_codes.insert("b".into(), own("two"));
        it.short_codes.get_mut("eg").unwrap().latex = "e.g.".into();
    });
    two.update(|cx| assert_eq!(cx.global::<Settings>().short_codes.len(), 3));
    let file: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let codes = &file["short_codes"];
    assert_eq!(codes["bad"], 5);
    assert_eq!(codes["new"]["place"], "title");
    assert_eq!(codes["eg"]["colour"], "red");
    assert_eq!(codes["eg"]["typst"], "for example");
    assert_eq!(codes["eg"]["latex"], "e.g.");
    assert_eq!(codes["a"]["latex"], "one");
    assert_eq!(codes["b"]["latex"], "two");
    change(&mut two, |it| {
        it.short_codes.remove("a");
    });
    assert_eq!(saved(&path).short_codes.len(), 2);
    // All of it damaged.
    fs::write(&path, r#"{"vim": true, "short_codes": []}"#).unwrap();
    assert!(saved(&path).vim);
}
