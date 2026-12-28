use std::{fs, time::Duration};

use gpui_kit::{
    Entity, TestAppContext, VisualTestContext, base::Root, size, test::TestWindowExt as _,
};
use ream_toolchain::Versions;
use ream_typeset::latex::Trust;

use super::*;
use crate::settings::Settings;

struct Fixture {
    folder: tempfile::TempDir,
    preview: Entity<Preview>,
}

impl Fixture {
    fn new(text: &str, cx: &mut TestAppContext) -> (Self, VisualTestContext) {
        cx.update(|cx| crate::init(Settings::default(), cx));
        let folder = tempfile::tempdir().unwrap();
        let main = folder.path().join("a.typ");
        fs::write(&main, text).unwrap();
        let preview = Preview::new(None, &main, &Versions::default()).unwrap();
        let preview = cx.new(|_| preview);
        let view = preview.clone();
        let window = cx.add_window(|window, cx| Root::new(view, window, cx));
        cx.simulate_window_resize(window.into(), size(px(400.), px(300.)));
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        let fixture = Self { folder, preview };
        fixture.build(text, &mut cx);
        (fixture, cx)
    }

    fn build(&self, text: &str, cx: &mut VisualTestContext) {
        let open = vec![(self.folder.path().join("a.typ"), text.to_string())];
        self.preview
            .update(cx, |it, cx| it.refresh(open, Trust::default(), cx));
        cx.executor().advance_clock(Duration::from_secs(1));
        self.draw(cx);
    }

    fn draw(&self, cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
    }

    fn pages_read(&self, cx: &mut VisualTestContext) -> Vec<usize> {
        self.preview
            .read_with(cx, |it, _| it.reading.texts.keys().copied().collect())
    }

    fn tree(&self, cx: &mut VisualTestContext) -> serde_json::Value {
        let json = cx.update(|window, cx| {
            window.render_frame(cx);
            window.debug_a11y_tree_json()
        });
        serde_json::from_str(&json.unwrap()).unwrap()
    }

    /// What a screen reader finds in the preview, as role and text.
    fn found(&self, role: &str, cx: &mut VisualTestContext) -> Vec<String> {
        let tree = self.tree(cx);
        let nodes = tree["nodes"].as_object().unwrap().values();
        let aria = nodes.map(|it| &it["aria"]).filter(|it| it["role"] == role);
        let texts = aria.filter_map(|it| it["value"].as_str().or(it["label"].as_str()));
        let mut texts: Vec<_> = texts.map(String::from).collect();
        texts.sort();
        texts
    }

    /// Where the screen reader is.
    fn place(&self, cx: &mut VisualTestContext) -> String {
        let tree = self.tree(cx);
        let current = tree["active_descendant_focus"].as_str().unwrap();
        let aria = &tree["nodes"][current]["aria"];
        let text = aria["value"].as_str().or(aria["label"].as_str());
        text.unwrap().to_string()
    }

    fn press(&self, keys: &str, cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.press(keys, cx));
        self.draw(cx);
    }
}

const TWO_PAGES: &str = "= Title\n\nSome text.\n$ x = 1 $\n#pagebreak()\n#rect()";

#[gpui_kit::test]
fn nothing_is_read_without_a_screen_reader(cx: &mut TestAppContext) {
    let (fixture, mut cx) = Fixture::new(TWO_PAGES, cx);
    assert!(fixture.pages_read(&mut cx).is_empty());
    cx.simulate_accessibility_activation();
    fixture.draw(&mut cx);
    assert_eq!(fixture.pages_read(&mut cx), [0, 1]);
}

#[gpui_kit::test]
fn pages_say_their_text(cx: &mut TestAppContext) {
    let (fixture, mut cx) = Fixture::new(TWO_PAGES, cx);
    cx.simulate_accessibility_activation();
    fixture.draw(&mut cx);
    assert_eq!(
        fixture.found("Article", &mut cx),
        ["Page 1 of 2", "Page 2 of 2"]
    );
    assert_eq!(
        fixture.found("Label", &mut cx),
        [
            "Formula: x = 1",
            "Some text.",
            "There is no text on this page, only a picture or nothing",
            "Title"
        ]
    );
    // The old text goes with the build that it is from.
    fixture.build("Other words.", &mut cx);
    assert_eq!(fixture.found("Article", &mut cx), ["Page 1 of 1"]);
    assert_eq!(fixture.found("Label", &mut cx), ["Other words."]);
}

#[gpui_kit::test]
fn the_keyboard_reads_on(cx: &mut TestAppContext) {
    let (fixture, mut cx) = Fixture::new(TWO_PAGES, cx);
    // Without a screen reader the keys do nothing.
    cx.update(|window, cx| window.focus_next(cx));
    fixture.press("ctrl-down", &mut cx);
    let place = fixture.preview.read_with(&cx, |it, _| it.reading.place);
    assert_eq!(place, None);
    cx.simulate_accessibility_activation();
    fixture.draw(&mut cx);
    assert_eq!(fixture.place(&mut cx), "Page 1 of 2");
    let mut seen = Vec::new();
    for _ in 0..6 {
        fixture.press("ctrl-down", &mut cx);
        seen.push(fixture.place(&mut cx));
    }
    let none = "There is no text on this page, only a picture or nothing";
    // It stays at the end.
    let all = [
        "Title",
        "Some text.",
        "Formula: x = 1",
        "Page 2 of 2",
        none,
        none,
    ];
    assert_eq!(seen, all);
    fixture.press("alt-up", &mut cx);
    fixture.press("alt-up", &mut cx);
    assert_eq!(fixture.place(&mut cx), "Formula: x = 1");
    // A new build does not start from the beginning.
    fixture.build(&TWO_PAGES.replace("Some", "More"), &mut cx);
    assert_eq!(fixture.place(&mut cx), "Formula: x = 1");
    // It is shorter than where the reader was.
    fixture.build("One.", &mut cx);
    assert_eq!(fixture.place(&mut cx), "Page 1 of 1");
}

#[gpui_kit::test]
fn long_documents_are_read_in_parts(cx: &mut TestAppContext) {
    let text = "#for i in range(30) [Page #i #pagebreak(weak: true)]";
    let (fixture, mut cx) = Fixture::new(text, cx);
    cx.simulate_accessibility_activation();
    fixture.draw(&mut cx);
    assert_eq!(fixture.pages_read(&mut cx), [0, 1, 2, 3]);
    cx.update(|window, cx| window.focus_next(cx));
    fixture.press("end", &mut cx);
    let read = fixture.pages_read(&mut cx);
    assert!(read.contains(&29) && !read.contains(&3), "{read:?}");
    assert!(read.len() <= 2 * REACH + 1);
}
