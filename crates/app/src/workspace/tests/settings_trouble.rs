//! The status bar says what is wrong with the settings file.

use super::*;
use crate::settings::{Trouble, Troubles};

#[gpui_kit::test]
fn the_status_bar_says_what_is_wrong_with_the_settings(cx: &mut TestAppContext) {
    let fixture = Fixture::new(&[("main.typ", "= One\n")], cx);
    let is_shown = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        fixture.update(cx, |this, _, cx| this.render_settings_trouble(cx).is_some())
    };
    assert!(!is_shown(cx));
    for trouble in [
        Trouble::Damaged("settings.json.bad".into()),
        Trouble::Unreadable("no access".into()),
        Trouble::NotSaved("the disk is full".into()),
    ] {
        cx.update(|cx| {
            cx.set_global(Troubles(Some(trouble)));
            cx.refresh_windows();
        });
        assert!(is_shown(cx));
    }
    cx.update(|cx| cx.set_global(Troubles(None)));
    assert!(!is_shown(cx));
}
