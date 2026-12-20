//! Colour themes besides the two that the interface library has.

use std::collections::BTreeMap;

use gpui_kit::{
    App, SharedString,
    component::{ThemeMode, ThemeRegistry},
};
use serde_json::{Value, json};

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

impl Palette {
    fn theme(&self) -> Value {
        // Adds how much of it shows.
        let faint = |color: &str| format!("{color}26");
        let color = |color: &str| json!({ "color": color });
        let colors = BTreeMap::from([
            ("background", self.background),
            ("foreground", self.text),
            ("border", self.border),
            ("input.border", self.border),
            ("muted.background", self.raised),
            ("muted.foreground", self.muted),
            ("accent.background", self.raised),
            ("accent.foreground", self.text),
            ("primary.background", self.accent),
            ("primary.foreground", self.on_accent),
            ("secondary.background", self.raised),
            ("secondary.foreground", self.text),
            ("danger.background", self.red),
            ("danger.foreground", self.background),
            ("success.background", self.green),
            ("success.foreground", self.background),
            ("warning.background", self.yellow),
            ("warning.foreground", self.background),
            ("info.background", self.cyan),
            ("info.foreground", self.background),
            ("caret", self.text),
            ("ring", self.accent),
            ("link", self.blue),
            ("list.active.background", self.selection),
            ("list.active.border", self.accent),
            ("list.highlight.foreground", self.blue),
            ("selection.background", self.selection),
            ("scrollbar.background", "#00000000"),
            ("scrollbar.thumb.background", self.border),
            ("scrollbar.thumb.hover.background", self.muted),
            ("sidebar.background", self.bar),
            ("switch.background", self.border),
            ("tab.background", "#00000000"),
            ("tab.foreground", self.muted),
            ("tab.active.background", self.background),
            ("tab.active.foreground", self.text),
            ("tab_bar.background", self.bar),
            ("tab_bar.segmented.background", self.bar),
            ("title_bar.background", self.bar),
            ("title_bar.border", self.border),
            ("status_bar.background", self.bar),
            ("overlay", "#00000040"),
            ("window.border", self.border),
            ("base.red", self.red),
            ("base.green", self.green),
            ("base.yellow", self.yellow),
            ("base.blue", self.blue),
            ("base.magenta", self.magenta),
            ("base.cyan", self.cyan),
        ]);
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
        let highlight = json!({
                        "editor.foreground": self.text,
                        "editor.background": self.background,
                        "editor.active_line.background": self.bar,
                        "editor.line_number": self.muted,
                        "editor.active_line_number": self.text,
                        "editor.invisible": self.border,
                        "conflict": self.yellow,
                        "created": self.green,
                        "created.background": faint(self.green),
                        "deleted": self.red,
                        "deleted.background": faint(self.red),
                        "modified": self.yellow,
                        "modified.background": faint(self.yellow),
                        "error": self.red,
                        "error.background": faint(self.red),
                        "error.border": self.red,
                        "warning": self.yellow,
                        "warning.background": faint(self.yellow),
                        "warning.border": self.yellow,
                        "info": self.blue,
                        "info.background": faint(self.blue),
                        "info.border": self.blue,
                        "hint": self.magenta,
                        "hint.background": faint(self.magenta),
                        "hint.border": self.magenta,
                        "success": self.green,
                        "success.background": faint(self.green),
                        "hidden": self.muted,
                        "predictive": self.muted,
                        "syntax": syntax,
        });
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
    let themes = json!({ "name": "Rustex", "themes": themes }).to_string();
    let loaded = ThemeRegistry::global_mut(cx).load_themes_from_str(&themes);
    if let Err(error) = loaded {
        eprintln!("rustex: cannot load the themes: {error}");
    }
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
