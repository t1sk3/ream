//! Which keys do what: ours, unless the user chose others. A shortcut can be
//! several keys after each other.

use std::rc::Rc;

use gpui_kit::{
    Action, App, Global, InvalidKeystrokeError, KeyBinding, KeyBindingContextPredicate, Keystroke,
    NoAction, SharedString, Window,
    base::input::{Copy, Cut, Paste, Redo, SelectAll, Undo},
    component::kbd::Kbd,
};

use crate::settings::Settings;

mod waiting;

pub use waiting::{cancel, continues, waiting};

/// More is hard to remember.
pub const MAX_KEYS: usize = 4;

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

/// Runs a command that has several keys after each other. The interface shows
/// only the first key of such a shortcut in its menus, which would be wrong, so
/// it does not find the command itself there. `label` shows all keys instead.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = ream, no_json)]
pub struct Sequence {
    name: &'static str,
    /// With Ctrl still down for the keys after the first one. Nobody chose
    /// that, so it is not shown and in nobody's way.
    is_held: bool,
}

impl Sequence {
    /// Does what a single key would have done.
    pub fn run(&self, window: &mut Window, cx: &mut App) {
        if let Ok(action) = cx.build_action(self.name, None) {
            window.dispatch_action(action, cx);
        }
    }
}

/// Stands in the menu bar of macOS for a command that cannot be used now.
/// Nothing listens to it. It has the keys of the command, so that the menu
/// shows them, but only there: pressing them does what it always does.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = ream, no_json)]
pub struct Unavailable {
    name: &'static str,
}

impl Unavailable {
    /// Only for the commands that text fields always listen to.
    pub fn instead_of(action: &dyn Action) -> Option<Self> {
        let all: [&dyn Action; 4] = [&Undo, &Redo, &Cut, &Copy];
        let name = action.name();
        all.iter()
            .any(|it| it.name() == name)
            .then_some(Self { name })
    }

    /// For the menu, which shows the first that it finds.
    fn bindings(all: &[KeyBinding], cx: &App) -> Vec<KeyBinding> {
        // No part of the window has this name.
        let nowhere = KeyBindingContextPredicate::parse("OnlyInMenus").ok();
        let nowhere = nowhere.map(Rc::new);
        // It takes those for the whole window before the others.
        let (wide, narrow): (Vec<_>, Vec<_>) = all.iter().partition(|it| it.predicate().is_none());
        let bindings = wide.into_iter().chain(narrow).filter_map(|it| {
            let action = Box::new(Self::instead_of(it.action())?);
            let keys = unparse(&strokes(it), cx);
            KeyBinding::load(&keys, action, nowhere.clone(), false, None, cx).ok()
        });
        bindings.collect()
    }
}

/// After the interface has bound its keys.
pub fn init(ours: Vec<KeyBinding>, cx: &mut App) {
    let library = cx.key_bindings().borrow().bindings().cloned().collect();
    cx.set_global(Defaults { library, ours });
    apply(cx);
    waiting::init(cx);
    // Outside the workspace, such as in a dialog.
    cx.on_action(|it: &Sequence, cx| {
        let sequence = it.clone();
        // The window is busy with the key.
        cx.defer(move |cx| {
            let window = cx.active_window();
            window.map(|it| it.update(cx, |_, window, cx| sequence.run(window, cx)));
        });
    });
}

type Place = Option<Rc<KeyBindingContextPredicate>>;

/// Binds all keys again.
pub fn apply(cx: &mut App) {
    let chosen = cx.global::<Settings>().shortcuts.clone();
    let keys: Vec<_> = chosen.values().map(|it| parse(it, cx)).collect();
    let Defaults { library, ours } = cx.global::<Defaults>();
    let mut bindings = library.clone();
    let mut sequences: Vec<(String, Box<dyn Action>, Place)> = Vec::new();
    for binding in ours {
        let used = strokes(binding);
        // A newer Ream may have new keys that the user already chose.
        let is_taken =
            is_shared(binding) && keys.iter().any(|it| Clash::between(it, &used).is_some());
        if chosen.contains_key(binding.action().name()) || is_taken {
            continue;
        }
        if used.len() > 1 {
            let action = binding.action().boxed_clone();
            sequences.push((unparse(&used, cx), action, binding.predicate()));
        } else {
            bindings.push(binding.clone());
        }
    }
    for ((name, text), used) in chosen.iter().zip(&keys) {
        if text.is_empty() {
            continue;
        }
        if used.is_empty() {
            eprintln!("ream: unknown keys for {name}: {text}");
            continue;
        }
        // Only in settings that were written by hand.
        if keys.iter().any(|it| starts_with(it, used)) {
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
            if used.len() > 1 {
                sequences.push((text.clone(), action.boxed_clone(), place));
                continue;
            }
            match KeyBinding::load(text, action.boxed_clone(), place, false, None, cx) {
                Ok(binding) => bindings.push(binding),
                Err(error) => eprintln!("ream: unknown keys for {name}: {error}"),
            }
        }
    }
    let written: Vec<_> = sequences.iter().map(|it| parse(&it.0, cx)).collect();
    for ((text, action, place), keys) in sequences.iter().zip(&written) {
        let is_free = |held: &Vec<Keystroke>| {
            let mut others = written.iter();
            !others.any(|it| Clash::between(held, it).is_some())
        };
        let held = held(keys).filter(is_free);
        let held = held.map(|it| (unparse(&it, cx), true));
        for (text, is_held) in held.into_iter().chain([(text.clone(), false)]) {
            let name = action.name();
            match bind_sequence(&text, Sequence { name, is_held }, place, cx) {
                Ok(it) => bindings.extend(it),
                Err(error) => eprintln!("ream: unknown keys for {name}: {error}"),
            }
        }
    }
    if cfg!(target_os = "macos") {
        bindings.extend(Unavailable::bindings(&bindings, cx));
    }
    cx.clear_key_bindings();
    cx.bind_keys(bindings);
}

/// The same keys for people who do not let go of Ctrl after the first one, as
/// happens when they are fast.
fn held(keys: &[Keystroke]) -> Option<Vec<Keystroke>> {
    let (first, rest) = keys.split_first()?;
    let holds = first.modifiers.control || first.modifiers.platform;
    let is_letter = |it: &Keystroke| it.key.chars().count() == 1 && !it.modifiers.modified();
    let fits = holds && !rest.is_empty() && rest.iter().all(is_letter);
    fits.then(|| {
        let mut keys = keys.to_vec();
        for key in &mut keys {
            key.modifiers = first.modifiers;
        }
        keys
    })
}

fn bind_sequence(
    text: &str,
    sequence: Sequence,
    place: &Place,
    cx: &App,
) -> Result<Vec<KeyBinding>, InvalidKeystrokeError> {
    let bind = |text: &str, action: Box<dyn Action>| {
        KeyBinding::load(text, action, place.clone(), false, None, cx)
    };
    let parts: Vec<_> = text.split_whitespace().collect();
    let mut bindings = Vec::new();
    // What the first keys do in the interface itself, such as deleting to the
    // end of the line, must not happen when the rest does not come.
    for count in 1..parts.len() {
        bindings.push(bind(&parts[..count].join(" "), Box::new(NoAction))?);
    }
    bindings.push(bind(text, Box::new(sequence))?);
    Ok(bindings)
}

fn parse(text: &str, cx: &App) -> Vec<Keystroke> {
    let os = cx.platform_info().os;
    let keys = text.split_whitespace();
    let keys: Result<Vec<_>, _> = keys.map(|it| Keystroke::parse_with_os(it, os)).collect();
    keys.unwrap_or_default()
}

fn unparse(keys: &[Keystroke], cx: &App) -> String {
    let os = cx.platform_info().os;
    let keys: Vec<_> = keys.iter().map(|it| it.unparse(os)).collect();
    keys.join(" ")
}

fn strokes(binding: &KeyBinding) -> Vec<Keystroke> {
    let keys = binding.keystrokes().iter();
    keys.map(|it| it.inner().clone()).collect()
}

/// Whether someone chose these keys, we or the user.
fn is_chosen(binding: &KeyBinding) -> bool {
    let sequence = binding.action().as_any().downcast_ref::<Sequence>();
    sequence.is_none_or(|it| !it.is_held)
}

/// The command that a binding is for.
fn name_of(binding: &KeyBinding) -> &'static str {
    let action = binding.action();
    let sequence = action.as_any().downcast_ref::<Sequence>();
    sequence.map_or(action.name(), |it| it.name)
}

/// Whether it works in the whole window or in the text, and not only in a part
/// such as the drawing of a diagram, which has keys of its own.
fn is_shared(binding: &KeyBinding) -> bool {
    let editor = KeyBindingContextPredicate::parse(EDITOR).ok();
    binding
        .predicate()
        .is_none_or(|it| Some(&*it) == editor.as_ref())
}

/// The keys of a command as people write them, the one that menus show first.
pub fn keys_of(name: &str, cx: &App) -> Vec<String> {
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    let mut all = Vec::new();
    for binding in keymap.bindings().rev() {
        if name_of(binding) == name && is_chosen(binding) {
            let keys = display(&strokes(binding));
            if !all.contains(&keys) {
                all.push(keys);
            }
        }
    }
    all
}

/// The title of a command in a menu. The menu adds a single key by itself, but
/// not several after each other.
pub fn label(title: &str, action: &dyn Action, cx: &App) -> String {
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    let mut all = keymap.bindings().rev();
    let shown = all.find(|it| name_of(it) == action.name() && is_chosen(it));
    match shown.map(strokes) {
        Some(keys) if keys.len() > 1 => format!("{title}  [{}]", display(&keys)),
        _ => title.to_string(),
    }
}

/// Such as `Ctrl+K Ctrl+C`.
pub fn display(keys: &[Keystroke]) -> String {
    let keys: Vec<_> = keys.iter().map(Kbd::format).collect();
    keys.join(" ")
}

pub fn is_changed(name: &str, cx: &App) -> bool {
    cx.global::<Settings>().shortcuts.contains_key(name)
}

/// Why two shortcuts cannot both work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clash {
    Same,
    /// The other one is the beginning of the new one.
    Beginning,
    /// The new one is the beginning of the other one.
    Longer,
}

impl Clash {
    fn between(new: &[Keystroke], other: &[Keystroke]) -> Option<Self> {
        if new.is_empty() || other.is_empty() {
            None
        } else if starts_with(new, other) {
            Some(Self::Beginning)
        } else if starts_with(other, new) {
            Some(Self::Longer)
        } else {
            let mut pairs = new.iter().zip(other);
            let is_same = new.len() == other.len() && pairs.all(|it| same(it.0, it.1));
            is_same.then_some(Self::Same)
        }
    }
}

/// Whether there is more after the same beginning.
fn starts_with(keys: &[Keystroke], start: &[Keystroke]) -> bool {
    keys.len() > start.len()
        && !start.is_empty()
        && keys.iter().zip(start).all(|it| same(it.0, it.1))
}

fn same(a: &Keystroke, b: &Keystroke) -> bool {
    a.key == b.key && a.modifiers == b.modifiers
}

/// The other commands of ours that cannot keep their keys next to these.
pub fn clashes(keys: &[Keystroke], name: &str, cx: &App) -> Vec<(&'static str, Clash)> {
    let library = cx.global::<Defaults>().library.len();
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    let mut others: Vec<(&'static str, Clash)> = Vec::new();
    for binding in keymap.bindings().skip(library) {
        let action = name_of(binding);
        let is_other = action != name
            && !binding.action().partial_eq(&NoAction)
            && is_shared(binding)
            && is_chosen(binding)
            && others.iter().all(|it| it.0 != action);
        if is_other && let Some(clash) = Clash::between(keys, &strokes(binding)) {
            others.push((action, clash));
        }
    }
    others
}

/// Why these keys cannot be a shortcut.
pub fn problem(keys: &[Keystroke], cx: &App) -> Option<SharedString> {
    let first = keys.first()?;
    let held = &first.modifiers;
    let is_function_key = first.key.len() > 1
        && first.key.starts_with('f')
        && first.key[1..].bytes().all(|it| it.is_ascii_digit());
    let key = if cfg!(target_os = "macos") {
        tr!("Command")
    } else {
        tr!("Ctrl")
    };
    let types_nothing = held.control || held.platform || is_function_key;
    if !types_nothing && !held.alt {
        return Some(tr!("Hold {key} or Alt too, or use a function key.", key = key).into());
    }
    // Alt writes letters on some keyboards, and those would have to wait.
    if !types_nothing && keys.len() > 1 {
        let problem = tr!(
            "Several keys after each other start with {key} or a function key.",
            key = key
        );
        return Some(problem.into());
    }
    if keys.len() > MAX_KEYS {
        return Some(tr!("A shortcut has at most {most} keys.", most = MAX_KEYS).into());
    }
    let needed: [&dyn Action; 5] = [&Copy, &Cut, &Paste, &SelectAll, &Undo];
    let mut library = cx.global::<Defaults>().library.iter();
    let is_needed = library.any(|it| {
        needed.iter().any(|action| it.action().partial_eq(*action))
            && matches!(it.keystrokes(), [it] if same(it.inner(), first))
    });
    is_needed.then(|| tr!("{keys} is needed for writing.", keys = Kbd::format(first)).into())
}

/// Gives a command these keys, and returns the commands that lost them.
pub fn set(
    name: &str,
    keys: &[Keystroke],
    cx: &mut App,
) -> Result<Vec<&'static str>, SharedString> {
    if let Some(problem) = problem(keys, cx) {
        return Err(problem);
    }
    let others = clashes(keys, name, cx).into_iter().map(|it| it.0);
    let others: Vec<_> = others.collect();
    // With spaces between the keys, which older versions of Ream read as well.
    let text = unparse(keys, cx);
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
    let keys: Vec<_> = keys.map(strokes).collect();
    let mut others = Vec::new();
    for (other, _) in keys.iter().flat_map(|it| clashes(it, name, cx)) {
        if !others.contains(&other) {
            others.push(other);
        }
    }
    Settings::update(cx, |settings| {
        settings.shortcuts.remove(name);
        for other in &others {
            settings.shortcuts.insert(other.to_string(), String::new());
        }
    });
    apply(cx);
    others
}
