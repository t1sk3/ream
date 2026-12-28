//! The vimrc: keys that stand for other keys, and a few options. Everything
//! else that Vim reads from such a file is refused, so it cannot run anything.

use std::{rc::Rc, time::Duration};

use super::Key;

/// Of the lines that are kept, so that a file by mistake does not matter.
const MOST_MAPS: usize = 1000;

/// When keys that stand for others count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Situation {
    Normal,
    Visual,
    /// After an operator such as `d`.
    Motion,
    Insert,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Map {
    pub situations: &'static [Situation],
    pub from: Rc<[Key]>,
    pub to: Rc<[Key]>,
    /// Whether the new keys can stand for others again.
    pub again: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub ignore_case: bool,
    /// Capitals in a pattern do make a difference.
    pub smart_case: bool,
    /// Searches go on at the other end of the text.
    pub wrap_scan: bool,
    pub shift_width: usize,
    /// How long to wait for the rest of the keys that stand for others.
    pub timeout: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            ignore_case: true,
            smart_case: true,
            wrap_scan: true,
            shift_width: super::INDENT.len(),
            timeout: Duration::from_secs(1),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mistake {
    /// Counted from 1.
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Default, PartialEq)]
pub struct Vimrc {
    pub maps: Vec<Map>,
    pub options: Options,
    pub mistakes: Vec<Mistake>,
}

/// What keys so far can become.
pub enum Found<'m> {
    /// More keys may follow.
    Longer,
    Map(&'m Map),
    Nothing,
}

impl Vimrc {
    /// Lines with a mistake are left out, and the others count.
    pub fn parse(text: &str) -> Self {
        let mut vimrc = Self::default();
        let mut leader = vec![Key::Char('\\')];
        for (index, line) in text.lines().enumerate() {
            let line = line.trim().trim_start_matches(':').trim_start();
            if line.is_empty() || line.starts_with('"') {
                continue;
            }
            if let Err(message) = vimrc.read_line(line, &mut leader) {
                let line = index + 1;
                vimrc.mistakes.push(Mistake { line, message });
            }
        }
        vimrc
    }

    fn read_line(&mut self, line: &str, leader: &mut Vec<Key>) -> Result<(), String> {
        let (command, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim_start();
        if let Some((situations, again)) = kind_of_map(command) {
            let map = read_map(rest, situations, again, leader)?;
            // The last one counts, as in Vim.
            let same = |it: &Map| it.from == map.from && it.situations == map.situations;
            self.maps.retain(|it| !same(it));
            if self.maps.len() >= MOST_MAPS {
                return Err(tr!("There are too many mappings").into());
            }
            self.maps.push(map);
            return Ok(());
        }
        match command {
            "let" => {
                *leader = read_leader(rest)?;
                Ok(())
            }
            "set" | "se" => {
                // A comment can follow.
                let options = rest.split(" \"").next().unwrap_or_default();
                options
                    .split_whitespace()
                    .try_for_each(|it| self.options.set(it))
            }
            _ => Err(tr!(
                "Ream does not know {command} here. It reads only mappings, mapleader and set.",
                command = command
            )),
        }
    }

    /// The last one counts, as in Vim.
    pub fn find(&self, keys: &[Key], situation: Situation) -> Found<'_> {
        let mut here = self.in_situation(situation);
        if here.any(|it| it.from.len() > keys.len() && it.from.starts_with(keys)) {
            return Found::Longer;
        }
        let mut here = self.in_situation(situation);
        here.find(|it| *it.from == *keys)
            .map_or(Found::Nothing, Found::Map)
    }

    /// The longest one that these keys start with.
    pub fn find_start(&self, keys: &[Key], situation: Situation) -> Option<&Map> {
        self.in_situation(situation)
            .filter(|it| keys.starts_with(&it.from))
            .max_by_key(|it| it.from.len())
    }

    /// The longest one that these keys end with.
    pub fn find_end(&self, keys: &[Key], situation: Situation) -> Option<&Map> {
        self.in_situation(situation)
            .filter(|it| keys.ends_with(&it.from))
            .max_by_key(|it| it.from.len())
    }

    /// Whether keys can stand for some that need a register or a macro.
    pub fn uses_registers(&self) -> bool {
        let mut keys = self.maps.iter().flat_map(|it| it.to.iter());
        keys.any(|it| matches!(it, Key::Char('"' | '@')))
    }

    fn in_situation(&self, situation: Situation) -> impl Iterator<Item = &Map> {
        let maps = self.maps.iter().rev();
        maps.filter(move |it| it.situations.contains(&situation))
    }
}

fn kind_of_map(command: &str) -> Option<(&'static [Situation], bool)> {
    use Situation::{Insert, Motion, Normal, Visual};
    Some(match command {
        "map" => (&[Normal, Visual, Motion], true),
        "nmap" | "nm" => (&[Normal], true),
        "vmap" | "vm" | "xmap" | "xm" => (&[Visual], true),
        "omap" | "om" => (&[Motion], true),
        "imap" | "im" => (&[Insert], true),
        "noremap" | "no" => (&[Normal, Visual, Motion], false),
        "nnoremap" | "nn" => (&[Normal], false),
        "vnoremap" | "vn" | "xnoremap" | "xn" => (&[Visual], false),
        "onoremap" | "ono" => (&[Motion], false),
        "inoremap" | "ino" => (&[Insert], false),
        _ => return None,
    })
}

fn read_map(
    rest: &str,
    situations: &'static [Situation],
    again: bool,
    leader: &[Key],
) -> Result<Map, String> {
    // Those two change nothing here.
    let mut rest = rest;
    while let Some(less) = ["<silent>", "<nowait>"]
        .iter()
        .find_map(|it| rest.strip_prefix(it))
    {
        rest = less.trim_start();
    }
    let (from, to) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let to = to.trim();
    if from.is_empty() || to.is_empty() {
        return Err(tr!("A mapping needs the keys, a space, and what they stand for").into());
    }
    let from = read_keys(from, leader)?;
    if from.is_empty() {
        return Err(tr!("A mapping needs the keys, a space, and what they stand for").into());
    }
    let is_text = |it: &Key| matches!(it, Key::Char(_));
    if situations == [Situation::Insert] && from.len() > 1 && !from.iter().all(is_text) {
        // The first ones go into the text while Ream waits for the rest.
        return Err(tr!("In insert mode, several keys can only be letters and signs").into());
    }
    Ok(Map {
        situations,
        from: from.into(),
        to: read_keys(to, leader)?.into(),
        again,
    })
}

/// Such as `<leader>w` and `:w<CR>`.
fn read_keys(text: &str, leader: &[Key]) -> Result<Vec<Key>, String> {
    let mut keys = Vec::new();
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        let name = rest
            .strip_prefix('<')
            .and_then(|it| it.split_once('>'))
            .filter(|it| !it.0.is_empty() && !it.0.contains([' ', '<']));
        let Some((name, after)) = name else {
            if letter == '|' {
                return Err(tr!(
                    "Write {name} for this sign: {sign}",
                    name = "<Bar>",
                    sign = "|"
                ));
            }
            keys.push(Key::Char(letter));
            rest = &rest[letter.len_utf8()..];
            continue;
        };
        rest = after;
        match name.to_ascii_lowercase().as_str() {
            "leader" => keys.extend(leader),
            "nop" => {}
            it => match named(it) {
                Some(key) => keys.push(key),
                None => {
                    return Err(tr!(
                        "Ream does not know the key {name}",
                        name = format!("<{name}>")
                    ));
                }
            },
        }
    }
    Ok(keys)
}

fn named(name: &str) -> Option<Key> {
    Some(match name {
        "cr" | "enter" | "return" => Key::Enter,
        "esc" => Key::Escape,
        "space" => Key::Char(' '),
        "tab" => Key::Char('\t'),
        "bs" | "backspace" => Key::Backspace,
        "del" | "delete" => Key::Delete,
        "left" => Key::Left,
        "right" => Key::Right,
        "up" => Key::Up,
        "down" => Key::Down,
        "home" => Key::Home,
        "end" => Key::End,
        "lt" => Key::Char('<'),
        "bar" => Key::Char('|'),
        "bslash" => Key::Char('\\'),
        _ => {
            let mut letters = name.strip_prefix("c-")?.chars();
            let letter = letters.next().filter(|it| it.is_ascii_lowercase())?;
            if letters.next().is_some() {
                return None;
            }
            Key::Ctrl(letter)
        }
    })
}

/// From `mapleader = " "`.
fn read_leader(rest: &str) -> Result<Vec<Key>, String> {
    let wrong = || {
        tr!(
            "Only this can be set with let: {example}",
            example = r#"let mapleader = ",""#
        )
    };
    let rest = rest.strip_prefix("g:").unwrap_or(rest);
    let rest = rest.strip_prefix("mapleader").ok_or_else(wrong)?;
    let rest = rest.trim_start().strip_prefix('=').ok_or_else(wrong)?;
    let rest = rest.trim_start();
    let quote = rest.chars().next().filter(|it| matches!(it, '"' | '\''));
    let quote = quote.ok_or_else(wrong)?;
    let (text, _) = rest[1..].rsplit_once(quote).ok_or_else(wrong)?;
    // Between double quotes, a backslash comes before a name.
    let text = if quote == '"' {
        text.replace("\\<", "<").replace("\\\\", "\\")
    } else {
        text.to_string()
    };
    let keys = read_keys(&text, &[])?;
    if keys.is_empty() {
        Err(wrong())
    } else {
        Ok(keys)
    }
}

impl Options {
    fn set(&mut self, option: &str) -> Result<(), String> {
        let unknown = || tr!("Ream does not know the option {name}", name = option);
        if let Some((name, value)) = option.split_once('=') {
            let (range, is_width) = match name {
                "shiftwidth" | "sw" => (1..=16, true),
                "timeoutlen" | "tm" => (100..=10_000, false),
                _ => return Err(unknown()),
            };
            let value = value.parse::<usize>().ok();
            let value = value.filter(|it| range.contains(it)).ok_or_else(|| {
                tr!(
                    "{name} is a number from {least} to {most}",
                    name = name,
                    least = range.start(),
                    most = range.end()
                )
            })?;
            if is_width {
                self.shift_width = value;
            } else {
                self.timeout = Duration::from_millis(value as u64);
            }
            return Ok(());
        }
        let (name, is_on) = match option.strip_prefix("no") {
            Some(name) => (name, false),
            None => (option, true),
        };
        let field = match name {
            "ignorecase" | "ic" => &mut self.ignore_case,
            "smartcase" | "scs" => &mut self.smart_case,
            "wrapscan" | "ws" => &mut self.wrap_scan,
            _ => return Err(unknown()),
        };
        *field = is_on;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(text: &str) -> Vec<Key> {
        read_keys(text, &[Key::Char(',')]).unwrap()
    }

    #[test]
    fn reads_what_it_knows() {
        let vimrc = Vimrc::parse(
            "\" My keys\r\n\nlet mapleader = \"\\<Space>\"\nnnoremap <silent> <leader>w :w<CR>\n\
             imap jk <Esc>\nmap H ^\nset noic sw=4 tm=300 \" more\n",
        );
        assert_eq!(vimrc.mistakes, []);
        assert_eq!(vimrc.maps.len(), 3);
        assert_eq!(*vimrc.maps[0].from, [Key::Char(' '), Key::Char('w')]);
        assert_eq!(*vimrc.maps[0].to, *keys(":w<cr>"));
        assert!(!vimrc.maps[0].again && vimrc.maps[1].again);
        assert_eq!(*vimrc.maps[1].to, [Key::Escape]);
        assert_eq!(vimrc.maps[2].situations.len(), 3);
        assert!(!vimrc.options.ignore_case);
        assert_eq!(vimrc.options.shift_width, 4);
        assert_eq!(vimrc.options.timeout, Duration::from_millis(300));
        // The last one counts.
        let vimrc = Vimrc::parse("nmap a b\nnmap a c");
        assert_eq!(vimrc.maps.len(), 1);
        assert_eq!(*vimrc.maps[0].to, [Key::Char('c')]);
        assert_eq!(keys("<C-d>a<lt>b < <<"), {
            let mut all = vec![Key::Ctrl('d'), Key::Char('a'), Key::Char('<')];
            all.extend("b < <<".chars().map(Key::Char));
            all
        });
    }

    #[test]
    fn mistakes_have_their_line() {
        let lines = [
            "source other.vim",
            "autocmd BufWrite * !rm x",
            "!ls",
            "call system('ls')",
            "nmap a",
            "nmap <F5> x",
            "nmap <Plug>(x) y",
            "nmap a b | c",
            "imap <C-x>a b",
            "set number",
            "set sw=99",
            "let x = 1",
            "let mapleader = 1",
        ];
        for line in lines {
            let vimrc = Vimrc::parse(&format!("nmap a b\n{line}\nnmap c d"));
            assert_eq!(vimrc.mistakes.len(), 1, "{line}");
            assert_eq!(vimrc.mistakes[0].line, 2, "{line}");
            // The rest still counts.
            assert_eq!(vimrc.maps.len(), 2, "{line}");
        }
    }
}
