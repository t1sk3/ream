use gpui_kit::{
    AppContext as _, Entity, EntityInputHandler as _, TestAppContext, WindowHandle, base::Root,
    red, test::TestWindowExt as _,
};
use ream_collab::SharedText;
use ream_project::TextEdit;
use ream_typeset::{Place, Problem};

use super::{PeerCaret, SharedEditor};

mod brackets;
mod short_codes;

struct Session {
    window: WindowHandle<Root>,
    editor: Entity<SharedEditor>,
    /// A collaborator without a user interface.
    peer: SharedText,
}

impl Session {
    fn start(text: &str, cx: &mut TestAppContext) -> Self {
        Self::start_in("latex", text, cx)
    }

    fn start_in(language: &'static str, text: &str, cx: &mut TestAppContext) -> Self {
        cx.update(|cx| crate::init(Default::default(), cx));
        let doc = SharedText::new(text).unwrap();
        let peer = SharedText::from_snapshot(&doc.snapshot().unwrap()).unwrap();
        let mut editor = None;
        let window = cx.add_window(|window, cx| {
            let view = cx.new(|cx| SharedEditor::new(doc, language, window, cx));
            editor = Some(view.clone());
            Root::new(view, window, cx)
        });
        let session = Self {
            window,
            editor: editor.unwrap(),
            peer,
        };
        session.with_window(cx, |editor, window, cx| {
            window.render_frame(cx);
            let state = editor.read(cx).state.clone();
            state.update(cx, |state, cx| state.focus(window, cx));
            window.render_frame(cx);
        });
        session
    }

    fn with_window<R>(
        &self,
        cx: &mut TestAppContext,
        f: impl FnOnce(&Entity<SharedEditor>, &mut gpui_kit::Window, &mut gpui_kit::App) -> R,
    ) -> R {
        let result = cx
            .update_window(self.window.into(), |_, window, cx| {
                f(&self.editor, window, cx)
            })
            .unwrap();
        cx.run_until_parked();
        result
    }

    fn caret(&self, at: usize, cx: &mut TestAppContext) {
        self.with_window(cx, |editor, _, cx| {
            let state = editor.read(cx).state.clone();
            state.update(cx, |state, cx| state.set_selected_range(at..at, cx));
        });
    }

    fn type_text(&self, text: &str, cx: &mut TestAppContext) {
        self.with_window(cx, |_, window, cx| window.input(text, cx));
    }

    /// An unfinished character from an input method.
    fn compose(&self, text: &str, cx: &mut TestAppContext) {
        self.with_window(cx, |editor, window, cx| {
            let state = editor.read(cx).state.clone();
            state.update(cx, |state, cx| {
                state.replace_and_mark_text_in_range(None, text, None, window, cx);
            });
        });
    }

    fn press(&self, keys: &str, cx: &mut TestAppContext) {
        self.with_window(cx, |_, window, cx| window.press(keys, cx));
    }

    /// With time for each to do its work, as for a person.
    fn keys(&self, keys: &str, cx: &mut TestAppContext) {
        cx.simulate_keystrokes(self.window.into(), keys);
        cx.run_until_parked();
    }

    /// The collaborator edits, and the update arrives here.
    fn peer_edits(&mut self, edit: TextEdit, cx: &mut TestAppContext) {
        self.pull(cx);
        let before = self.peer.version();
        self.peer.apply_local(&[edit]).unwrap();
        let update = self.peer.updates_since(&before).unwrap();
        self.with_window(cx, |editor, window, cx| {
            editor.update(cx, |editor, cx| editor.receive(update, window, cx).unwrap());
        });
    }

    fn pull(&mut self, cx: &mut TestAppContext) {
        let update = self
            .editor
            .read_with(cx, |editor, _| {
                editor.doc.updates_since(&self.peer.version())
            })
            .unwrap();
        self.peer.import(&update).unwrap();
    }

    /// Everyone must see the same text.
    fn expect(&mut self, text: &str, cx: &mut TestAppContext) {
        self.pull(cx);
        assert_eq!(self.peer.text(), text);
        self.editor.read_with(cx, |editor, cx| {
            assert_eq!(editor.text(), text);
            assert_eq!(editor.state.read(cx).text().to_string(), text);
            assert_eq!(editor.replayed, 0);
        });
    }

    fn selection(&self, cx: &mut TestAppContext) -> std::ops::Range<usize> {
        self.editor
            .read_with(cx, |editor, cx| editor.state.read(cx).selected_range())
    }
}

#[gpui_kit::test]
fn typing_and_remote_edits_merge(cx: &mut TestAppContext) {
    let mut session = Session::start("één\nlast", cx);
    session.caret(6, cx);
    session.type_text("local ", cx);
    session.peer_edits(TextEdit::new(0..0, "🎉 remote (\n"), cx);
    session.type_text("more ", cx);
    session.expect("🎉 remote (\néén\nlocal more last", cx);
}

#[gpui_kit::test]
fn remote_edits_leave_the_caret_in_place(cx: &mut TestAppContext) {
    let mut session = Session::start("one two", cx);
    session.with_window(cx, |editor, _, cx| {
        let state = editor.read(cx).state.clone();
        state.update(cx, |state, cx| state.set_selected_range(4..7, cx));
    });
    session.peer_edits(TextEdit::new(0..3, "longer"), cx);
    assert_eq!(session.selection(cx), 7..10);
    session.expect("longer two", cx);
}

#[gpui_kit::test]
fn remote_edits_above_leave_the_view_in_place(cx: &mut TestAppContext) {
    let text: String = (0..300).map(|it| format!("line {it}\n")).collect();
    let mut session = Session::start(&text, cx);
    let top_line = |session: &Session, cx: &mut TestAppContext| {
        session.with_window(cx, |editor, window, cx| {
            window.render_frame(cx);
            let state = editor.read(cx).state.read(cx);
            let bounds = state.input_bounds();
            let at = state
                .index_for_mouse_position(
                    bounds.origin + gpui_kit::point(gpui_kit::px(1.), gpui_kit::px(1.)),
                )
                .0;
            let text = state.text().to_string();
            text[at..].lines().next().unwrap_or_default().to_owned()
        })
    };
    session.with_window(cx, |editor, window, cx| {
        let state = editor.read(cx).state.clone();
        let line_height = state.read(cx).line_height().unwrap();
        state.update(cx, |state, cx| {
            state.set_scroll_y_f64(-f64::from(f32::from(line_height)) * 100., cx)
        });
        window.render_frame(cx);
    });
    let before = top_line(&session, cx);
    assert_ne!(before, "line 0");
    session.peer_edits(TextEdit::new(0..0, "new\n".repeat(10)), cx);
    assert_eq!(top_line(&session, cx), before);
    // Lines removed above, and an edit below, which changes nothing.
    session.peer_edits(TextEdit::new(0..40, ""), cx);
    session.peer_edits(TextEdit::new(text.len() - 9..text.len() - 9, "\n\n"), cx);
    assert_eq!(top_line(&session, cx), before);
}

#[gpui_kit::test]
fn viewers_see_edits_of_others_as_they_happen(cx: &mut TestAppContext) {
    let mut session = Session::start("one", cx);
    session.with_window(cx, |editor, _, cx| {
        editor.update(cx, |editor, cx| editor.set_read_only(true, cx));
    });
    session.peer_edits(TextEdit::new(3..3, " two"), cx);
    session.with_window(cx, |editor, window, cx| {
        window.render_frame(cx);
        assert_eq!(editor.read(cx).state.read(cx).text().to_string(), "one two");
    });
    // And still cannot type.
    session.type_text("no ", cx);
    session.expect("one two", cx);
}

#[gpui_kit::test]
fn undo_only_reverts_local_typing(cx: &mut TestAppContext) {
    let mut session = Session::start("base", cx);
    session.caret(0, cx);
    session.type_text("mine ", cx);
    session.peer_edits(TextEdit::new(9..9, " theirs"), cx);
    session.expect("mine base theirs", cx);
    session.press(crate::key!("z"), cx);
    session.expect("base theirs", cx);
    session.press(crate::key!("z"), cx);
    session.expect("base theirs", cx);
}

#[gpui_kit::test]
fn peer_carets_follow_edits(cx: &mut TestAppContext) {
    let session = Session::start("one two", cx);
    session.with_window(cx, |editor, window, cx| {
        editor.update(cx, |editor, cx| {
            let peer = PeerCaret {
                anchor: 4,
                head: 7,
                color: red(),
                name: "Ada".into(),
            };
            editor.set_peers(vec![peer], cx);
        });
        window.render_frame(cx);
    });
    session.caret(0, cx);
    session.type_text("xx", cx);
    session.editor.read_with(cx, |editor, cx| {
        assert_eq!((editor.peers[0].anchor, editor.peers[0].head), (6, 9));
        assert_eq!(editor.peer_selections.get_ranges(cx), vec![6..9]);
    });
}

#[gpui_kit::test]
fn composing_a_character_keeps_concurrent_edits(cx: &mut TestAppContext) {
    let mut session = Session::start("one two three", cx);
    session.caret(3, cx);
    session.compose("´", cx);

    // The peer has not seen the composition, nor we the peer's edit.
    let before = session.peer.version();
    session
        .peer
        .apply_local(&[TextEdit::new(8..8, "and ")])
        .unwrap();
    let update = session.peer.updates_since(&before).unwrap();
    session.with_window(cx, |editor, window, cx| {
        editor.update(cx, |editor, cx| editor.receive(update, window, cx).unwrap());
    });
    session.editor.read_with(cx, |editor, cx| {
        assert_eq!(editor.waiting.len(), 1);
        assert!(editor.state.read(cx).is_composing());
    });

    session.with_window(cx, |editor, window, cx| {
        let state = editor.read(cx).state.clone();
        state.update(cx, |state, cx| {
            state.replace_text_in_range(None, "é", window, cx);
        });
    });
    session.expect("oneé two and three", cx);
}

#[gpui_kit::test]
fn a_cancelled_composition_changes_nothing(cx: &mut TestAppContext) {
    let mut session = Session::start("ab", cx);
    session.caret(1, cx);
    session.compose("´", cx);
    session.compose("", cx);
    session.peer_edits(TextEdit::new(0..0, "x"), cx);
    session.type_text("y", cx);
    session.expect("xayb", cx);
}

#[test]
fn changed_lines_become_small_edits() {
    let check = |old: &str, new: &str, count: usize| {
        let edits = super::line_edits(old, new);
        assert_eq!(edits.len(), count, "{edits:?}");
        let mut text = old.to_string();
        for edit in edits.iter().rev() {
            text.replace_range(edit.range.clone(), &edit.new_text);
        }
        assert_eq!(text, new);
    };
    check("a\nb\nc\nd", "  a\nb\n  c\nd", 2);
    check("a\nb\nc\n", "a\nx\ny\nc\n", 1);
    check("", "a\n", 1);
    check("a\n\n\nb", "", 1);
    // Only a line feed ends a line for us.
    check("a\rb\nc\r\nd", "a\rx\nc\r\ny", 2);
    check("a\nb", "a\r\r\nb", 1);
    check("é\n", "é\n", 0);
}

#[gpui_kit::test]
fn vim_keys_edit_the_text(cx: &mut TestAppContext) {
    let session = Session::start("one two\nthree", cx);
    cx.update(|cx| cx.global_mut::<crate::settings::Settings>().vim = true);
    let press = |keys: &str, cx: &mut TestAppContext| {
        cx.simulate_keystrokes(session.window.into(), keys);
        cx.run_until_parked();
    };
    let state = |cx: &mut TestAppContext| {
        session.with_window(cx, |editor, _, cx| {
            let editor = editor.read(cx);
            let text = editor.state.read(cx).text().to_string();
            assert_eq!(text, editor.doc.text());
            (text, editor.state.read(cx).cursor())
        })
    };
    session.caret(0, cx);
    press("w x", cx);
    assert_eq!(state(cx), ("one wo\nthree".into(), 4));
    // Each command is undone alone, however fast they come.
    press("d d p", cx);
    assert_eq!(state(cx), ("three\none wo".into(), 6));
    press("u", cx);
    assert_eq!(state(cx).0, "three");
    press("u", cx);
    assert_eq!(state(cx).0, "one wo\nthree");
    press("ctrl-r u u", cx);
    assert_eq!(state(cx), ("one two\nthree".into(), 4));
    // What is typed goes the usual way.
    press("c w", cx);
    cx.simulate_input(session.window.into(), "new ");
    press("escape", cx);
    assert_eq!(state(cx), ("one new \nthree".into(), 7));
    press("j 0 .", cx);
    assert_eq!(state(cx).0, "one new \nnew ");
    press("\" + y y", cx);
    let copied = cx.read_from_clipboard().and_then(|it| it.text());
    assert_eq!(copied.as_deref(), Some("new \n"));
    // Without Vim, letters are letters again.
    cx.update(|cx| cx.global_mut::<crate::settings::Settings>().vim = false);
    session.with_window(cx, |_, window, _| window.refresh());
    session.caret(0, cx);
    cx.simulate_input(session.window.into(), "x");
    assert_eq!(state(cx).0, "xone new \nnew ");
}

fn vim_session(text: &str, cx: &mut TestAppContext) -> Session {
    let session = Session::start(text, cx);
    cx.update(|cx| cx.global_mut::<crate::settings::Settings>().vim = true);
    session.caret(0, cx);
    session
}

#[gpui_kit::test]
fn vim_undoes_long_commands_at_once(cx: &mut TestAppContext) {
    let mut session = vim_session("a\nb\nc", cx);
    // A macro, with typing and a command of the editor in it.
    session.keys("q q shift-a", cx);
    session.type_text("!?", cx);
    session.keys("escape j q", cx);
    session.expect("a!?\nb\nc", cx);
    session.keys("2 @ q", cx);
    session.expect("a!?\nb!?\nc!?", cx);
    session.keys("u", cx);
    session.expect("a!?\nb\nc", cx);
    session.keys("ctrl-r", cx);
    session.expect("a!?\nb!?\nc!?", cx);
    session.keys("u u", cx);
    session.expect("a\nb\nc", cx);

    // Typing in a block.
    session.keys("g g ctrl-v j shift-i", cx);
    session.type_text("x", cx);
    session.type_text("y", cx);
    session.keys("escape", cx);
    session.expect("xya\nxyb\nc", cx);
    session.keys("u", cx);
    session.expect("a\nb\nc", cx);
    session.keys("g g ctrl-v j d", cx);
    session.expect("\n\nc", cx);
    session.keys("u", cx);
    session.expect("a\nb\nc", cx);

    // Writing over text.
    session.keys("g g shift-r x y backspace z escape", cx);
    session.expect("xz\nb\nc", cx);
    session.keys("u", cx);
    session.expect("a\nb\nc", cx);
}

#[gpui_kit::test]
fn vim_macros_undo_and_go_on(cx: &mut TestAppContext) {
    let mut session = vim_session("abcd", cx);
    session.keys("q q x u l x q", cx);
    session.expect("acd", cx);
    session.keys("0 @ q", cx);
    session.expect("ad", cx);
}

#[gpui_kit::test]
fn vim_works_next_to_others(cx: &mut TestAppContext) {
    let mut session = vim_session("one\ntwo\nthree", cx);
    session.keys("j m a g g", cx);
    session.peer_edits(TextEdit::new(0..0, "new\n"), cx);
    session.keys("' a x", cx);
    session.expect("new\none\nwo\nthree", cx);

    // Someone changes the text while we write over it.
    session.keys("shift-r a b", cx);
    session.peer_edits(TextEdit::new(0..4, ""), cx);
    session.keys("c escape", cx);
    session.expect("one\nabc\nthree", cx);
    // That makes it two steps, but no text of others is lost.
    session.keys("u u", cx);
    session.expect("one\nwo\nthree", cx);
}

#[gpui_kit::test]
fn vim_changes_many_lines(cx: &mut TestAppContext) {
    let mut session = vim_session(&"ab\n".repeat(3000), cx);
    session.keys("ctrl-v shift-g x", cx);
    session.expect(&"b\n".repeat(3000), cx);
    session.keys("u", cx);
    session.expect(&"ab\n".repeat(3000), cx);
}

#[gpui_kit::test]
fn vim_keeps_a_copied_block_a_block(cx: &mut TestAppContext) {
    let mut session = vim_session("ab\ncd", cx);
    session.keys("ctrl-v j \" + y $ \" + p", cx);
    session.expect("aba\ncdc", cx);
    // From another program it is text.
    cx.update(|cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("x\ny".into())));
    session.keys("g g 0 \" + shift-p", cx);
    session.expect("x\nyaba\ncdc", cx);
}

fn use_vimrc(text: &str, cx: &mut TestAppContext) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("vimrc");
    std::fs::write(&path, text).unwrap();
    cx.update(|cx| crate::vimrc::init(Some(path), cx));
    folder
}

#[gpui_kit::test]
fn vim_uses_the_keys_of_the_vimrc(cx: &mut TestAppContext) {
    let mut session = vim_session("one\ntwo", cx);
    let _folder = use_vimrc("inoremap jk <Esc>dd\nnmap Q x\nnmap QQ dd\n!ls", cx);
    session.press("i", cx);
    session.type_text("ab", cx);
    session.keys("j", cx);
    session.expect("abjone\ntwo", cx);
    session.keys("k", cx);
    session.expect("two", cx);
    // The letters that stood for something else do not come back.
    session.keys("u", cx);
    session.expect("abone\ntwo", cx);
    session.keys("u", cx);
    session.expect("one\ntwo", cx);

    session.keys("shift-q", cx);
    session.expect("one\ntwo", cx);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    session.expect("ne\ntwo", cx);
    session.keys("shift-q shift-q", cx);
    session.expect("two", cx);
}

#[gpui_kit::test]
fn chosen_suggestions_bring_their_other_changes(cx: &mut TestAppContext) {
    let mut session = Session::start("x\n\nend", cx);
    let offered = session
        .editor
        .read_with(cx, |editor, _| editor.offered.clone());
    offered.offer(ream_language::Snippet {
        text: "\\alpha".into(),
        stops: Vec::new(),
        // One before the suggestion and one after, in the text as it was.
        edits: vec![(0..0, "P\n".into()), (3..3, "E".into())],
    });
    session.caret(2, cx);
    // As a chosen suggestion goes in: at once.
    session.with_window(cx, |editor, window, cx| {
        let state = editor.read(cx).state.clone();
        state.update(cx, |state, cx| {
            state.replace_text_in_range(None, "\\alpha", window, cx);
        });
    });
    session.expect("P\nx\n\\alpha\nEend", cx);
    assert_eq!(session.selection(cx), 10..10);
}

#[gpui_kit::test]
fn enter_goes_on_with_a_list(cx: &mut TestAppContext) {
    let mut session = Session::start_in("typst", "- één", cx);
    session.caret(7, cx);
    session.press("enter", cx);
    session.type_text("b", cx);
    session.expect("- één\n- b", cx);
    session.press("enter", cx);
    session.press("enter", cx);
    session.type_text("c", cx);
    session.expect("- één\n- b\nc", cx);
    // Elsewhere, and with Shift, it is a new line.
    session.press("enter", cx);
    session.caret(7, cx);
    session.press("shift-enter", cx);
    session.expect("- één\n\n- b\nc\n", cx);
}

#[gpui_kit::test]
fn enter_ends_a_latex_list_in_one_step(cx: &mut TestAppContext) {
    let text = "\\begin{itemize}\n  \\item a\n  \\item \n\\end{itemize}\nb";
    let mut session = Session::start(text, cx);
    session.caret(text.find("\n\\end").unwrap(), cx);
    session.peer_edits(TextEdit::new(text.len()..text.len(), "!"), cx);
    session.press("enter", cx);
    session.type_text("c", cx);
    session.expect("\\begin{itemize}\n  \\item a\n\\end{itemize}\nc\nb!", cx);
    session.press(crate::key!("z"), cx);
    session.expect(&format!("{text}!"), cx);
}

#[gpui_kit::test]
fn enter_in_the_search_bar_adds_no_item(cx: &mut TestAppContext) {
    let mut session = Session::start_in("typst", "- a", cx);
    session.caret(3, cx);
    session.keys(crate::key!("f"), cx);
    let is_searching = |editor: &SharedEditor, cx: &gpui_kit::App| editor.is_searching(cx);
    assert!(session.editor.read_with(cx, is_searching));
    session.with_window(cx, |_, window, cx| window.render_frame(cx));
    session.keys("a enter", cx);
    session.expect("- a", cx);
}

#[gpui_kit::test]
fn vim_goes_on_with_a_list_in_insert_mode(cx: &mut TestAppContext) {
    let mut session = Session::start_in("typst", "- a", cx);
    cx.update(|cx| cx.global_mut::<crate::settings::Settings>().vim = true);
    session.caret(0, cx);
    session.keys("shift-a enter", cx);
    session.type_text("b", cx);
    session.keys("enter enter", cx);
    session.type_text("c", cx);
    session.keys("escape", cx);
    session.expect("- a\n- b\nc", cx);
    session.keys("g g o", cx);
    session.type_text("d", cx);
    session.keys("escape", cx);
    session.expect("- a\nd\n- b\nc", cx);
}

/// The box with the message of a problem, which the mouse opens.
#[gpui_kit::test]
fn the_box_of_a_problem_goes_with_it(cx: &mut TestAppContext) {
    let session = Session::start("\\sectoin{One} two", cx);
    let problem = |message: &str| Problem {
        is_error: true,
        message: message.into(),
        hints: Vec::new(),
        place: Some(Place {
            file: "main.tex".into(),
            line: 1,
            range: Some(0..8),
        }),
    };
    let show = |problems: &[&Problem], cx: &mut TestAppContext| {
        session.with_window(cx, |editor, _, cx| {
            editor.update(cx, |it, cx| it.show_problems(problems, cx));
        });
    };
    let open_box = |cx: &mut TestAppContext| {
        session.with_window(cx, |editor, _, cx| {
            let state = editor.read(cx).state.clone();
            state.update(cx, |state, cx| {
                let mark = state.diagnostics().unwrap().for_offset(2).unwrap().clone();
                state.present_diagnostic(mark, cx);
            });
        });
    };
    let is_open = |cx: &mut TestAppContext| {
        let state = session.editor.read_with(cx, |it, _| it.state.clone());
        state.read_with(cx, |state, _| state.diagnostic_popover().is_some())
    };
    let (first, other) = (problem("Undefined control sequence"), problem("Other"));
    show(&[&first], cx);
    open_box(cx);
    // Checked again, with the same result.
    show(&[&first], cx);
    assert!(is_open(cx));
    show(&[&other], cx);
    assert!(!is_open(cx));
    open_box(cx);
    show(&[], cx);
    assert!(!is_open(cx));
    // The mark goes while one types, and so does the box.
    show(&[&first], cx);
    open_box(cx);
    session.type_text("x", cx);
    assert!(!is_open(cx));
}
