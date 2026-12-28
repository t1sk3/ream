//! Jumps in LaTeX, from a preview that knows only the line and the word.

use ream_typeset::{
    Place,
    words::{Clicked, Plain},
};

use super::*;
use crate::preview::OpenSource;

#[gpui_kit::test]
fn a_clicked_word_in_latex_leads_to_its_place_in_the_line(cx: &mut TestAppContext) {
    let line = r"The cat and \emph{the} dog and the bird.";
    let saved = format!("Before.\n\n{line}\n");
    let fixture = Fixture::new(&[("main.tex", &saved)], cx);
    fixture.open("main.tex", cx);
    // The open text counts, not the file: this moves everything.
    let text = format!("Before it.\n\n{line}\n");
    let editor = fixture.update(cx, |this, _, cx| {
        this.active_document().unwrap().read(cx).editor.clone()
    });
    fixture.update(cx, |_, window, cx| {
        editor.update(cx, |it, cx| it.replace_text(&text, window, cx));
    });

    let page: Vec<_> = ["the", "cat", "and", "the", "dog", "and", "the", "bird"]
        .map(|it| Plain {
            text: it.into(),
            is_cut: false,
        })
        .into();
    let mut click = |word: Option<Clicked>| {
        let place = Place {
            file: "main.tex".into(),
            line: 3,
            range: None,
        };
        fixture.update(cx, |this, _, cx| {
            let preview = this.active_preview(cx).unwrap();
            preview.update(cx, |_, cx| cx.emit(OpenSource(place, word)));
        });
        fixture.update(cx, |_, _, cx| editor.read(cx).caret(cx))
    };
    let start = text.find(line).unwrap();
    for (index, before) in [(0, ""), (3, r"The cat and \emph{"), (7, &line[..35])] {
        let word = Clicked::new(&page, index);
        assert_eq!(click(Some(word)), (start + before.len(), 3), "{index}");
    }
    // A word that is not there, and no word at all, lead to the line.
    let other = Plain {
        text: "generated".into(),
        is_cut: false,
    };
    assert_eq!(click(Some(Clicked::new(&[other], 0))), (start, 3));
    assert_eq!(click(None), (start, 3));
}
