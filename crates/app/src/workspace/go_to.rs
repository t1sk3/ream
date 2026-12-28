//! Moving around with the keyboard: to a line, a problem or another tab.

use gpui_kit::{
    AppContext as _, Context, ParentElement as _, Window,
    component::{
        WindowExt as _,
        input::{Input, InputState},
    },
};

use super::Workspace;

impl Workspace {
    pub(super) fn ask_for_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.active_document() else {
            return;
        };
        let editor = document.read(cx).editor.clone();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("Line number")));
        window.open_dialog(cx, {
            let input = input.clone();
            move |dialog, _, _| {
                let (input, editor) = (input.clone(), editor.clone());
                dialog
                    .title(tr!("Go to line"))
                    .child(Input::new(&input))
                    .on_ok(move |_, window, cx| {
                        let Ok(line) = input.read(cx).value().trim().parse() else {
                            return false;
                        };
                        let editor = editor.clone();
                        // Closing the dialog gives the focus back first.
                        window.defer(cx, move |window, cx| {
                            editor.update(cx, |it, cx| it.go_to_line(line, window, cx));
                        });
                        true
                    })
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
    }

    pub(super) fn switch_tab(&mut self, next: bool, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.tab_count();
        if count > 1 {
            let step = if next { 1 } else { count - 1 };
            self.activate_tab((self.active_tab() + step) % count, window, cx);
        }
    }

    /// Goes to the first problem after or before the caret. Those in other
    /// files come after the ones in this file.
    pub(super) fn go_to_problem(
        &mut self,
        next: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((preview, document)) = self.active_preview(cx).zip(self.active_document()) else {
            return;
        };
        let document = document.read(cx);
        let here = (document.place(), document.editor.read(cx).caret(cx).1);
        let preview = preview.read(cx);
        let problems = preview.problems.clone();
        let placed = problems.iter();
        let placed = placed.filter_map(|it| Some((it.place.clone()?, super::news::label(it))));
        let mut places: Vec<_> = placed
            .map(|(place, label)| (preview.path_of(&place), place, label))
            .collect();
        places.sort_by(|(file, a, _), (other, b, _)| (file, a.line).cmp(&(other, b.line)));
        let is_after =
            |(file, place, _): &(_, ream_typeset::Place, _)| (file, place.line) > (&here.0, here.1);
        let is_before =
            |(file, place, _): &(_, ream_typeset::Place, _)| (file, place.line) < (&here.0, here.1);
        let found = if next {
            places.iter().find(|it| is_after(it)).or(places.first())
        } else {
            places.iter().rfind(|it| is_before(it)).or(places.last())
        };
        match found.cloned() {
            Some((path, place, label)) => {
                self.open_place(&path, &place, window, cx);
                // The caret goes there, which does not say what is wrong.
                self.news.say_one(label, &problems);
                cx.notify();
            }
            None => {
                self.status = tr!("No problems").into();
                cx.notify();
            }
        }
    }
}
