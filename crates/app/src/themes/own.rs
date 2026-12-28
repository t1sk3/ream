//! Colour themes from files of the user's own, in a folder beside the
//! settings.
//!
//! People pass such files on, so one is data from someone else: it can only
//! name colours. It cannot choose fonts, open other files or be large, and
//! whatever is wrong with it only costs that one theme.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use futures_util::StreamExt as _;
use gpui_kit::{
    App, AppContext as _, Global, SharedString, Task,
    component::{ThemeConfig, ThemeMode, ThemeRegistry},
};
use notify::{EventKind, RecursiveMode, Watcher as _};
use serde::{Deserialize, Deserializer, de::Visitor};
use serde_json::json;

use super::{COLORS, INTERFACE, SEE_THROUGH, derive};
use crate::settings::{Settings, apply_appearance};

/// Far more than a theme needs.
const MAX_SIZE: u64 = 64 * 1024;
const MAX_FILES: usize = 200;
const MAX_NAME: usize = 60;
/// Of what a file says in a message about it.
const MAX_QUOTE: usize = 40;
const MAX_MESSAGE: usize = 300;
/// Editors write a file in steps.
const SETTLE: Duration = Duration::from_millis(200);

/// A file that cannot be used, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mistake {
    pub file: String,
    /// Counted from 1, if it is about a line.
    pub line: Option<usize>,
    pub text: String,
}

impl fmt::Display for Mistake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { file, line, text } = self;
        let text = match line {
            Some(line) => tr!(
                "{file}, line {line}: {problem}",
                file = file,
                line = line,
                problem = text
            ),
            None => tr!("{file}: {problem}", file = file, problem = text),
        };
        f.write_str(&text)
    }
}

#[derive(Default, PartialEq)]
struct Found {
    themes: Vec<(String, Theme)>,
    mistakes: Vec<Mistake>,
}

/// The themes in the folder, as they were read last.
#[derive(Default)]
pub struct OwnThemes {
    folder: Option<PathBuf>,
    found: Found,
    configs: Vec<Rc<ThemeConfig>>,
    _watching: Option<Watching>,
}

struct Watching {
    _watcher: notify::RecommendedWatcher,
    _task: Task<()>,
}

impl Global for OwnThemes {}

impl OwnThemes {
    pub fn folder(cx: &App) -> Option<PathBuf> {
        cx.try_global::<Self>()?.folder.clone()
    }

    pub fn names(mode: ThemeMode, cx: &App) -> Vec<SharedString> {
        let own = cx.try_global::<Self>().into_iter();
        let configs = own.flat_map(|it| &it.configs);
        configs
            .filter(|it| it.mode == mode)
            .map(|it| it.name.clone())
            .collect()
    }

    pub fn mistakes(cx: &App) -> Vec<Mistake> {
        let own = cx.try_global::<Self>();
        own.map(|it| it.found.mistakes.clone()).unwrap_or_default()
    }

    pub fn find(name: &str, mode: ThemeMode, cx: &App) -> Option<Rc<ThemeConfig>> {
        let mut configs = cx.try_global::<Self>()?.configs.iter();
        configs
            .find(|it| it.mode == mode && it.name == name)
            .cloned()
    }
}

/// Reads the themes in `folder` and those that come or change there later.
/// The first time at once, so that the window opens in the right colours.
pub fn init(folder: Option<PathBuf>, cx: &mut App) {
    let found = folder.as_deref().map(read_folder).unwrap_or_default();
    cx.set_global(OwnThemes {
        configs: configs(&found, cx),
        found,
        folder: folder.clone(),
        _watching: None,
    });
    // The thread of the watcher would make tests depend on timing.
    if let Some(folder) = folder.filter(|_| !cfg!(test)) {
        let watching = watch(&folder, cx);
        cx.global_mut::<OwnThemes>()._watching = watching;
    }
}

/// Makes the folder if it is not there, and watches it. Where that cannot be
/// done, opening the settings reads the files again.
fn watch(folder: &Path, cx: &App) -> Option<Watching> {
    fs::create_dir_all(folder).ok()?;
    let (sender, mut receiver) = futures_channel::mpsc::unbounded();
    let handler = move |event: notify::Result<notify::Event>| {
        // Reading the files is an event as well.
        if event.is_ok_and(|it| !matches!(it.kind, EventKind::Access(_))) {
            sender.unbounded_send(()).ok();
        }
    };
    let mut watcher = notify::recommended_watcher(handler).ok()?;
    watcher.watch(folder, RecursiveMode::NonRecursive).ok()?;
    let task = cx.spawn(async move |cx| {
        while receiver.next().await.is_some() {
            cx.background_executor().timer(SETTLE).await;
            while receiver.try_recv().is_ok() {}
            cx.update(look_again).await;
        }
    });
    Some(Watching {
        _watcher: watcher,
        _task: task,
    })
}

/// Reads the files again and shows what changed.
pub fn look_again(cx: &mut App) -> Task<()> {
    let Some(folder) = OwnThemes::folder(cx) else {
        return Task::ready(());
    };
    cx.spawn(async move |cx| {
        let read = cx.background_spawn(async move { read_folder(&folder) });
        let found = read.await;
        cx.update(|cx| {
            if cx.global::<OwnThemes>().found == found {
                return;
            }
            let configs = configs(&found, cx);
            let own = cx.global_mut::<OwnThemes>();
            own.configs = configs;
            own.found = found;
            for window in cx.windows() {
                window
                    .update(cx, |_, window, cx| apply_appearance(window, cx))
                    .ok();
            }
        });
    })
}

/// Beside the file of the settings.
pub fn default_folder() -> Option<PathBuf> {
    Some(Settings::default_path()?.with_file_name("themes"))
}

fn configs(found: &Found, cx: &App) -> Vec<Rc<ThemeConfig>> {
    let registry = ThemeRegistry::global(cx);
    let themes = found.themes.iter();
    themes
        .filter_map(|(_, theme)| {
            let usual = match theme.mode() {
                ThemeMode::Light => registry.default_light_theme(),
                ThemeMode::Dark => registry.default_dark_theme(),
            };
            Some(Rc::new(theme.over(usual)?))
        })
        .collect()
}

fn read_folder(folder: &Path) -> Found {
    let mut found = Found::default();
    let Ok(entries) = fs::read_dir(folder) else {
        return found;
    };
    let mut files: Vec<_> = entries
        .filter_map(|it| Some(it.ok()?.path()))
        .filter(|it| {
            it.extension()
                .is_some_and(|it| it.eq_ignore_ascii_case("json"))
        })
        .collect();
    files.sort();
    let mut names: BTreeSet<String> = super::built_in();
    for path in files.iter().take(MAX_FILES) {
        let file = path.file_name().unwrap_or_default();
        let file = shortened(&file.to_string_lossy(), MAX_NAME);
        let read = read_text(path).and_then(|text| parse(&text));
        let read = read.and_then(|theme| {
            if names.insert(theme.name.0.to_lowercase()) {
                return Ok(theme);
            }
            Err((
                None,
                tr!(
                    "another theme is also called \"{name}\"",
                    name = theme.name.0
                ),
            ))
        });
        match read {
            Ok(theme) => found.themes.push((file, theme)),
            Err((line, text)) => found.mistakes.push(Mistake { file, line, text }),
        }
    }
    found
}

/// The line of a mistake, and what it is.
type Wrong = (Option<usize>, String);

fn read_text(path: &Path) -> Result<String, Wrong> {
    let read = || -> io::Result<Result<String, String>> {
        // Not where a link points, and not a pipe that never ends.
        if !fs::symlink_metadata(path)?.is_file() {
            return Ok(Err(tr!("this is a link or a folder, not a file").into()));
        }
        let mut text = Vec::new();
        let file = fs::File::open(path)?;
        io::Read::read_to_end(&mut io::Read::take(file, MAX_SIZE + 1), &mut text)?;
        if text.len() as u64 > MAX_SIZE {
            return Ok(Err(tr!("this file is too large for a theme").into()));
        }
        Ok(String::from_utf8(text).map_err(|_| tr!("this is not text in UTF-8").into()))
    };
    match read() {
        Ok(text) => text.map_err(|it| (None, it)),
        Err(error) => Err((None, crate::problem::explain(&error))),
    }
}

fn parse(text: &str) -> Result<Theme, Wrong> {
    // Some editors put a mark at the start.
    let text = text.trim_start_matches('\u{feff}');
    serde_json::from_str(text).map_err(|error| {
        let line = Some(error.line()).filter(|it| *it > 0);
        if !error.is_data() {
            return (line, tr!("this is not right in JSON; look for a missing comma, quote or bracket here or in the line above").into());
        }
        let text = error.to_string();
        let end = format!(" at line {} column {}", error.line(), error.column());
        let text = text.strip_suffix(&end).unwrap_or(&text);
        // It can quote the file, which may hold anything.
        (line, shortened(text, MAX_MESSAGE))
    })
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Theme {
    name: Name,
    mode: Mode,
    /// Of the interface, and what the source text stands on.
    #[serde(default)]
    colors: BTreeMap<ColorName, Color>,
    /// Of the source text.
    #[serde(default)]
    code: BTreeMap<CodeName, Color>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Light,
    Dark,
}

/// What a part of the source text is called in a theme file, and by the
/// editor.
const CODE: &[(&str, &[&str])] = &[
    ("comment", &["comment", "comment.doc"]),
    ("keyword", &["keyword"]),
    ("function", &["function", "attribute"]),
    (
        "string",
        &["string", "string.special", "text.literal", "text.code.span"],
    ),
    ("number", &["number", "boolean", "constant"]),
    ("type", &["type", "constructor"]),
    ("property", &["property", "variable.special"]),
    ("tag", &["tag"]),
    ("title", &["title"]),
    ("link", &["link_text", "link_uri"]),
    (
        "special",
        &["string.escape", "string.regex", "string.special.symbol"],
    ),
];

impl Theme {
    fn mode(&self) -> ThemeMode {
        match self.mode {
            Mode::Light => ThemeMode::Light,
            Mode::Dark => ThemeMode::Dark,
        }
    }

    /// This theme with everything that it leaves out from another.
    fn over(&self, usual: &ThemeConfig) -> Option<ThemeConfig> {
        let mut theme = serde_json::to_value(usual).ok()?;
        let given = |name: &'static str| {
            let color = self.colors.get(&ColorName(name))?;
            Some(color.0.as_str())
        };
        let (colors, highlight) = derive(given);
        let all = theme.get_mut("colors")?.as_object_mut()?;
        if !colors.is_empty() {
            // The library finds the others from these, such as a button under
            // the mouse, so that they go together.
            let is_ours = |name: &str| INTERFACE.iter().any(|it| it.0 == name);
            all.retain(|name, _| is_ours(name) || SEE_THROUGH.iter().any(|it| it.0 == name));
        }
        all.extend(colors);
        let style = theme.get_mut("highlight")?.as_object_mut()?;
        style.extend(highlight);
        let syntax = style.get_mut("syntax")?.as_object_mut()?;
        for (name, color) in &self.code {
            let (_, parts) = CODE.iter().find(|it| it.0 == name.0)?;
            for part in *parts {
                let style = syntax.entry(*part).or_insert_with(|| json!({}));
                // It stays slanted or bold, if it was.
                if !style.is_object() {
                    *style = json!({});
                }
                style["color"] = color.0.clone().into();
            }
        }
        theme["name"] = self.name.0.clone().into();
        theme["is_default"] = false.into();
        serde_json::from_value(theme).ok()
    }
}

/// As it is shown in the settings, where it must stay one short line.
#[derive(Debug, Clone, PartialEq)]
struct Name(String);

/// `#rgb`, `#rrggbb`, and both with how much of it shows.
#[derive(Debug, Clone, PartialEq)]
struct Color(String);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ColorName(&'static str);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct CodeName(&'static str);

/// Reads a text and checks it, so that the mistake is known with its line.
struct Checked<T>(fn(&str) -> Result<T, String>);

impl<T> Visitor<'_> for Checked<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(tr!("a text between quotes"))
    }

    fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<T, E> {
        (self.0)(text).map_err(E::custom)
    }
}

/// What a file says, short enough to be shown, and without what would break
/// or turn the line.
fn shortened(text: &str, length: usize) -> String {
    let mut seen = text.chars().filter(|it| !is_unseen(*it));
    let mut short: String = seen.by_ref().take(length).collect();
    if seen.next().is_some() {
        short.push('…');
    }
    short
}

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        from.deserialize_str(Checked(|text| {
            let text = text.trim();
            let is_right = !text.is_empty()
                && text.chars().count() <= MAX_NAME
                && !text.chars().any(is_unseen);
            if is_right {
                return Ok(Self(text.into()));
            }
            Err(tr!(
                "the name must have between 1 and {count} characters on one line",
                count = MAX_NAME
            ))
        }))
    }
}

/// Control characters, and those that turn or hide the text around them.
fn is_unseen(letter: char) -> bool {
    letter.is_control()
        || matches!(letter, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        from.deserialize_str(Checked(|text| {
            let digits = text.strip_prefix('#').unwrap_or_default();
            let is_right = matches!(digits.len(), 3 | 4 | 6 | 8)
                && digits.bytes().all(|it| it.is_ascii_hexdigit());
            if is_right {
                return Ok(Self(text.into()));
            }
            Err(tr!(
                "\"{color}\" is not a colour; write it as #1f6fa8",
                color = shortened(text, MAX_QUOTE)
            ))
        }))
    }
}

fn known(
    text: &str,
    names: impl Iterator<Item = &'static str> + Clone,
) -> Result<&'static str, String> {
    names.clone().find(|it| *it == text).ok_or_else(|| {
        tr!(
            "there is no colour called \"{name}\" here; there are {names}",
            name = shortened(text, MAX_QUOTE),
            names = names.collect::<Vec<_>>().join(", ")
        )
    })
}

impl<'de> Deserialize<'de> for ColorName {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        from.deserialize_str(Checked(|text| {
            known(text, COLORS.iter().copied()).map(Self)
        }))
    }
}

impl<'de> Deserialize<'de> for CodeName {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        from.deserialize_str(Checked(|text| {
            known(text, CODE.iter().map(|it| it.0)).map(Self)
        }))
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{
        Hsla, Rgba, TestAppContext, component::ActiveTheme as _, component::Theme as Look,
    };

    use super::*;

    const EXAMPLES: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/how-to/examples/themes"
    );

    fn color(text: &str) -> Hsla {
        Rgba::try_from(text).unwrap().into()
    }

    fn is_near(a: Hsla, b: Hsla) -> bool {
        let (a, b) = (Rgba::from(a), Rgba::from(b));
        [a.r - b.r, a.g - b.g, a.b - b.b, a.a - b.a]
            .iter()
            .all(|it| it.abs() < 0.01)
    }

    fn mistake(text: &str) -> (Option<usize>, String) {
        parse(text).expect_err(text)
    }

    #[test]
    fn mistakes_say_what_and_where() {
        let (line, text) = mistake(
            "{\n\"name\": \"A\",\n\"mode\": \"dark\",\n\"colors\": {\n\"text\": \"red\" }}",
        );
        assert_eq!(line, Some(5));
        assert_eq!(text, "\"red\" is not a colour; write it as #1f6fa8");
        let (line, text) =
            mistake("{\"name\": \"A\", \"mode\": \"dark\",\n\"colors\": {\n\"txt\": \"#fff\" }}");
        assert_eq!(line, Some(3));
        assert!(text.starts_with("there is no colour called \"txt\" here; there are background, "));
        let (line, text) = mistake("{\n\"name\": \"A\"\n\"mode\": \"dark\"}");
        assert_eq!(line, Some(3));
        assert!(text.contains("JSON"), "{text}");
        // None of these may stop Ream, whatever it says.
        let deep = "[".repeat(30_000);
        for text in [
            "",
            "null",
            "[]",
            "{}",
            "\"",
            &deep,
            r#"{"name": "", "mode": "dark"}"#,
            r#"{"name": "a\nb", "mode": "dark"}"#,
            "{\"name\": \"a\u{202e}b\", \"mode\": \"dark\"}",
            r#"{"name": "A", "mode": "blue"}"#,
            r#"{"name": "A", "mode": "dark", "font.family": "Evil"}"#,
            r##"{"name": "A", "mode": "dark", "colors": {"text": "#é1"}}"##,
            r##"{"name": "A", "mode": "dark", "colors": {"text": "#12345"}}"##,
            r#"{"name": "A", "mode": "dark", "colors": {"text": 7}}"#,
            r#"{"name": "A", "mode": "dark", "colors": []}"#,
            r##"{"name": "A", "mode": "dark", "code": {"background": "#fff"}}"##,
        ] {
            assert!(!mistake(text).1.is_empty());
        }
        // What it says is not repeated at length, nor can it turn the line.
        let long = "a\u{202e}".repeat(20_000);
        for text in [
            format!(r#"{{"{long}": 1}}"#),
            format!(r#"{{"name": "A", "mode": "{long}"}}"#),
            format!(r##"{{"name": "A", "mode": "dark", "colors": {{"{long}": "#fff"}}}}"##),
            format!(r#"{{"name": "A", "mode": "dark", "colors": {{"text": "{long}"}}}}"#),
            format!(r#"{{"name": "A", "mode": "dark", "colors": "{long}"}}"#),
        ] {
            let text = mistake(&text).1;
            assert!(text.chars().count() <= MAX_MESSAGE + 1, "{text}");
            assert!(!text.chars().any(is_unseen), "{text}");
        }
        let name = "a".repeat(MAX_NAME + 1);
        mistake(&format!("{{\"name\": \"{name}\", \"mode\": \"dark\"}}"));
        assert!(parse("\u{feff}{\"name\": \"A\", \"mode\": \"dark\"}").is_ok());
    }

    #[test]
    fn only_small_files_in_the_folder_itself_are_read() {
        let temporary = tempfile::tempdir().unwrap();
        let folder = temporary.path().join("themes");
        assert!(read_folder(&folder) == Found::default());
        fs::create_dir_all(folder.join("folder.json")).unwrap();
        let theme = |name: &str| format!("{{\"name\": \"{name}\", \"mode\": \"dark\"}}");
        let write = |name: &str, text: &str| fs::write(folder.join(name), text).unwrap();
        write("a.json", &theme("Mine"));
        write("b.JSON", &theme("Other"));
        write("same.json", &theme("mine"));
        write("built-in.json", &theme("Solarized Dark"));
        write("usual.json", &theme("Ream Light"));
        write("notes.txt", "no theme");
        write(
            "large.json",
            &format!("{}{}", theme("Large"), " ".repeat(MAX_SIZE as usize)),
        );
        fs::write(folder.join("bytes.json"), [0xff, 0xfe]).unwrap();
        let outside = temporary.path().join("outside.json");
        fs::write(&outside, theme("Outside")).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, folder.join("link.json")).unwrap();
            // Reading one would wait for ever.
            let pipe = folder.join("pipe.json");
            let made = std::process::Command::new("mkfifo").arg(pipe).status();
            assert!(made.unwrap().success());
        }

        let found = read_folder(&folder);
        let names: Vec<_> = found.themes.iter().map(|it| it.1.name.0.as_str()).collect();
        assert_eq!(names, ["Mine", "Other"]);
        let mut wrong: Vec<_> = found.mistakes.iter().map(|it| it.file.as_str()).collect();
        wrong.retain(|it| !["link.json", "pipe.json"].contains(it));
        assert_eq!(
            wrong,
            [
                "built-in.json",
                "bytes.json",
                "folder.json",
                "large.json",
                "same.json",
                "usual.json"
            ]
        );
        if cfg!(unix) {
            for name in ["link.json", "pipe.json"] {
                assert!(found.mistakes.iter().any(|it| it.file == name));
            }
        }
    }

    /// Those that the guide shows.
    #[gpui_kit::test]
    fn the_examples_of_the_guide_work(cx: &mut TestAppContext) {
        let mut settings = Settings::default();
        settings.light_theme = "Harbour Light".into();
        settings.dark_theme = "Harbour Dark".into();
        cx.update(|cx| {
            crate::init(settings, cx);
            init(Some(EXAMPLES.into()), cx);
            assert_eq!(OwnThemes::mistakes(cx), []);
            assert_eq!(OwnThemes::names(ThemeMode::Light, cx), ["Harbour Light"]);
            assert_eq!(OwnThemes::names(ThemeMode::Dark, cx), ["Harbour Dark"]);
        });
        let window = cx.add_empty_window();
        window.update(|window, cx| {
            let usual = |cx: &mut App, window: &mut gpui_kit::Window| {
                Settings::update(cx, |it| it.light_theme = String::new());
                apply_appearance(window, cx);
                let look = cx.theme();
                (
                    look.background,
                    look.foreground,
                    look.highlight_theme.clone(),
                )
            };
            Settings::update(cx, |it| it.appearance = crate::settings::Appearance::Dark);
            apply_appearance(window, cx);
            let look = cx.theme();
            assert!(look.is_dark());
            assert!(is_near(look.background, color("#12202b")));
            assert!(is_near(look.primary, color("#f2a65a")));
            assert!(is_near(look.title_bar, color("#182a38")));
            let style = |look: &Look, name: &str| look.highlight_theme.style.syntax.style(name);
            assert!(is_near(
                style(look, "keyword").unwrap().color.unwrap(),
                color("#f2a65a")
            ));

            // The light one only has some; the rest is as in Ream Light.
            Settings::update(cx, |it| it.appearance = crate::settings::Appearance::Light);
            apply_appearance(window, cx);
            let look = cx.theme();
            assert!(is_near(look.primary, color("#1c5f86")));
            assert!(is_near(
                style(look, "keyword").unwrap().color.unwrap(),
                color("#a3470a")
            ));
            let (background, foreground) = (look.background, look.foreground);
            let string = style(look, "string");
            let usual = usual(cx, window);
            assert_eq!((background, foreground), (usual.0, usual.1));
            assert_eq!(string, usual.2.style.syntax.style("string"));
        });
    }

    #[test]
    fn the_guide_names_every_colour() {
        let guide = include_str!("../../../../docs/how-to/themes.md");
        let names = COLORS.iter().chain(CODE.iter().map(|it| &it.0));
        for name in names {
            assert!(guide.contains(&format!("`{name}`")), "{name}");
        }
    }

    #[gpui_kit::test]
    async fn a_changed_file_shows_at_once(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("mine.json");
        let write = |color: &str| {
            let colors = format!("{{ \"background\": \"{color}\" }}");
            let text =
                format!("{{\"name\": \"Mine\", \"mode\": \"light\",\n\"colors\": {colors}}}");
            fs::write(&file, text).unwrap();
        };
        write("#fff0e0");
        let mut settings = Settings::default();
        settings.light_theme = "Mine".into();
        settings.appearance = crate::settings::Appearance::Light;
        cx.update(|cx| {
            crate::init(settings, cx);
            init(Some(folder.path().into()), cx);
        });
        let cx = cx.add_empty_window();
        cx.update(apply_appearance);
        let background =
            |cx: &mut gpui_kit::VisualTestContext| cx.update(|_, cx| cx.theme().background);
        let usual = color("#ffffff");
        assert!(is_near(background(cx), color("#fff0e0")));

        write("#e0f0ff");
        cx.update(|_, cx| look_again(cx)).await;
        assert!(is_near(background(cx), color("#e0f0ff")));

        // A mistake costs only the theme, until it is right again.
        write("blue");
        cx.update(|_, cx| look_again(cx)).await;
        assert!(is_near(background(cx), usual));
        let mistakes = cx.update(|_, cx| OwnThemes::mistakes(cx));
        assert_eq!(
            mistakes[0].to_string(),
            "mine.json, line 2: \"blue\" is not a colour; write it as #1f6fa8"
        );
        write("#e0f0ff");
        cx.update(|_, cx| look_again(cx)).await;
        assert!(is_near(background(cx), color("#e0f0ff")));
        fs::remove_file(&file).unwrap();
        cx.update(|_, cx| look_again(cx)).await;
        assert!(is_near(background(cx), usual));
        assert!(cx.update(|_, cx| OwnThemes::mistakes(cx)).is_empty());
    }
}
