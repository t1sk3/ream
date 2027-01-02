//! The dialog with all settings.

use std::rc::Rc;

use gpui_kit::{
    Anchor, AnyElement, App, AppContext as _, Context, InteractiveElement as _, IntoElement,
    Keystroke, ParentElement as _, Render, SharedString, Styled as _, Subscription, WeakEntity,
    Window,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _, ThemeMode, WindowExt as _,
        button::{Button, ButtonVariants as _},
        label::Label,
        menu::{DropdownMenu as _, PopupMenuItem},
        setting::{
            NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage,
            Settings as SettingsView,
        },
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use ream_typeset::sandbox::Strength;

use super::{Workspace, own_codes::OwnCodes};
use crate::{
    access::ListButton,
    menus::{Command, MenuState, commands},
    settings::{
        Appearance, INTERFACE_SIZE, INTERFACE_SIZES, JumpClick, NewDocuments, Settings, TEXT_SIZE,
        TEXT_SIZES, apply_appearance,
    },
    shortcuts::{self, Clash},
    spelling::{self, Spelling},
    themes::{self, OwnThemes},
    tools::Tools,
    vimrc,
};

/// Where the keys of the settings work.
pub const KEY_CONTEXT: &str = "Preferences";

pub(super) struct Preferences {
    workspace: WeakEntity<Workspace>,
    /// Names of fonts, for the source text.
    fonts: Vec<SharedString>,
    commands: Vec<Command>,
    /// The command that gets the next keys.
    recording: Option<&'static str>,
    /// Those that it has so far.
    pressed: Vec<Keystroke>,
    /// What to say about a command.
    note: Option<(&'static str, SharedString)>,
    own_codes: OwnCodes,
    _subscription: Subscription,
}

impl Workspace {
    fn open_vimrc(
        &mut self,
        created: std::io::Result<std::path::PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match created {
            Ok(path) => {
                self.open_path(&path, window, cx);
            }
            Err(error) => {
                self.status = tr!(
                    "Cannot open {path}: {error}",
                    path = "vimrc",
                    error = crate::problem::explain(&error)
                )
                .into();
                cx.notify();
            }
        }
    }

    pub(super) fn open_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = cx.weak_entity();
        // In case the system did not tell about changes.
        themes::own::look_again(cx).detach();
        // Another Ream may have added short codes.
        Settings::look_again(cx);
        let view = cx.new(|cx| Preferences::new(workspace, cx));
        window.open_dialog(cx, move |dialog, window, _| {
            let room = window.viewport_size();
            dialog
                .title(tr!("Settings"))
                .w((room.width - px(40.)).min(px(860.)))
                .child(
                    div()
                        .key_context(KEY_CONTEXT)
                        .h((room.height - px(200.)).clamp(px(200.), px(560.)))
                        .child(view.clone()),
                )
        });
    }
}

/// Windows cannot change while one of them handles a click.
fn show_appearance(cx: &mut App) {
    cx.defer(|cx| {
        for window in cx.windows() {
            window
                .update(cx, |_, window, cx| apply_appearance(window, cx))
                .ok();
        }
    });
}

/// Ream's themes, those from files, and the chosen one if its file is gone or
/// has a mistake, so that the choice does not look empty.
fn theme_names(mode: ThemeMode, chosen: &str, cx: &App) -> Vec<SharedString> {
    let mut names = themes::names(mode);
    names.extend(OwnThemes::names(mode, cx));
    if !chosen.is_empty() && !names.iter().any(|it| it == chosen) {
        names.push(chosen.to_owned().into());
    }
    names
}

/// Where the user's own themes are, and what is wrong with them.
fn own_themes(cx: &App) -> SettingItem {
    /// More would push everything else away.
    const SHOWN: usize = 5;
    let field = SettingField::<SharedString>::render(|_, _, _| {
        Button::new("theme-folder")
            .small()
            .label(tr!("Open folder"))
            .on_click(|_, _, cx| {
                if let Some(folder) = OwnThemes::folder(cx) {
                    // It may have been removed.
                    std::fs::create_dir_all(&folder).ok();
                    cx.open_with_system(&folder);
                }
            })
    });
    let mistakes = OwnThemes::mistakes(cx);
    let mut lines = vec![
        tr!("Files with colours, one for each theme. A changed file shows at once.").to_owned(),
    ];
    lines.extend(mistakes.iter().take(SHOWN).map(ToString::to_string));
    let more = mistakes.len().saturating_sub(SHOWN);
    if more > 0 {
        lines.push(trn!(
            more,
            "{n} more file has a mistake.",
            "{n} more files have mistakes."
        ));
    }
    SettingItem::new(tr!("Your own themes"), field).description(lines.join("\n"))
}

/// The language of Ream itself, once there is more than English.
fn interface_language() -> Option<SettingItem> {
    let languages = ream_i18n::languages();
    if languages.is_empty() {
        return None;
    }
    let mut options = vec![
        ("".into(), tr!("Same as system").into()),
        ("en".into(), "English".into()),
    ];
    options.extend(
        languages
            .into_iter()
            .map(|it| (it.code.into(), it.name.into())),
    );
    let item = choice(
        tr!("Language of Ream"),
        options,
        |it| it.language.clone().into(),
        |it, value| it.language = value,
    );
    Some(item.description(tr!(
        "Menus and windows change at once; some messages already shown stay as they were."
    )))
}

/// A setting that is one of these values, each with its name.
fn choice(
    title: &'static str,
    options: Vec<(SharedString, SharedString)>,
    get: fn(&Settings) -> SharedString,
    set: fn(&mut Settings, String),
) -> SettingItem {
    let options = Rc::new(options);
    // As the list of the library, which a screen reader cannot open.
    let field = SettingField::<SharedString>::render(move |_, window, cx| {
        let chosen = get(cx.global::<Settings>());
        let name = options.iter().find(|it| it.0 == chosen);
        let name = name.map_or(chosen.clone(), |it| it.1.clone());
        let focus = window.use_keyed_state(title, cx, |_, cx| cx.focus_handle());
        let focus = focus.read(cx).clone();
        let options = options.clone();
        let button = Button::new("choice")
            .outline()
            .dropdown_caret(true)
            .accessibility_label(format!("{title}: {name}"))
            .label(name);
        ListButton::new(button, focus).dropdown_menu_with_anchor(
            Anchor::TopRight,
            move |menu, _, _| {
                let items = options.iter().cloned();
                let menu = items.fold(menu, |menu, (value, name)| {
                    let item = PopupMenuItem::new(name).checked(value == chosen);
                    menu.item(item.on_click(move |_, _, cx| {
                        Settings::update(cx, |it| set(it, value.to_string()));
                        show_appearance(cx);
                    }))
                });
                menu.scrollable(true)
            },
        )
    });
    SettingItem::new(title, field)
}

fn size(
    range: std::ops::RangeInclusive<f32>,
    usual: f32,
    field: fn(&mut Settings) -> &mut Option<f32>,
) -> SettingField<f64> {
    let options = NumberFieldOptions {
        min: f64::from(*range.start()),
        max: f64::from(*range.end()),
        step: 1.,
    };
    let get = move |cx: &App| {
        let mut settings = cx.global::<Settings>().clone();
        f64::from(field(&mut settings).unwrap_or(usual))
    };
    let set = move |value: f64, cx: &mut App| {
        let value = value as f32;
        Settings::update(cx, |it| *field(it) = (value != usual).then_some(value));
        show_appearance(cx);
    };
    SettingField::number_input(options, get, set).default_value(f64::from(usual))
}

/// Whether a font is likely to have letters of one width, by its name.
fn is_for_code(name: &str) -> bool {
    let name = name.to_lowercase();
    let signs = [
        "mono",
        "code",
        "courier",
        "consol",
        "menlo",
        "monaco",
        "hack",
        "typewriter",
        "iosevka",
        "cascadia",
        "fixed",
    ];
    signs.iter().any(|it| name.contains(it))
}

impl Preferences {
    fn new(workspace: WeakEntity<Workspace>, cx: &mut Context<Self>) -> Self {
        let this = cx.weak_entity();
        let subscription = cx.intercept_keystrokes(move |event, _, cx| {
            let keys = event.keystroke.clone();
            this.update(cx, |this, cx| this.press(&keys, cx)).ok();
        });
        // Whether LaTeX is in the folder that is typed.
        cx.observe(&Tools::shared(cx), |_, _, cx| cx.notify())
            .detach();
        cx.observe_global::<OwnThemes>(|_, cx| cx.notify()).detach();
        // The window for a short code is another one.
        cx.observe_global::<Settings>(|_, cx| cx.notify()).detach();
        let mut fonts = cx.text_system().all_font_names();
        fonts.retain(|it| is_for_code(it));
        fonts.sort();
        fonts.dedup();
        Self {
            workspace,
            fonts: fonts.into_iter().map(Into::into).collect(),
            commands: commands(&MenuState::default()),
            recording: None,
            pressed: Vec::new(),
            note: None,
            own_codes: OwnCodes::default(),
            _subscription: subscription,
        }
    }

    fn title_of(&self, name: &str) -> String {
        let mut commands = self.commands.iter();
        let command = commands.find(|it| it.action.name() == name);
        command.map_or(name.to_string(), |it| it.title.clone())
    }

    fn titles_of(&self, names: impl IntoIterator<Item = &'static str>) -> (usize, String) {
        let titles: Vec<_> = names.into_iter().map(|it| self.title_of(it)).collect();
        (titles.len(), titles.join(", "))
    }

    /// What to say after commands lost their keys.
    fn lost(&self, others: &[&'static str]) -> Option<SharedString> {
        let (count, names) = self.titles_of(others.iter().copied());
        (count > 0).then(|| {
            trn!(
                count,
                "{names} now has no shortcut.",
                "These now have no shortcut: {names}.",
                names = names
            )
            .into()
        })
    }

    /// What saving these keys takes from other commands.
    fn warning(&self, name: &str, keys: &[Keystroke], cx: &App) -> String {
        let clashes = shortcuts::clashes(keys, name, cx);
        let titles = |kind| {
            let names = clashes.iter().filter(|it| it.1 == kind).map(|it| it.0);
            Some(self.titles_of(names).1).filter(|it| !it.is_empty())
        };
        let mut warnings = Vec::new();
        if let Some(names) = titles(Clash::Same) {
            warnings.push(tr!(
                "These are the keys of: {names}. Saving takes them away there.",
                names = names
            ));
        }
        if let Some(names) = titles(Clash::Beginning) {
            warnings.push(tr!(
                "The first keys are the shortcut of: {names}. Saving takes it away there.",
                names = names
            ));
        }
        if let Some(names) = titles(Clash::Longer) {
            warnings.push(tr!(
                "Longer shortcuts start with these keys: {names}. Saving takes them away there.",
                names = names
            ));
        }
        warnings.join(" ")
    }

    fn start_recording(&mut self, name: Option<&'static str>) {
        self.recording = name;
        self.pressed.clear();
        self.note = None;
    }

    /// The next keys, if we are waiting for some.
    fn press(&mut self, keys: &Keystroke, cx: &mut Context<Self>) {
        let Some(name) = self.recording else { return };
        cx.stop_propagation();
        if keys.is_modifier_key() {
            return;
        }
        let is_plain = !keys.modifiers.modified();
        match keys.key.as_str() {
            "escape" if is_plain => self.start_recording(None),
            "enter" if is_plain => self.save_recorded(cx),
            "backspace" if is_plain => {
                self.pressed.pop();
                self.show_warning(name, cx);
            }
            _ => {
                self.pressed.push(keys.clone());
                match shortcuts::problem(&self.pressed, cx) {
                    // Wait for better ones.
                    Some(problem) => {
                        self.pressed.pop();
                        self.note = Some((name, problem));
                    }
                    None => self.show_warning(name, cx),
                }
            }
        }
        cx.notify();
    }

    fn show_warning(&mut self, name: &'static str, cx: &App) {
        let warning = self.warning(name, &self.pressed, cx);
        self.note = (!warning.is_empty()).then(|| (name, warning.into()));
    }

    fn save_recorded(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.recording.filter(|_| !self.pressed.is_empty()) else {
            return;
        };
        let keys = std::mem::take(&mut self.pressed);
        self.recording = None;
        self.note = match shortcuts::set(name, &keys, cx) {
            Ok(others) => self.lost(&others),
            Err(problem) => Some(problem),
        }
        .map(|it| (name, it));
        self.keys_changed(cx);
    }

    fn keys_changed(&self, cx: &mut Context<Self>) {
        // Menus show them.
        self.workspace
            .update(cx, |it, cx| {
                it.menu_state = None;
                cx.notify();
            })
            .ok();
        cx.notify();
    }

    fn render_keys(&self, name: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let keys = shortcuts::keys_of(name, cx);
        let is_recording = self.recording == Some(name);
        let label = if is_recording {
            if self.pressed.is_empty() {
                tr!("Press the keys…").to_string()
            } else {
                format!("{} …", shortcuts::display(&self.pressed))
            }
        } else if keys.is_empty() {
            tr!("None").into()
        } else {
            keys.join("  or  ")
        };
        let this = cx.entity();
        let record = Button::new(SharedString::from(format!("keys-{name}")))
            .small()
            .selected(is_recording)
            .when(keys.is_empty() && !is_recording, |it| it.ghost())
            .label(label)
            .accessibility_label(tr!("Shortcut of {command}", command = self.title_of(name)))
            .on_click(move |_, _, cx| {
                this.update(cx, |this, cx| {
                    if this.recording != Some(name) {
                        this.start_recording(Some(name));
                    } else if this.pressed.is_empty() {
                        this.start_recording(None);
                    } else {
                        this.save_recorded(cx);
                    }
                    cx.notify();
                });
            });
        let this = cx.entity();
        let clear = Button::new(SharedString::from(format!("clear-{name}")))
            .xsmall()
            .ghost()
            .label(tr!("Remove"))
            .on_click(move |_, _, cx| {
                this.update(cx, |this, cx| {
                    this.start_recording(None);
                    shortcuts::clear(name, cx);
                    this.keys_changed(cx);
                });
            });
        div()
            .flex()
            .items_center()
            .gap_1()
            .when(!keys.is_empty() && !is_recording, |row| row.child(clear))
            .child(record)
            .into_any_element()
    }

    fn shortcuts_page(&self, cx: &mut Context<Self>) -> SettingPage {
        let mut groups: Vec<(String, SettingGroup)> = Vec::new();
        for command in &self.commands {
            let name = command.action.name();
            if !command.is_ours() {
                continue;
            }
            let (show, reset) = (cx.entity(), cx.entity());
            let field = SettingField::<SharedString>::render(move |_, _, cx| {
                show.update(cx, |this, cx| this.render_keys(name, cx))
            })
            .on_reset(
                move |cx| shortcuts::is_changed(name, cx),
                move |_, cx| {
                    reset.update(cx, |this, cx| {
                        let others = shortcuts::reset(name, cx);
                        this.start_recording(None);
                        this.note = this.lost(&others).map(|it| (name, it));
                        this.keys_changed(cx);
                    });
                },
            );
            let note = self.note.as_ref().filter(|it| it.0 == name);
            let mut item = SettingItem::new(command.title.clone(), field)
                .keywords(shortcuts::keys_of(name, cx));
            if let Some((_, note)) = note {
                item = item.description(note.clone());
            }
            if groups.last().is_none_or(|it| it.0 != command.menu) {
                let group = SettingGroup::new().title(command.menu.clone());
                groups.push((command.menu.clone(), group));
            }
            if let Some((_, group)) = groups.pop() {
                groups.push((command.menu.clone(), group.item(item)));
            }
        }
        SettingPage::new(tr!("Shortcuts"))
            .description(tr!(
                "Click a shortcut and press the new keys, one or several after each other. Enter \
                 saves them, Backspace takes back the last one, and Escape keeps the old ones."
            ))
            .groups(groups.into_iter().map(|it| it.1))
    }

    fn appearance_page(&self, cx: &App) -> SettingPage {
        let mode = choice(
            tr!("Appearance"),
            vec![
                ("system".into(), tr!("Same as system").into()),
                ("light".into(), tr!("Light").into()),
                ("dark".into(), tr!("Dark").into()),
            ],
            |it| match it.appearance {
                Appearance::System => "system".into(),
                Appearance::Light => "light".into(),
                Appearance::Dark => "dark".into(),
            },
            |it, value| {
                it.appearance = match value.as_str() {
                    "light" => Appearance::Light,
                    "dark" => Appearance::Dark,
                    _ => Appearance::System,
                };
            },
        );
        let with_usual = |usual: &'static str, names: Vec<SharedString>| {
            let mut options = vec![("".into(), usual.into())];
            options.extend(names.into_iter().map(|it| (it.clone(), it)));
            options
        };
        let settings = cx.global::<Settings>();
        let light = choice(
            tr!("Light theme"),
            with_usual(
                "Ream Light",
                theme_names(ThemeMode::Light, &settings.light_theme, cx),
            ),
            |it| it.light_theme.clone().into(),
            |it, value| it.light_theme = value,
        );
        let dark = choice(
            tr!("Dark theme"),
            with_usual(
                "Ream Dark",
                theme_names(ThemeMode::Dark, &settings.dark_theme, cx),
            ),
            |it| it.dark_theme.clone().into(),
            |it, value| it.dark_theme = value,
        );
        let font = choice(
            tr!("Font of the source text"),
            with_usual(tr!("Usual"), self.fonts.clone()),
            |it| it.font.clone().into(),
            |it, value| it.font = value,
        );
        SettingPage::new(tr!("Appearance"))
            .default_open(true)
            .group(SettingGroup::new().title(tr!("Colours")).items([
                mode,
                light,
                dark,
                own_themes(cx),
                SettingItem::new(tr!("Dim pages in dark mode"), {
                    switch(|it| &mut it.dim_pages, false, |cx| cx.refresh_windows())
                }),
            ]))
            .group(
                SettingGroup::new().title(tr!("Text")).items([
                    font,
                    SettingItem::new(
                        tr!("Size of the source text"),
                        size(TEXT_SIZES, TEXT_SIZE, |it| &mut it.text_size),
                    ),
                    SettingItem::new(
                        tr!("Size of the interface"),
                        size(INTERFACE_SIZES, INTERFACE_SIZE, |it| &mut it.interface_size),
                    )
                    .description(tr!("Makes menus, buttons and lists larger too.")),
                ]),
            )
    }

    /// The file with the user's own keys for Vim.
    fn vimrc_item(&self, cx: &App) -> SettingItem {
        let workspace = self.workspace.clone();
        let field = SettingField::<SharedString>::render(move |_, _, _| {
            let workspace = workspace.clone();
            Button::new("vimrc")
                .small()
                .label(tr!("Open"))
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    let created = vimrc::create(cx);
                    workspace
                        .update(cx, |it, cx| it.open_vimrc(created, window, cx))
                        .ok();
                })
        });
        let about =
            tr!("A file with keys and options of your own, for Vim keys. It cannot run programs.");
        let problems = vimrc::problems(cx);
        let about = if problems.is_empty() {
            about.to_string()
        } else {
            // A long file by mistake would fill the window.
            let shown: Vec<_> = problems.into_iter().take(10).collect();
            let problems = tr!("Ream leaves out {problems}", problems = shown.join("; "));
            format!("{about} {problems}")
        };
        SettingItem::new("vimrc", field).description(about)
    }

    fn writing_page(&self, cx: &App) -> SettingPage {
        let workspace = self.workspace.clone();
        let dictionaries = {
            let workspace = workspace.clone();
            SettingField::<SharedString>::render(move |_, _, _| {
                let workspace = workspace.clone();
                Button::new("dictionaries")
                    .small()
                    .label(tr!("Choose…"))
                    .on_click(move |_, window, cx| {
                        let stated = workspace.read_with(cx, |it, cx| it.outline.read(cx).stated);
                        if let Ok(stated) = stated {
                            spelling::open_dialog(stated, window, cx);
                        }
                    })
            })
        };
        let look_again = |cx: &mut App| Spelling::shared(cx).update(cx, |_, cx| cx.notify());
        let ctrl_click = if cfg!(target_os = "macos") {
            tr!("⌘+click")
        } else {
            tr!("Ctrl+click")
        };
        SettingPage::new(tr!("Writing"))
            .group(
                SettingGroup::new().title(tr!("Files")).items([
                    SettingItem::new(
                        tr!("Save automatically"),
                        switch(
                            |it| &mut it.autosave,
                            false,
                            move |cx| {
                                workspace
                                    .update(cx, |it, cx| it.schedule_autosaves(cx))
                                    .ok();
                            },
                        ),
                    )
                    .description(tr!("Shortly after every change.")),
                    choice(
                        tr!("New documents"),
                        vec![
                            ("typst".into(), "Typst".into()),
                            ("latex".into(), "LaTeX".into()),
                        ],
                        |it| match it.new_documents {
                            NewDocuments::Typst => "typst".into(),
                            NewDocuments::Latex => "latex".into(),
                        },
                        |it, value| {
                            it.new_documents = if value == "latex" {
                                NewDocuments::Latex
                            } else {
                                NewDocuments::Typst
                            }
                        },
                    )
                    .description(tr!(
                        "What New document starts with. The start page offers the other one too."
                    )),
                    SettingItem::new(
                        tr!("Vim keys"),
                        switch(
                            |it| &mut it.vim,
                            false,
                            |cx| {
                                // Its mistakes show right below.
                                vimrc::news(cx);
                                cx.refresh_windows();
                            },
                        ),
                    )
                    .description(tr!(
                        "Edit text as in Vim, with normal, insert and visual mode."
                    )),
                    self.vimrc_item(cx),
                    choice(
                        tr!("Jump between text and preview"),
                        vec![
                            ("ctrl".into(), ctrl_click.into()),
                            ("double".into(), tr!("Double-click").into()),
                            ("none".into(), tr!("No click").into()),
                        ],
                        |it| match it.jump_click {
                            JumpClick::Double => "double".into(),
                            JumpClick::Ctrl => "ctrl".into(),
                            JumpClick::None => "none".into(),
                        },
                        |it, value| {
                            it.jump_click = match value.as_str() {
                                "double" => JumpClick::Double,
                                "none" => JumpClick::None,
                                _ => JumpClick::Ctrl,
                            }
                        },
                    )
                    .description(tr!(
                        "The click that shows the text in the preview, and the other way round. A double-click in the preview also goes to the text, unless you choose \"No click\"."
                    )),
                    SettingItem::new(
                        tr!("Show the outline"),
                        switch(|it| &mut it.hide_outline, true, |cx| cx.refresh_windows()),
                    ),
                ]),
            )
            .group(
                SettingGroup::new()
                    .title(tr!("Language"))
                    .items(interface_language())
                    .items([
                        SettingItem::new(
                            tr!("Check the spelling"),
                            switch(|it| &mut it.no_spelling, true, look_again),
                        ),
                        SettingItem::new(
                            tr!("Check the grammar"),
                            switch(|it| &mut it.no_grammar, true, look_again),
                        )
                        .description(tr!("In English only.")),
                        SettingItem::new(tr!("Languages and dictionaries"), dictionaries),
                    ]),
            )
            .group(
                SettingGroup::new().title(tr!("Help while typing")).item(
                    SettingItem::new(
                        tr!("Offer better suggestions"),
                        switch(
                            |it| &mut it.no_server_offer,
                            true,
                            |cx| cx.refresh_windows(),
                        ),
                    )
                    .description(tr!("Whether to ask about downloading a language server.")),
                ),
            )
    }

    /// Shell escape and latexmkrc let a document run programs, and LuaLaTeX
    /// and Tectonic let it write the user's files, so they are off unless the
    /// user allows them, apart for shared projects. LuaLaTeX and Tectonic are
    /// on for the user's own projects, as they were before.
    fn programs_page(&self, cx: &App) -> SettingPage {
        let rebuild = {
            let workspace = self.workspace.clone();
            move |cx: &mut App| {
                workspace
                    .update(cx, |it, cx| {
                        // A kept project keeps what is allowed for it now.
                        if let Some(folder) = it.folder.clone() {
                            Settings::update(cx, |it| it.remember_kept(&folder));
                        }
                        it.refresh_previews(true, |_| true, cx)
                    })
                    .ok();
            }
        };
        let shell = tr!("Allow shell escape");
        let shell_about =
            tr!("Lets packages such as minted run programs while building, through \\write18.");
        let rc = tr!("Use the project's latexmkrc");
        let rc_about = tr!(
            "A latexmkrc is a program that latexmk runs before building. This also lets Biber \
             read the project's biber.conf."
        );
        let lua = tr!("Allow LuaLaTeX and Tectonic");
        let lua_about = tr!(
            "LuaLaTeX and Tectonic let a document write any of your files while it builds, also \
             without shell escape. Without this, documents that need LuaLaTeX do not build, and \
             Tectonic builds nothing. An installed LaTeX, such as TeX Live, builds the others."
        );
        let folder = {
            let workspace = self.workspace.clone();
            move |cx: &App| {
                workspace
                    .upgrade()
                    .and_then(|it| it.read(cx).folder.clone())
            }
        };
        let keep = {
            let shown = folder.clone();
            let rebuild = rebuild.clone();
            SettingField::switch(
                move |cx| {
                    shown(cx).is_some_and(|it| cx.global::<Settings>().trusted_shared.contains(&it))
                },
                move |is_on, cx| {
                    let Some(project) = folder(cx) else {
                        return;
                    };
                    Settings::update(cx, |it| {
                        if is_on {
                            it.trusted_shared.insert(project);
                        } else {
                            it.trusted_shared.remove(&project);
                        }
                    });
                    rebuild(cx);
                },
            )
        };
        let sandbox = match ream_typeset::sandbox::strength(false) {
            Strength::Full => tr!(
                "LaTeX builds run in a sandbox of the system: they write only into the project \
                 and TeX's own folders, and in shared projects they read nothing of your home \
                 folder but the project, TeX and fonts, and cannot use the network. So LuaLaTeX \
                 and Tectonic build shared projects without being allowed. Not with shell \
                 escape or a latexmkrc allowed, whose programs may need more."
            ),
            Strength::Files => tr!(
                "LaTeX builds run in a sandbox of the system: they write only into the project \
                 and TeX's own folders, and in shared projects they read nothing of your home \
                 folder but the project, TeX and fonts. So Tectonic builds shared projects \
                 without being allowed. LuaLaTeX still needs it: only Linux 6.7 or newer keeps \
                 it off the network. Not with shell escape or a latexmkrc allowed."
            ),
            Strength::Partial => tr!(
                "LaTeX builds run in a sandbox of the system, which this version of the system \
                 makes only partly safe: Linux 6.7 or newer keeps them in fully."
            ),
            Strength::None => tr!(
                "This system has no sandbox for LaTeX builds that Ream can use, so only the rules \
                 of TeX itself keep a document in its project."
            ),
        };
        SettingPage::new(tr!("Running programs"))
            .group(
                // A group shows only with an item, so the text is one.
                SettingGroup::new().title(tr!("Sandbox")).item(
                    SettingItem::render(move |_, _, cx| {
                        Label::new(sandbox)
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                    })
                    .keywords([tr!("Sandbox"), sandbox]),
                ),
            )
            .group(Self::latex_group(cx))
            .group(
                SettingGroup::new()
                    .title(tr!("Your own projects"))
                    .description(tr!(
                        "LaTeX documents cannot run programs on this computer unless you allow it \
                         here. Allow it only for documents you trust. A project you downloaded \
                         counts as your own."
                    ))
                    .items([
                        SettingItem::new(shell, switch(|it| &mut it.own_shell_escape, false, rebuild.clone()))
                            .description(shell_about),
                        SettingItem::new(rc, switch(|it| &mut it.own_latexmkrc, false, rebuild.clone()))
                            .description(rc_about),
                        SettingItem::new(lua, switch(|it| &mut it.no_own_lualatex, true, rebuild.clone()))
                            .description(lua_about),
                    ]),
            )
            .group(
                SettingGroup::new()
                    .title(tr!("Shared projects"))
                    .description(tr!(
                        "Anyone in the session can change a shared project. Allowing these lets \
                         every one of them run programs on this computer, or read and write your \
                         files, with your rights. They are off again each time a shared project is \
                         opened or a session starts. \
                         A project counts as shared once it was in a session, on a server or in a \
                         shared folder, also when nobody is connected."
                    ))
                    .items([
                        SettingItem::new(shell, switch(|it| &mut it.shared_shell_escape, false, rebuild.clone()))
                            .description(shell_about),
                        SettingItem::new(rc, switch(|it| &mut it.shared_latexmkrc, false, rebuild.clone()))
                            .description(rc_about),
                        SettingItem::new(lua, switch(|it| &mut it.shared_lualatex, false, rebuild))
                            .description(lua_about),
                        SettingItem::new(tr!("Keep for this project"), keep).description(tr!(
                            "Keeps the three above as they are for the open project in later sessions."
                        )),
                    ]),
            )
    }

    /// Where the LaTeX programs are, for those that Ream does not find.
    fn latex_group(cx: &App) -> SettingGroup {
        let typed = !cx.global::<Settings>().latex_folder.trim().is_empty();
        let is_there = Tools::shared(cx).read(cx).chosen_latex().is_some();
        let about = match (typed, is_there) {
            (false, _) => tr!(
                "The folder with latexmk and pdflatex, such as /usr/local/texlive/2026/bin/…. \
                 It is used before any other LaTeX. Leave it empty to let Ream look for one."
            ),
            (true, true) => tr!("Ream uses the LaTeX in this folder."),
            (true, false) => tr!(
                "There is no latexmk in this folder, so Ream looks elsewhere. Give the whole \
                 path of the folder with the programs themselves."
            ),
        };
        let field = SettingField::<SharedString>::input(
            |cx| cx.global::<Settings>().latex_folder.clone().into(),
            |value, cx| {
                Settings::update(cx, |it| it.latex_folder = value.to_string());
                Tools::shared(cx).update(cx, |it, cx| it.use_latex_folder(&value, cx));
            },
        );
        SettingGroup::new()
            .title("LaTeX")
            .item(SettingItem::new(tr!("Folder with the LaTeX programs"), field).description(about))
    }

    fn updates_page() -> SettingPage {
        let about = tr!(
            "Asks GitHub at each start whether a newer Ream is out, and says so in the status \
             bar. GitHub sees a question from your computer, as with any web page, and \
             nothing about your projects. Ream from your system's packages is updated with \
             them instead. Ream's own Node, if it has one, asks nodejs.org for security \
             releases the same way."
        );
        let look = SettingItem::new(
            tr!("Look for new versions"),
            switch(|it| &mut it.no_updates, true, |_| {}),
        );
        let popup = SettingItem::new(
            tr!("Show a popup for a new version"),
            switch(|it| &mut it.no_update_popup, true, |_| {}),
        );
        let once = tr!(
            "Once for each version, when nothing else is open. Without it, only the status bar \
             says so."
        );
        // A description without a title is not shown.
        let version = tr!("This is Ream {version}.", version = super::about::VERSION);
        SettingPage::new(tr!("Updates")).group(
            SettingGroup::new()
                .title(version)
                .item(look.description(about))
                .item(popup.description(once)),
        )
    }

    fn sharing_page() -> SettingPage {
        let text = |get: fn(&Settings) -> &String, set: fn(&mut Settings, String)| {
            SettingField::<SharedString>::input(
                move |cx| get(cx.global::<Settings>()).clone().into(),
                move |value, cx| Settings::update(cx, |it| set(it, value.trim().to_string())),
            )
        };
        SettingPage::new(tr!("Working together")).group(
            SettingGroup::new().items([
                SettingItem::new(
                    tr!("Your name"),
                    text(|it| &it.name, |it, value| it.name = value),
                )
                .description(tr!(
                    "Others see it in a shared project and at your comments."
                )),
                SettingItem::new(
                    tr!("Relay"),
                    text(|it| &it.relay, |it, value| it.relay = value),
                )
                .description(tr!(
                    "The address of your own relay, for projects that you share. Leave it empty \
                     to use public ones."
                )),
                SettingItem::new(
                    tr!("Share projects again when they are opened"),
                    switch(|it| &mut it.no_sharing_again, true, |_| {}),
                )
                .description(tr!(
                    "Only projects that you shared yourself and did not stop sharing. Each \
                     project can be left out under Work Together…"
                )),
            ]),
        )
    }
}

/// `is_reversed` for settings that say what not to do.
fn switch(
    field: fn(&mut Settings) -> &mut bool,
    is_reversed: bool,
    then: impl Fn(&mut App) + 'static,
) -> SettingField<bool> {
    SettingField::switch(
        move |cx| *field(&mut cx.global::<Settings>().clone()) != is_reversed,
        move |is_on, cx| {
            Settings::update(cx, |it| *field(it) = is_on != is_reversed);
            then(cx);
        },
    )
}

impl AsMut<OwnCodes> for Preferences {
    fn as_mut(&mut self) -> &mut OwnCodes {
        &mut self.own_codes
    }
}

impl Render for Preferences {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shortcuts = self.shortcuts_page(cx);
        let short_codes = self.own_codes.page(cx.entity(), cx);
        div()
            .size_full()
            .rounded(cx.theme().radius)
            .overflow_hidden()
            .border_1()
            .border_color(cx.theme().border)
            .child(
                SettingsView::new("settings")
                    .sidebar_width(px(200.))
                    .pages([
                        self.appearance_page(cx),
                        self.writing_page(cx),
                        shortcuts,
                        short_codes,
                        Self::sharing_page(),
                        self.programs_page(cx),
                        Self::updates_page(),
                    ]),
            )
    }
}

#[cfg(test)]
impl Preferences {
    pub(super) fn programs(&self, cx: &App) -> SettingPage {
        self.programs_page(cx)
    }

    pub(super) fn short_codes(this: &gpui_kit::Entity<Self>, cx: &App) -> SettingPage {
        this.read(cx).own_codes.page(this.clone(), cx)
    }

    pub(super) fn record(&mut self, name: &'static str) {
        self.start_recording(Some(name));
    }

    pub(super) fn note(&self) -> Option<&str> {
        Some(&self.note.as_ref()?.1)
    }

    pub(super) fn for_test(
        workspace: WeakEntity<Workspace>,
        cx: &mut App,
    ) -> gpui_kit::Entity<Self> {
        cx.new(|cx| Self::new(workspace, cx))
    }
}
