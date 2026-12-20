use super::*;

/// Presses keys like in Vim's documentation, such as `ciwnew<esc>`. Text has
/// `|` at the caret. Typing in insert mode works as in the editor.
struct Desk {
    vim: Vim,
    text: String,
    selection: Selection,
    registers: Registers,
    commands: Vec<Command>,
}

impl Desk {
    fn new(text: &str) -> Self {
        let at = text.find('|').unwrap();
        Self {
            vim: Vim::default(),
            text: text.replacen('|', "", 1),
            selection: (at..at, false),
            registers: Registers::new(),
            commands: Vec::new(),
        }
    }

    fn press(&mut self, key: Key, read_only: bool) {
        let around = Around {
            text: &self.text,
            selection: self.selection.clone(),
            page: 10,
            read_only,
        };
        if let Some(it) = self.vim.press(key, around, &mut self.registers) {
            for edit in it.edits {
                self.text.replace_range(edit.range, &edit.new_text);
            }
            self.selection = it.selection;
            self.commands.extend(it.commands);
            return;
        }
        let new = match key {
            Key::Char(it) => it.to_string(),
            Key::Enter => "\n".into(),
            _ => return,
        };
        let range = self.selection.0.clone();
        let at = range.start + new.len();
        self.text.replace_range(range, &new);
        self.selection = (at..at, false);
    }

    fn keys(&mut self, keys: &str) -> &mut Self {
        let mut rest = keys;
        while !rest.is_empty() {
            let named = [
                ("<esc>", Key::Escape),
                ("<cr>", Key::Enter),
                ("<bs>", Key::Backspace),
                ("<c-d>", Key::Ctrl('d')),
                ("<c-r>", Key::Ctrl('r')),
            ];
            let key = if let Some((name, key)) = named.iter().find(|it| rest.starts_with(it.0)) {
                rest = &rest[name.len()..];
                *key
            } else {
                let key = rest.chars().next().unwrap();
                rest = &rest[key.len_utf8()..];
                Key::Char(key)
            };
            self.press(key, false);
        }
        self
    }

    fn shown(&self) -> String {
        let mut text = self.text.clone();
        let (range, _) = &self.selection;
        if !range.is_empty() {
            text.insert(range.end, ']');
            text.insert(range.start, '[');
        } else {
            text.insert(range.start, '|');
        }
        text
    }
}

#[track_caller]
fn check(before: &str, keys: &str, after: &str) {
    let mut desk = Desk::new(before);
    desk.keys(keys);
    assert_eq!(desk.shown(), after, "{keys}");
}

#[test]
fn motions_go_where_they_should() {
    check("|one two, x", "w", "one |two, x");
    check("|one two, x", "2w", "one two|, x");
    check("|one two, x", "2W", "one two, |x");
    check("one two, |x", "bb", "one |two, x");
    check("one two, |x", "B", "one |two, x");
    check("|one two", "e", "on|e two");
    check("|one two", "ee", "one tw|o");
    check("one t|wo", "ge", "on|e two");
    check("|one\n\ntwo", "w", "one\n|\ntwo");
    check("  one |two", "0", "|  one two");
    check("  one |two", "^", "  |one two");
    check("|one\ntwo", "$", "on|e\ntwo");
    check("|one\ntwo", "$j", "one\ntw|o");
    check("thr|ee\na\nthree", "jj", "three\na\nthr|ee");
    check("|a\nb\n c", "G", "a\nb\n |c");
    check("a\nb\n |c", "gg", "|a\nb\n c");
    check("|a\nb\nc", "2G", "a\n|b\nc");
    check("|a\nb\nc\nd\ne\nf\ng", "<c-d>", "a\nb\nc\nd\ne\n|f\ng");
    check("|a\nb\n\nc\n", "}", "a\nb\n|\nc\n");
    check("a\n\nb\n|c", "{", "a\n|\nb\nc");
    check("|a, b, c", "f,", "a|, b, c");
    check("|a, b, c", "2t,", "a, |b, c");
    check("|a, b, c", "t,;", "a, |b, c");
    check("|a, b, c", "f,;,", "a|, b, c");
    check("|f(a[b])", "%", "f(a[b]|)");
    check("f(a[b]|)", "%", "f|(a[b])");
    check("|\\begin{a}x\\end{a}", "%", "\\begin{a}x|\\end{a}");
    // Not over the ends of a line.
    check("one\n|two", "h", "one\n|two");
    check("on|e\ntwo", "l", "on|e\ntwo");
    check("|äö", "l", "ä|ö");
    check("|", "wbe$jkG", "|");
}

#[test]
fn searching_goes_around() {
    check("|one two one", "/one<cr>", "one two |one");
    check("|one two one", "/one<cr>n", "|one two one");
    check("|one One", "/One<cr>", "one |One");
    check("|a \\section", "/\\sec<cr>", "a |\\section");
    check("|one two one two", "?two<cr>N", "one |two one two");
    check("o|ne ones one", "*", "one ones |one");
    check("|a b a b", "*#", "|a b a b");
    check("|one", "/x<esc>x", "|ne");
    check("|one", "/x<bs><bs>x", "|ne");
}

#[test]
fn operators_take_motions_and_objects() {
    check("|one two", "dw", "|two");
    check("one |two\nthree", "dw", "one| \nthree");
    check("|a b c d", "2dw", "|c d");
    check("|a b c d", "d2w", "|c d");
    check("|one two", "de", "| two");
    check("one |two three", "D", "one| ");
    check("o|ne\ntwo\nthree", "dd", "|two\nthree");
    check("one\n|two", "dd", "|one");
    check("|one", "dd", "|");
    check("|a\nb\nc\nd", "dj", "|c\nd");
    check("|a\nb\nc\nd", "3dd", "|d");
    check("|a, b", "dt,", "|, b");
    check("|a, b", "df,", "| b");
    check("a (b |c) d", "di(", "a (|) d");
    check("a (b |c) d", "da)", "a | d");
    check("f(a(b)|c)", "dib", "f(|)");
    check("say \"on|e\"", "di\"", "say \"|\"");
    check("one t|wo three", "diw", "one | three");
    check("one t|wo three", "daw", "one |three");
    check("one t|wo", "daw", "on|e");
    check("so $a |+ b$ is", "di$", "so $|$ is");
    check("|a\nb\n\nc", "dap", "|c");
    check("|a\nb\n\nc", "dip", "|\nc");
    check("a\n|b\n\nc", "d}", "a\n|\nc");
    check(
        "x\n\\begin{a}\n  |b\n\\end{a}\ny",
        "die",
        "x\n\\begin{a}\n|\\end{a}\ny",
    );
    check("x\n\\begin{a}\n  |b\n\\end{a}\ny", "dae", "x\n|y");
    check("|one", ">>", "  |one");
    check("a\n    |one\nb", "<<", "a\n  |one\nb");
    check("|a\n\nb", ">G", "  |a\n\n  b");
    check("one |two", "gUiw", "one |TWO");
    check("|One", "g~~", "|oNE");
    check("|abc", "x", "|bc");
    check("ab|c", "x", "a|b");
    check("ab|c", "X", "a|c");
    check("|abc", "10x", "|");
    check("a|b", "dq", "a|b");
    check("a|b", "d<esc>x", "|a");
}

#[test]
fn changing_and_inserting() {
    check("|one two", "cwnew<esc>", "ne|w two");
    check("on|e two", "cwX<esc>", "on|X two");
    check("a |b c d", "c2wX<esc>", "a |X d");
    check("  o|ne\ntwo", "ccnew<esc>", "  ne|w\ntwo");
    check("f(|a, b)", "ci(x<esc>", "f(|x)");
    check("|one", "Cx<esc>", "|x");
    check("|one", "sx<esc>", "|xne");
    check("|b", "ia<esc>", "|ab");
    check("|a", "ab<esc>", "a|b");
    check("  |a", "Ab<esc>", "  a|b");
    check("  a|b", "Ix<esc>", "  |xab");
    check("  |a\nb", "ox<esc>", "  a\n  |x\nb");
    check("  |a", "Ox<esc>", "  |x\n  a");
    check("|", "3iab<esc>", "ababa|b");
    check("|abc", "rx", "|xbc");
    check("|abc", "2rx", "x|xc");
    check("|abc", "4rx", "|abc");
    check("a| b", "r<cr>", "a\n|b");
    check("|abc", "2~", "AB|c");
    check("|a\n  b\nc", "J", "a| b\nc");
    check("|a\n  b\nc", "3J", "a b| c");
}

#[test]
fn deleted_and_copied_text_can_be_put_back() {
    check("|a b", "xp", " |ab");
    check("|one\ntwo", "ddp", "two\n|one");
    check("one\n|two", "ddP", "|two\none");
    check("|one\ntwo", "yyjp", "one\ntwo\n|one");
    check("|a\nb", "yy2p", "a\n|a\na\nb");
    check("|one two", "yiwwP", "one on|etwo");
    check("|a b", "\"cyiww\"_dw\"cp", "a |a");
    check("|one two", "yiwwviwp", "one |one");
    check("|one\ntwo", "yyjVp", "one\n|one");
    let mut desk = Desk::new("|one");
    desk.keys("\"+yy");
    assert_eq!(desk.registers[&'+'].text, "one\n");
}

#[test]
fn changes_can_be_repeated() {
    check("|a b c d", "dw..", "|d");
    check("|a b c", "cwx<esc>w.w.", "x x |x");
    check("|a\nb", "Ax<esc>j.", "ax\nb|x");
    check("|a\nb", "A!<esc>j2.", "a!\nb!|!");
    check("|a\nb\nc\nd", "Vjd.", "|");
    check("|abcdef", "vld.", "|ef");
    check("|a\nb", ">>j.", "  a\n  |b");
    check("|abcd", "x3.", "|");
    // Copying is no change.
    check("|a b c", "dwyw.", "|c");
}

#[test]
fn selecting_shows_what_is_chosen() {
    check("|one two", "ve", "[one] two");
    check("|one two", "vey", "|one two");
    check("one |two", "vbd", "|wo");
    check("a\nb|b\nc", "V", "a\n[bb]\nc");
    check("a\n|b\nc", "Vjd", "|a");
    check("|one two", "vwoU", "|ONE Two");
    check("f(a, |b)", "vi(", "f([a, b])");
    check("|a\nb\nc", "VjJ", "a| b\nc");
    check("|a b", "v$rx", "|xxx");
    check("|a", "v<esc>", "|a");
    check("|one", "vvx", "|ne");
    check("|one two", "vecx<esc>", "|x two");
}

#[test]
fn the_mouse_selects_as_well() {
    let mut desk = Desk::new("|one two");
    desk.selection = (4..7, false);
    desk.keys("d");
    assert_eq!(desk.shown(), "one| ");
    desk.selection = (0..0, false);
    desk.keys("x");
    assert_eq!(desk.shown(), "|ne ");
}

#[test]
fn lines_with_commands() {
    check("|a\nb\nc", ":3<cr>", "a\nb\n|c");
    check("|aa\naa", ":s/a/b/<cr>", "|ba\naa");
    check("|aa\naa", ":%s/a/b/g<cr>", "bb\n|bb");
    check("|a/b", ":s/\\//-/<cr>", "|a-b");
    check("|ab", ":s/(a)(b)/\\2&\\1/<cr>", "|baba");
    check(
        "|alpha",
        ":s/alpha/\\\\alpha \\beta/<cr>",
        "|\\alpha \\beta",
    );
    check("|a\na\na", "Vj:s/a/b/<cr>", "b\n|b\na");
    check("|a\nb\nc", ":2,3d<cr>", "|a");
    let mut desk = Desk::new("|a");
    desk.keys(":w<cr>:wq<cr>:foo<cr>");
    assert_eq!(desk.commands, [Command::Save, Command::SaveAndClose]);
    assert_eq!(desk.vim.status(), "NORMAL Not a command here: foo");
    desk.keys(":s/(/x/<cr>");
    assert_eq!(desk.vim.status(), "NORMAL This is not a valid pattern");
    desk.keys("uu<c-r>");
    let last = &desk.commands[2..];
    assert_eq!(last, [Command::Undo, Command::Undo, Command::Redo]);
}

#[test]
fn the_status_says_what_is_going_on() {
    let mut desk = Desk::new("|a");
    assert_eq!(desk.vim.status(), "NORMAL");
    assert_eq!(desk.keys("2d").vim.status(), "NORMAL 2d");
    assert_eq!(desk.keys("<esc>i").vim.status(), "INSERT");
    assert_eq!(desk.keys("<esc>V").vim.status(), "VISUAL LINE");
    assert_eq!(desk.keys(":").vim.status(), ":'<,'>");
}

#[test]
fn who_only_views_changes_nothing() {
    let mut desk = Desk::new("a |b");
    for key in "xiddp".chars() {
        desk.press(Key::Char(key), true);
        assert_eq!(desk.vim.mode(), Mode::Normal);
    }
    assert_eq!(desk.shown(), "a |b");
    desk.press(Key::Char('0'), true);
    assert_eq!(desk.shown(), "|a b");
}

/// Nothing may stop at half a letter or outside of the text.
#[test]
fn no_keys_break_it() {
    let keys: Vec<char> =
        "hjklwbeWBE0^$gG{}%;,nN*#dcyxXDCsSrpPJuvVoOiaIA~.<>123\"\r ftq\u{4}\u{6}($:/"
            .chars()
            .collect();
    let mut seed = 7_u32;
    let mut random = |below: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as usize % below
    };
    for _ in 0..300 {
        let mut desk = Desk::new("|ä (b) \\begin{x}\n\n  $c$ 'é'\n\\end{x}\n  \nlast ü");
        for _ in 0..60 {
            let key = match random(14) {
                0 | 1 => Key::Escape,
                2 => Key::Enter,
                _ => Key::Char(keys[random(keys.len())]),
            };
            if desk.text.len() > 5_000 {
                break;
            }
            desk.press(key, false);
            let range = &desk.selection.0;
            assert!(desk.text.is_char_boundary(range.start));
            assert!(desk.text.is_char_boundary(range.end));
        }
    }
}
