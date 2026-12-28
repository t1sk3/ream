# A colour theme of your own

You will have the colours that you like, for light and for dark, from a file that you can also pass on to others.

Ream has themes of its own: under *File → Settings…* (*Ream → Settings…* on macOS), *Appearance*, *Light theme* and *Dark theme* choose one for each. Try those first. This guide is for when none of them is right.

## 1. Put in a theme that works

1. Open the settings, *Appearance*, and click *Open folder* beside *Your own themes*. The folder is called `themes` and is in Ream's settings folder: `~/.config/ream` on Linux, `~/Library/Application Support/ream` on macOS, and `%APPDATA%\ream` on Windows.
2. Copy [harbour-dark.json](examples/themes/harbour-dark.json) and [harbour-light.json](examples/themes/harbour-light.json) into it.
3. In the settings, choose *Harbour Dark* as the *Dark theme* and *Harbour Light* as the *Light theme*. They are in the lists below Ream's own.

*Appearance*, above them, says whether Ream is light, dark or the same as the system.

## 2. Change it

Open the file in Ream or in any other editor, change a colour and save. Ream uses it at once, without starting again.

This is a complete theme. `harbour-light.json` is not much longer:

```json
{
  "name": "My Theme",
  "mode": "light",
  "colors": {
    "accent": "#1c5f86",
    "on_accent": "#ffffff"
  },
  "code": {
    "keyword": "#a3470a"
  }
}
```

- `name` is what the settings show, in at most 60 characters. Each theme needs a name of its own.
- `mode` is `light` or `dark`. A file holds one theme, so a pair takes two files.
- `colors` and `code` hold the colours. Leave out what you do not want to change: it comes from Ream Light or Ream Dark.

A colour is `#` with six digits, two each for red, green and blue, such as `#1c5f86`. Two more digits say how much of it shows, from `00` for nothing to `ff`: `#1c5f8633` is a thin layer. `#rgb` and `#rgba` work as well.

### The colours of the interface: `colors`

| Name | What it colours |
|---|---|
| `background` | Behind the source text, lists and windows |
| `bar` | The bars, the side of the window, and the line with the caret |
| `raised` | Buttons, and what is under the mouse |
| `border` | Lines around and between things |
| `text` | Text, also source text without a colour of its own |
| `muted` | Less important text, and line numbers |
| `accent` | The main button, and the ring around what has the focus |
| `on_accent` | Text on that button |
| `selection` | Selected text; give it eight digits, so that the text stays readable |
| `red`, `yellow`, `green` | Errors, warnings, and what went well |
| `blue`, `cyan`, `magenta` | Links, notes and hints |

### The colours of the source text: `code`

| Name | What it colours |
|---|---|
| `comment` | Comments |
| `keyword` | Words of the language, such as `let` |
| `function` | Commands and functions |
| `string` | Text between quotes, and code in the text |
| `number` | Numbers, and values such as `true` |
| `type` | Types |
| `property` | Names of settings and special names |
| `tag` | Tags and labels |
| `title` | Headings |
| `link` | Links |
| `special` | Escapes and symbols |

Which of these you see depends on the language of the file.

## What a theme cannot do

- It holds colours only. Fonts and sizes are in the settings, under *Appearance*.
- It does not change the pages in the preview, nor the document.
- Ream reads files that end in `.json`, up to 64 KB, directly in the folder. It does not follow links to files elsewhere.
- Themes for other editors have another form and do not work.

## When it does not work

Ream never stops because of a theme. It uses Ream Light or Ream Dark in its place, and says below *Your own themes* in the settings what is wrong, with the file and the line.

- **The theme is not in the list.** Look below *Your own themes* for what is wrong with it. If nothing is there, does the file end in `.json`, and is it in the folder itself? A light theme is only in the list of *Light theme*, a dark one only in that of *Dark theme*.
- **"… there is no colour called …"**: the name is misspelt, or it is in `code` and belongs in `colors`, or the other way round. The message has all names.
- **"… this is not right in JSON …"**: often a comma is missing between two lines, or one is left after the last. The line in the message is where Ream got stuck; the mistake can be one line higher.
- **A changed file has no effect.** Some disks, such as those of a network, do not tell Ream about changes. Close the settings and open them again: that reads the files anew.
- **Text is hard to read.** Text needs a clear difference from what is behind it. Compare `text` and `muted` with `background`, `bar` and `raised`, and each colour in `code` with `background`.
