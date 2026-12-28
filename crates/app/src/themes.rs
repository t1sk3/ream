//! Colour themes besides the two that the interface library has.

use std::collections::BTreeSet;

use gpui_kit::{
    App, SharedString,
    component::{ThemeMode, ThemeRegistry},
};
use serde_json::{Map, Value, json};

pub mod own;

pub use own::OwnThemes;

/// The colours that everything else follows from.
struct Palette {
    name: &'static str,
    is_dark: bool,
    background: &'static str,
    /// Bars and the side of the window.
    bar: &'static str,
    /// Below the mouse, and buttons.
    raised: &'static str,
    border: &'static str,
    text: &'static str,
    muted: &'static str,
    accent: &'static str,
    on_accent: &'static str,
    selection: &'static str,
    red: &'static str,
    green: &'static str,
    yellow: &'static str,
    blue: &'static str,
    magenta: &'static str,
    cyan: &'static str,
}

const PALETTES: &[Palette] = &[
    Palette {
        name: "Solarized Light",
        is_dark: false,
        background: "#fdf6e3",
        bar: "#eee8d5",
        raised: "#e6dfc8",
        border: "#d6cfb9",
        text: "#073642",
        muted: "#4a5f66",
        accent: "#1f6fa8",
        on_accent: "#fdf6e3",
        selection: "#268bd240",
        red: "#c4201d",
        green: "#5f6e00",
        yellow: "#8a6500",
        blue: "#1f6fa8",
        magenta: "#b8286f",
        cyan: "#1b7770",
    },
    Palette {
        name: "Solarized Dark",
        is_dark: true,
        background: "#002b36",
        bar: "#073642",
        raised: "#0d4452",
        border: "#15505f",
        text: "#eee8d5",
        muted: "#a3b1b1",
        accent: "#4ba3e0",
        on_accent: "#002b36",
        selection: "#268bd259",
        red: "#f2706d",
        green: "#a3b800",
        yellow: "#d1a012",
        blue: "#4ba3e0",
        magenta: "#e87bb0",
        cyan: "#3fbab0",
    },
    Palette {
        name: "Gruvbox Light",
        is_dark: false,
        background: "#fbf1c7",
        bar: "#f2e5bc",
        raised: "#ebdbb2",
        border: "#d5c4a1",
        text: "#3c3836",
        muted: "#665c54",
        accent: "#076678",
        on_accent: "#fbf1c7",
        selection: "#07667833",
        red: "#9d0006",
        green: "#5f5b0b",
        yellow: "#85560c",
        blue: "#076678",
        magenta: "#8f3f71",
        cyan: "#37654b",
    },
    Palette {
        name: "Gruvbox Dark",
        is_dark: true,
        background: "#282828",
        bar: "#32302f",
        raised: "#3c3836",
        border: "#504945",
        text: "#ebdbb2",
        muted: "#bdae93",
        accent: "#83a598",
        on_accent: "#282828",
        selection: "#83a5984d",
        red: "#fb6a57",
        green: "#b8bb26",
        yellow: "#fabd2f",
        blue: "#83a598",
        magenta: "#d3869b",
        cyan: "#8ec07c",
    },
    Palette {
        name: "Catppuccin Latte",
        is_dark: false,
        background: "#eff1f5",
        bar: "#e6e9ef",
        raised: "#dce0e8",
        border: "#ccd0da",
        text: "#4c4f69",
        muted: "#5c5f77",
        accent: "#1e66f5",
        on_accent: "#ffffff",
        selection: "#1e66f533",
        red: "#d20f39",
        green: "#2f7d20",
        yellow: "#9a5f00",
        blue: "#1a5ce0",
        magenta: "#8839ef",
        cyan: "#12747a",
    },
    Palette {
        name: "Catppuccin Mocha",
        is_dark: true,
        background: "#1e1e2e",
        bar: "#181825",
        raised: "#313244",
        border: "#45475a",
        text: "#cdd6f4",
        muted: "#a6adc8",
        accent: "#89b4fa",
        on_accent: "#1e1e2e",
        selection: "#89b4fa4d",
        red: "#f38ba8",
        green: "#a6e3a1",
        yellow: "#f9e2af",
        blue: "#89b4fa",
        magenta: "#cba6f7",
        cyan: "#94e2d5",
    },
    Palette {
        name: "Nord",
        is_dark: true,
        background: "#2e3440",
        bar: "#3b4252",
        raised: "#434c5e",
        border: "#4c566a",
        text: "#eceff4",
        muted: "#c0c8d8",
        accent: "#88c0d0",
        on_accent: "#2e3440",
        selection: "#88c0d04d",
        red: "#e58f97",
        green: "#a3be8c",
        yellow: "#ebcb8b",
        blue: "#8fb3d9",
        magenta: "#c9a3c2",
        cyan: "#8fbcbb",
    },
    Palette {
        name: "High Contrast Light",
        is_dark: false,
        background: "#ffffff",
        bar: "#f0f0f0",
        raised: "#e0e0e0",
        border: "#595959",
        text: "#000000",
        muted: "#333333",
        accent: "#003d99",
        on_accent: "#ffffff",
        selection: "#0050c840",
        red: "#990000",
        green: "#004d00",
        yellow: "#5c3d00",
        blue: "#003d99",
        magenta: "#66006b",
        cyan: "#004c54",
    },
    Palette {
        name: "High Contrast Dark",
        is_dark: true,
        background: "#000000",
        bar: "#0d0d0d",
        raised: "#262626",
        border: "#a6a6a6",
        text: "#ffffff",
        muted: "#d9d9d9",
        accent: "#ffd60a",
        on_accent: "#000000",
        selection: "#3d7bff80",
        red: "#ff9999",
        green: "#7dff8a",
        yellow: "#ffd60a",
        blue: "#99c9ff",
        magenta: "#ffa8ff",
        cyan: "#7df3ff",
    },
];

/// The colours that a theme can set, by the names in its file.
const COLORS: &[&str] = &[
    "background",
    "bar",
    "raised",
    "border",
    "text",
    "muted",
    "accent",
    "on_accent",
    "selection",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
];

/// What the interface library calls its colours, and which of ours each is.
/// It finds the others from these.
const INTERFACE: &[(&str, &str)] = &[
    ("background", "background"),
    ("foreground", "text"),
    ("border", "border"),
    ("input.border", "border"),
    ("muted.background", "raised"),
    ("muted.foreground", "muted"),
    ("accent.background", "raised"),
    ("accent.foreground", "text"),
    ("primary.background", "accent"),
    ("primary.foreground", "on_accent"),
    ("secondary.background", "raised"),
    ("secondary.foreground", "text"),
    ("danger.background", "red"),
    ("danger.foreground", "background"),
    ("success.background", "green"),
    ("success.foreground", "background"),
    ("warning.background", "yellow"),
    ("warning.foreground", "background"),
    ("info.background", "cyan"),
    ("info.foreground", "background"),
    ("caret", "text"),
    ("ring", "accent"),
    ("link", "blue"),
    ("list.active.background", "selection"),
    ("list.active.border", "accent"),
    ("list.highlight.foreground", "blue"),
    ("selection.background", "selection"),
    ("scrollbar.thumb.background", "border"),
    ("scrollbar.thumb.hover.background", "muted"),
    ("sidebar.background", "bar"),
    ("switch.background", "border"),
    ("tab.foreground", "muted"),
    ("tab.active.background", "background"),
    ("tab.active.foreground", "text"),
    ("tab_bar.background", "bar"),
    ("tab_bar.segmented.background", "bar"),
    ("title_bar.background", "bar"),
    ("title_bar.border", "border"),
    ("status_bar.background", "bar"),
    ("window.border", "border"),
    ("base.red", "red"),
    ("base.green", "green"),
    ("base.yellow", "yellow"),
    ("base.blue", "blue"),
    ("base.magenta", "magenta"),
    ("base.cyan", "cyan"),
];

/// What lets the things below it show, in every theme.
const SEE_THROUGH: &[(&str, &str)] = &[
    ("scrollbar.background", "#00000000"),
    ("tab.background", "#00000000"),
    ("overlay", "#00000040"),
];

/// The same for the source text and its marks. Those that end in
/// `.background` are faint.
const EDITOR: &[(&str, &str)] = &[
    ("editor.foreground", "text"),
    ("editor.active_line.background", "bar"),
    ("editor.line_number", "muted"),
    ("editor.active_line_number", "text"),
    ("editor.invisible", "border"),
    ("conflict", "yellow"),
    ("created", "green"),
    ("created.background", "green"),
    ("deleted", "red"),
    ("deleted.background", "red"),
    ("modified", "yellow"),
    ("modified.background", "yellow"),
    ("error", "red"),
    ("error.background", "red"),
    ("error.border", "red"),
    ("warning", "yellow"),
    ("warning.background", "yellow"),
    ("warning.border", "yellow"),
    ("info", "blue"),
    ("info.background", "blue"),
    ("info.border", "blue"),
    ("hint", "magenta"),
    ("hint.background", "magenta"),
    ("hint.border", "magenta"),
    ("success", "green"),
    ("success.background", "green"),
    ("hidden", "muted"),
    ("predictive", "muted"),
];

/// The colours of the library for those of a theme, as far as it gives them:
/// for the interface, and for the source text.
fn derive<'a>(
    given: impl Fn(&'static str) -> Option<&'a str>,
) -> (Map<String, Value>, Map<String, Value>) {
    let interface = INTERFACE
        .iter()
        .filter_map(|(name, ours)| Some(((*name).to_owned(), given(ours)?.into())))
        .collect();
    let mut editor: Map<String, Value> = EDITOR
        .iter()
        .filter_map(|(name, ours)| {
            let color = given(ours)?;
            let is_faint = name.ends_with(".background") && !name.starts_with("editor.");
            let color = if is_faint { faint(color) } else { color.into() };
            Some(((*name).to_owned(), color.into()))
        })
        .collect();
    if let Some(color) = given("background") {
        editor.insert("editor.background".into(), color.into());
    }
    (interface, editor)
}

/// The colour with little of it showing.
fn faint(color: &str) -> String {
    let digits = color.trim_start_matches('#');
    let digits = match digits.len() {
        // One digit for each part stands for two equal ones.
        3 | 4 => digits.chars().take(3).flat_map(|it| [it, it]).collect(),
        _ => digits.chars().take(6).collect::<String>(),
    };
    format!("#{digits}26")
}

impl Palette {
    fn color(&self, name: &str) -> &'static str {
        match name {
            "background" => self.background,
            "bar" => self.bar,
            "raised" => self.raised,
            "border" => self.border,
            "text" => self.text,
            "muted" => self.muted,
            "accent" => self.accent,
            "on_accent" => self.on_accent,
            "selection" => self.selection,
            "red" => self.red,
            "green" => self.green,
            "yellow" => self.yellow,
            "blue" => self.blue,
            "magenta" => self.magenta,
            _ => self.cyan,
        }
    }

    fn theme(&self) -> Value {
        let color = |color: &str| json!({ "color": color });
        let (mut colors, mut highlight) = derive(|name| Some(self.color(name)));
        let clear = SEE_THROUGH.iter();
        colors.extend(clear.map(|(name, color)| ((*name).to_owned(), (*color).into())));
        let syntax = json!({
            "attribute": color(self.blue),
            "boolean": color(self.magenta),
            "comment": color(self.muted),
            "comment.doc": color(self.muted),
            "constant": color(self.magenta),
            "constructor": color(self.yellow),
            "embedded": color(self.text),
            "emphasis": { "font_style": "italic" },
            "emphasis.strong": { "font_weight": 700 },
            "function": color(self.blue),
            "keyword": color(self.red),
            "link_text": color(self.blue),
            "link_uri": { "color": self.cyan, "font_style": "italic" },
            "number": color(self.magenta),
            "property": color(self.cyan),
            "string": color(self.green),
            "string.escape": color(self.cyan),
            "string.regex": color(self.cyan),
            "string.special": color(self.green),
            "string.special.symbol": color(self.green),
            "tag": color(self.blue),
            "text.literal": color(self.green),
            "text.code.span": color(self.green),
            "title": { "color": self.yellow, "font_weight": 600 },
            "type": color(self.yellow),
            "variable.special": color(self.cyan),
        });
        highlight.insert("syntax".into(), syntax);
        json!({
            "name": self.name,
            "mode": if self.is_dark { "dark" } else { "light" },
            "colors": colors,
            "highlight": highlight,
        })
    }
}

pub fn load(cx: &mut App) {
    let themes: Vec<_> = PALETTES.iter().map(Palette::theme).collect();
    let themes = json!({ "name": "Ream", "themes": themes }).to_string();
    let loaded = ThemeRegistry::global_mut(cx).load_themes_from_str(&themes);
    if let Err(error) = loaded {
        eprintln!("ream: cannot load the themes: {error}");
    }
}

/// The names that Ream has already, in small letters. Files cannot use them.
fn built_in() -> BTreeSet<String> {
    let usual = ["Ream Light", "Ream Dark", "Default Light", "Default Dark"];
    let ours = PALETTES.iter().map(|it| it.name);
    ours.chain(usual).map(str::to_lowercase).collect()
}

/// Their names, with ours after the usual one, which has no name of its own.
pub fn names(mode: ThemeMode) -> Vec<SharedString> {
    let is_dark = mode == ThemeMode::Dark;
    let ours = PALETTES.iter().filter(|it| it.is_dark == is_dark);
    ours.map(|it| it.name.into()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As in the guidelines for accessible web pages.
    fn contrast(a: &str, b: &str) -> f64 {
        let light = |color: &str| {
            let part = |at: usize| {
                let value = u8::from_str_radix(&color[at..at + 2], 16).unwrap();
                let value = f64::from(value) / 255.;
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * part(1) + 0.7152 * part(3) + 0.0722 * part(5) + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn faint_colours_come_from_every_form() {
        for color in ["#123", "#1234", "#112233", "#11223344"] {
            assert_eq!(faint(color), "#11223326");
        }
        // So that `Palette::color` knows every name.
        let palette = &PALETTES[0];
        let others = COLORS.iter().filter(|it| **it != "cyan");
        for name in others {
            let is_link = palette.color(name) == palette.cyan;
            assert!(!is_link, "{name}");
        }
        let ours = INTERFACE.iter().chain(EDITOR).map(|it| it.1);
        for name in ours {
            assert!(COLORS.contains(&name), "{name}");
        }
    }

    #[test]
    fn every_theme_can_be_read() {
        let mut problems = Vec::new();
        for it in PALETTES {
            let least = if it.name.starts_with("High") { 7. } else { 4.5 };
            let code = [it.red, it.green, it.yellow, it.blue, it.magenta, it.cyan];
            let mut pairs: Vec<_> = code.iter().map(|color| (*color, it.background)).collect();
            for background in [it.background, it.bar, it.raised] {
                pairs.extend([(it.text, background), (it.muted, background)]);
            }
            pairs.push((it.on_accent, it.accent));
            for (text, background) in pairs {
                let contrast = contrast(text, background);
                if contrast < least {
                    problems.push(format!(
                        "{}: {text} on {background} is {contrast:.2}",
                        it.name
                    ));
                }
            }
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}
