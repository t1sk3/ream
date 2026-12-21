//! Which keys do what: ours, unless the user chose others.

use std::rc::Rc;

use gpui_kit::{
    Action, App, Global, KeyBinding, KeyBindingContextPredicate, KeybindingKeystroke, Keystroke,
    SharedString,
    base::input::{Copy, Cut, Paste, SelectAll, Undo},
    component::kbd::Kbd,
};

use crate::settings::Settings;

/// The keys without the choices of the user.
struct Defaults {
    /// Of the parts of the interface, such as Enter in a list.
    library: Vec<KeyBinding>,
    ours: Vec<KeyBinding>,
}

impl Global for Defaults {}

/// Where the text is written. There, the interface has keys of its own, which
/// those of the user come before.
pub const EDITOR: &str = "Input && mode == editor";

/// After the interface has bound its keys.
pub fn init(ours: Vec<KeyBinding>, cx: &mut App) {
    let library = cx.key_bindings().borrow().bindings().cloned().collect();
    cx.set_global(Defaults { library, ours });
    apply(cx);
}

/// Binds all keys again.
pub fn apply(cx: &mut App) {
    let chosen = cx.global::<Settings>().shortcuts.clone();
    let Defaults { library, ours } = cx.global::<Defaults>();
    let mut bindings = library.clone();
    let is_usual = |it: &&KeyBinding| !chosen.contains_key(it.action().name());
    bindings.extend(ours.iter().filter(is_usual).cloned());
    for (name, keys) in &chosen {
        if keys.is_empty() {
            continue;
        }
        let Ok(action) = cx.build_action(name, None) else {
            // From another version of Ream.
            continue;
        };
        let predicates = ours.iter().filter(|it| it.action().name() == name);
        let is_for_editor =
            predicates.clone().count() > 0 && predicates.clone().all(|it| it.predicate().is_some());
        let editor = KeyBindingContextPredicate::parse(EDITOR).ok();
        let mut places = vec![editor.map(Rc::new)];
        if !is_for_editor {
            places.insert(0, None);
        }
        for place in places {
            let binding = KeyBinding::load(keys, action.boxed_clone(), place, false, None, cx);
            match binding {
                Ok(binding) => bindings.push(binding),
                Err(error) => eprintln!("ream: unknown keys for {name}: {error}"),
            }
        }
    }
    cx.clear_key_bindings();
    cx.bind_keys(bindings);
}

/// The keys of a command as people write them, the one that menus show first.
pub fn keys_of(name: &str, cx: &App) -> Vec<String> {
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    let mut all = Vec::new();
    for binding in keymap.bindings().rev() {
        if binding.action().name() == name {
            let keys = display(binding.keystrokes());
            if !all.contains(&keys) {
                all.push(keys);
            }
        }
    }
    all
}

fn display(keys: &[KeybindingKeystroke]) -> String {
    let keys: Vec<_> = keys.iter().map(|it| Kbd::format(it.inner())).collect();
    keys.join(" ")
}

pub fn is_changed(name: &str, cx: &App) -> bool {
    cx.global::<Settings>().shortcuts.contains_key(name)
}

/// The other commands of ours that use these keys now.
fn others_with(keys: &Keystroke, name: &str, cx: &App) -> Vec<&'static str> {
    let library = cx.global::<Defaults>().library.len();
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    let mut others = Vec::new();
    for binding in keymap.bindings().skip(library) {
        let action = binding.action().name();
        let is_same = matches!(binding.keystrokes(), [it] if same(it.inner(), keys));
        if is_same && action != name && !others.contains(&action) {
            others.push(action);
        }
    }
    others
}

fn same(a: &Keystroke, b: &Keystroke) -> bool {
    a.key == b.key && a.modifiers == b.modifiers
}

/// Why these keys cannot be a shortcut.
fn problem(keys: &Keystroke, cx: &App) -> Option<SharedString> {
    let held = &keys.modifiers;
    let is_function_key = keys.key.len() > 1
        && keys.key.starts_with('f')
        && keys.key[1..].bytes().all(|it| it.is_ascii_digit());
    if !(held.control || held.platform || held.alt || is_function_key) {
        let key = if cfg!(target_os = "macos") {
            tr!("Command")
        } else {
            tr!("Ctrl")
        };
        return Some(tr!("Hold {key} or Alt too, or use a function key.", key = key).into());
    }
    let needed: [&dyn Action; 5] = [&Copy, &Cut, &Paste, &SelectAll, &Undo];
    let mut library = cx.global::<Defaults>().library.iter();
    let is_needed = library.any(|it| {
        needed.iter().any(|action| it.action().partial_eq(*action))
            && matches!(it.keystrokes(), [it] if same(it.inner(), keys))
    });
    is_needed.then(|| format!("{} is needed for writing.", Kbd::format(keys)).into())
}

/// Gives a command these keys, and returns the commands that lost them.
pub fn set(name: &str, keys: &Keystroke, cx: &mut App) -> Result<Vec<&'static str>, SharedString> {
    if let Some(problem) = problem(keys, cx) {
        return Err(problem);
    }
    let others = others_with(keys, name, cx);
    let text = keys.unparse(cx.platform_info().os);
    Settings::update(cx, |settings| {
        for other in &others {
            settings.shortcuts.insert(other.to_string(), String::new());
        }
        settings.shortcuts.insert(name.to_string(), text);
    });
    apply(cx);
    Ok(others)
}

pub fn clear(name: &str, cx: &mut App) {
    Settings::update(cx, |it| {
        it.shortcuts.insert(name.to_string(), String::new());
    });
    apply(cx);
}

/// Goes back to our own keys. Returns the commands that lost them.
pub fn reset(name: &str, cx: &mut App) -> Vec<&'static str> {
    let ours = &cx.global::<Defaults>().ours;
    let keys = ours.iter().filter(|it| it.action().name() == name);
    let keys: Vec<_> = keys
        .filter_map(|it| Some(it.keystrokes().first()?.inner().clone()))
        .collect();
    let others: Vec<_> = keys
        .iter()
        .flat_map(|it| others_with(it, name, cx))
        .collect();
    Settings::update(cx, |settings| {
        settings.shortcuts.remove(name);
        for other in &others {
            settings.shortcuts.insert(other.to_string(), String::new());
        }
    });
    apply(cx);
    others
}
