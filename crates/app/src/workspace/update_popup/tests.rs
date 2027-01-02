use gpui_kit::{
    AppContext as _, Entity, TestAppContext, VisualTestContext, component::Root,
    test::TestWindowExt as _,
};
use ream_toolchain::repository::PackageManager;

use super::*;
use crate::workspace::{Start, Updating};

fn newer(version: &str) -> Newer {
    Newer {
        version: version.parse().unwrap(),
        page: format!("https://github.com/t1sk3/ream/releases/tag/v{version}"),
        assets: Vec::new(),
    }
}

/// A Ream that heard of version 9.1.0 and keeps what it told in `folder`.
fn ream<'a>(
    folder: &Path,
    settings: Settings,
    cx: &'a mut TestAppContext,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    cx.update(|cx| crate::init(settings, cx));
    let mut workspace = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Workspace::new(Start::Welcome, Vec::new(), window, cx));
        workspace = Some(view.clone());
        Root::new(view, window, cx)
    });
    let workspace = workspace.unwrap();
    workspace.update_in(cx, |this, window, cx| {
        this.update_popup.folder = Some(folder.to_path_buf());
        this.newer = Some(newer("9.1.0"));
        this.tell_of_update(window, cx);
    });
    cx.run_until_parked();
    (workspace, cx)
}

fn is_shown(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> bool {
    workspace.update_in(cx, |this, window, cx| {
        this.render_update_popup(window, cx).is_some()
    })
}

fn wait(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(LOOK * 2);
    cx.run_until_parked();
}

#[gpui_kit::test]
fn it_comes_once_for_each_version(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (first, cx) = ream(folder.path(), Settings::default(), cx);
    assert!(is_shown(&first, cx));
    first.update(cx, |this, cx| this.close_update_popup(cx));
    assert!(!is_shown(&first, cx));
    // The notice stays.
    first.update(cx, |this, cx| {
        assert!(this.render_update_offer(cx).is_some());
        assert_eq!(cx.global::<Settings>().skipped_version, "");
    });
    // At the next start, and in another Ream that is open at the same time.
    first.update_in(cx, |this, window, cx| this.tell_of_update(window, cx));
    wait(cx);
    assert!(!is_shown(&first, cx));
    // The version after it.
    first.update_in(cx, |this, window, cx| {
        this.newer = Some(newer("9.2.0"));
        this.tell_of_update(window, cx);
    });
    wait(cx);
    assert!(is_shown(&first, cx));
    // Nothing is left of the versions before.
    let files = fs::read_dir(folder.path()).unwrap().count();
    assert_eq!(files, 1);
}

#[test]
fn of_several_only_one_tells() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path().join("ream");
    let newer = newer("9.1.0");
    let first = std::thread::scope(|scope| {
        let all: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| is_first_to_tell(&folder, &newer)))
            .collect();
        let all = all.into_iter().map(|it| it.join().unwrap());
        all.filter(|it| *it).count()
    });
    assert_eq!(first, 1);
    // Where it cannot be noted, it would come at every start.
    let file = folder.join("file");
    fs::write(&file, "").unwrap();
    assert!(!is_first_to_tell(&file, &newer));
}

#[gpui_kit::test]
fn it_waits_until_nothing_else_is_open(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (workspace, cx) = ream(folder.path(), Settings::default(), cx);
    workspace.update_in(cx, |this, window, cx| {
        this.close_update_popup(cx);
        this.newer = Some(newer("9.2.0"));
        about::open_about(window, cx);
        this.tell_of_update(window, cx);
    });
    wait(cx);
    workspace.read_with(cx, |this, _| assert!(!this.update_popup.is_shown));
    cx.update(|window, cx| window.close_dialog(cx));
    wait(cx);
    assert!(is_shown(&workspace, cx));
    // A dialog that is opened later covers it.
    cx.update(about::open_about);
    cx.run_until_parked();
    assert!(!is_shown(&workspace, cx));
    cx.update(|window, cx| window.close_dialog(cx));
    cx.run_until_parked();
    assert!(is_shown(&workspace, cx));
}

#[gpui_kit::test]
fn it_leaves_the_focus_where_it_is(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (workspace, cx) = ream(folder.path(), Settings::default(), cx);
    workspace.update_in(cx, |this, window, cx| {
        this.close_update_popup(cx);
        this.new_document(window, cx);
    });
    cx.run_until_parked();
    let before = cx.update(|window, cx| window.focused(cx));
    assert!(before.is_some());
    workspace.update_in(cx, |this, window, cx| {
        this.newer = Some(newer("9.2.0"));
        this.tell_of_update(window, cx);
    });
    wait(cx);
    assert!(is_shown(&workspace, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        assert_eq!(window.focused(cx), before);
    });
}

#[gpui_kit::test]
fn it_does_not_come_when_turned_off(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut settings = Settings::default();
    settings.no_update_popup = true;
    let (workspace, cx) = ream(folder.path(), settings, cx);
    wait(cx);
    assert!(!is_shown(&workspace, cx));
    workspace.update(cx, |this, cx| {
        assert!(this.render_update_offer(cx).is_some());
    });
    // Nor was the version used up.
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[gpui_kit::test]
fn it_goes_with_the_version_that_is_skipped(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (workspace, cx) = ream(folder.path(), Settings::default(), cx);
    workspace.update(cx, |this, cx| this.skip_update(cx));
    assert!(!is_shown(&workspace, cx));
    workspace.update_in(cx, |this, window, cx| {
        assert!(this.render_update_offer(cx).is_none());
        assert_eq!(cx.global::<Settings>().skipped_version, "9.1.0");
        this.tell_of_update(window, cx);
    });
    wait(cx);
    assert!(!is_shown(&workspace, cx));
}

#[gpui_kit::test]
fn it_offers_what_fits_the_installation(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (workspace, cx) = ream(folder.path(), Settings::default(), cx);
    workspace.update(cx, |this, cx| {
        // Only the page, for a package that was downloaded.
        assert!(this.render_update_step(true, cx).is_none());
        this.updated_by = Some(PackageManager::Apt);
        assert!(this.render_update_step(true, cx).is_some());
        this.updated_by = None;
        this.updates_itself = true;
        assert!(this.render_update_step(true, cx).is_some());
        // How far it is stays in sight.
        this.updating = Some(Updating::Downloading);
    });
    assert!(is_shown(&workspace, cx));
}
