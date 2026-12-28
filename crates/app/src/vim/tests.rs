use std::time::Duration;

use super::*;

/// Presses keys like in Vim's documentation, such as `ciwnew<esc>`. Text has
/// `|` at the caret. Typing in insert mode works as in the editor.
struct Desk {
    vim: Vim,
    text: String,
    selections: Vec<Selection>,
    now: Instant,
    registers: Registers,
    commands: Vec<Command>,
}

impl Desk {
    fn new(text: &str) -> Self {
        let at = text.find('|').unwrap();
        Self {
            vim: Vim::default(),
            text: text.replacen('|', "", 1),
            selections: vec![(at..at, false)],
            now: Instant::now(),
            registers: Registers::new(),
            commands: Vec::new(),
        }
    }

    fn around(&self, read_only: bool) -> Around<'_> {
        Around {
            text: &self.text,
            selections: self.selections.clone(),
            page: 10,
            read_only,
            now: self.now,
        }
    }

    /// Nothing is pressed for longer than Ream waits.
    fn wait(&mut self) {
        self.now += Duration::from_secs(2);
        if self.vim.waits().is_some() {
            let mut registers = std::mem::take(&mut self.registers);
            let mut vim = std::mem::take(&mut self.vim);
            let outcome = vim.time_is_up(self.around(false), &mut registers);
            (self.vim, self.registers) = (vim, registers);
            self.follow(outcome);
        }
    }

    fn follow(&mut self, it: Outcome) {
        for edit in it.edits {
            self.text.replace_range(edit.range, &edit.new_text);
        }
        self.selections = it.selections;
        self.commands.extend(it.commands);
    }

    fn press(&mut self, key: Key, read_only: bool) {
        // Not a method, as the registers are borrowed apart.
        let around = Around {
            text: &self.text,
            selections: self.selections.clone(),
            page: 10,
            read_only,
            now: self.now,
        };
        if let Some(it) = self.vim.press(key, around, &mut self.registers) {
            self.follow(it);
            while self.vim.is_busy() {
                let mut registers = std::mem::take(&mut self.registers);
                let mut vim = std::mem::take(&mut self.vim);
                let outcome = vim.resume(self.around(read_only), &mut registers);
                (self.vim, self.registers) = (vim, registers);
                self.follow(outcome);
            }
            return;
        }
        let range = self.selections[0].0.clone();
        let (range, new) = match key {
            Key::Char(it) => (range, it.to_string()),
            Key::Enter => (range, "\n".into()),
            Key::Backspace if range.start > 0 => {
                let start = before(&self.text, range.start).unwrap();
                (start..range.end, String::new())
            }
            Key::Left => {
                let at = before(&self.text, range.start).unwrap_or(0);
                self.selections = vec![(at..at, false)];
                return;
            }
            _ => return,
        };
        self.type_in(range, &new);
    }

    /// As the editor does in insert mode.
    fn type_in(&mut self, range: Range<usize>, new: &str) {
        let at = range.start + new.len();
        let edit = TextEdit::new(range.clone(), new);
        let old = self.text.clone();
        self.vim.follow(&edit, true, || old);
        self.text.replace_range(range, new);
        self.selections = vec![(at..at, false)];
    }

    /// Someone else changes the text.
    fn others(&mut self, range: Range<usize>, new: &str) {
        let edit = TextEdit::new(range.clone(), new);
        let old = self.text.clone();
        self.vim.follow(&edit, false, || old);
        for (range, _) in &mut self.selections {
            *range = edit.map_offset(range.start)..edit.map_offset(range.end);
        }
        self.text.replace_range(range, new);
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
                ("<c-v>", Key::Ctrl('v')),
                ("<left>", Key::Left),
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
        let (range, _) = &self.selections[0];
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
    desk.selections = vec![(4..7, false)];
    desk.keys("d");
    assert_eq!(desk.shown(), "one| ");
    desk.selections = vec![(0..0, false)];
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
            let range = &desk.selections[0].0;
            assert!(desk.text.is_char_boundary(range.start));
            assert!(desk.text.is_char_boundary(range.end));
        }
    }
}

#[test]
fn macros_play_keys_again() {
    check("|a1\na2\na3\na4", "qqxjq2@q", "1\n2\n3\n|a4");
    check("|a b c d", "qqdwq@q@@", "|d");
    // What is typed belongs to it.
    check("|a\nb\nc", "qqA!<esc>jq@q", "a!\nb!\n|c");
    check("|a\nb", "qqAxy<bs>z<esc>jq0@q", "axz\nbx|z");
    check("|ab\ncd", "qqAx<left>y<esc>jq0@q", "abyx\ncd|yx");
    // It stops at the first thing that does not work.
    check("|a,b,c", "qqf,xq9@q", "ab|c");
    check("|x\nx", "qqxjq9@q", "\n|");
    // More keys, and a macro as text.
    check("|abcd", "qqxqqQxq@q", "|");
    check("|abcd", "qqxxq\"qp", "cx|xd");
    check("|abc xx", "wy$0@0", "|abc xx");
    check("|xx abcd", "\"ayww@a", "xx c|d");
    check("|a a a", "qq/a<cr>q@q", "a a |a");
    let mut desk = Desk::new("|abc");
    desk.keys("qq");
    assert_eq!(desk.vim.status(), "NORMAL @q");
    desk.keys("xq");
    assert_eq!(desk.vim.status(), "NORMAL");
    assert_eq!(desk.registers[&'q'].text, "x");
    // Only what was deleted goes to the usual register.
    assert_eq!(desk.registers[&'"'].text, "a");
    desk.keys("@z");
    assert!(desk.vim.status().contains("no macro"));
}

#[test]
fn macros_cannot_hang() {
    // Plays itself, in the end and before.
    let mut desk = Desk::new("|abc");
    desk.keys("qqq");
    desk.registers.insert('a', text_of("~h@a"));
    desk.keys("@a");
    assert!(
        desk.vim.status().contains("too long"),
        "{}",
        desk.vim.status()
    );
    desk.registers.insert('a', text_of("@a~"));
    desk.keys("@a");
    assert!(desk.vim.status().contains("too long"));
    // Doubles the text each time.
    desk.registers.insert('a', text_of("ggVGyGp@a"));
    desk.keys("@a");
    assert!(desk.vim.status().contains("too long"));
    assert!(desk.text.len() < 2 * MOST_TEXT + 100);
    assert!(!desk.vim.is_busy());
    let mut desk = Desk::new("|abc");
    desk.registers
        .insert('a', text_of(&"x".repeat(MOST_TEXT / 100)));
    desk.keys("9999\"ap");
    assert_eq!(desk.shown(), "|abc");
}

fn text_of(keys: &str) -> Register {
    Register {
        text: keys.into(),
        shape: Shape::Letters,
    }
}

#[test]
fn macros_wait_for_the_editor() {
    let mut desk = Desk::new("|abc");
    desk.registers.insert('a', text_of("xux"));
    desk.keys("@a");
    // The desk does not undo, but both keys around it did their work.
    assert_eq!(desk.commands, [Command::Undo]);
    assert_eq!(desk.shown(), "|c");
}

#[test]
fn marks_stay_with_their_text() {
    check("one\n  t|wo\nthree", "maG'a", "one\n  |two\nthree");
    check("one\n  t|wo\nthree", "maG`a", "one\n  t|wo\nthree");
    check("one\nt|wo", "maggOzero<esc>`a", "zero\none\nt|wo");
    check("one\n|two", "maOnew<esc>gg`a", "one\nnew\n|two");
    check("|a\nb\nc", "majjd'a", "|");
    check("|abc def", "wmb0d`b", "|def");
    check("|a\nb\nc", "G''", "|a\nb\nc");
    check("|a\nb\nc", "majmb:'a,'bs/$/!/<cr>", "a!\n|b!\nc");
    check("|a\nb\nc", "Vj<esc>G:'<,'>d<cr>", "|c");
    let mut desk = Desk::new("a |b");
    desk.keys("ma0");
    desk.others(0..0, "new ");
    desk.others(5..5, "er");
    assert_eq!(desk.keys("`a").shown(), "new aer |b");
    desk.keys("`z");
    assert!(desk.vim.status().contains("mark z is not set"));
    desk.keys("mA");
    assert_eq!(desk.vim.status(), "NORMAL");
}

#[test]
fn blocks_cover_columns() {
    check("a|bc\nabc\nabc", "<c-v>jd", "a|c\nac\nabc");
    check("a|bcd\nabcd", "<c-v>jlrx", "a|xxd\naxxd");
    check("a|bc\na\nabc", "<c-v>jjIx<esc>", "a|xbc\na\naxbc");
    check("|abc\na\nabc", "<c-v>jjlAx<esc>", "ab|xc\na x\nabxc");
    check("|abc\na", "<c-v>j$A;<esc>", "abc|;\na;");
    check("a|bc\nabc", "<c-v>jcxy<esc>", "a|xyc\naxyc");
    check("a|bc\nabc", "<c-v>jDx", "|\na");
    check("a|bc\nabc", "<c-v>j>", "  |abc\n  abc");
    check("a|bc\nabc", "<c-v>jU", "a|Bc\naBc");
    // It goes in as a block again, also below the last line.
    check("|ab\ncd", "<c-v>jy$p", "ab|a\ncdc");
    check("|ab\ncd", "<c-v>jdGp", "b\nd|a\n c");
    check("|ab\ncd", "<c-v>jyP", "|aab\nccd");
    check("|ab\ncd\nx", "<c-v>jlyGp", "ab\ncd\nx|ab\n cd");
    check("|ab\ncd", "ylv<esc><c-v>jp", "|ab\nad");
    // Corners, and as large a block elsewhere.
    check("|abc\nabc", "<c-v>jlohd", "|c\nc");
    check("|abc\nabc\nabc\nabc", "<c-v>jldjj.", "c\nc\n|c\nc");
    check("|a\nb\nc\nd", "<c-v>jIx<esc>jj.", "xa\nxb\n|xc\nxd");
    let mut desk = Desk::new("|ab\n\nab");
    desk.keys("<c-v>jj");
    assert_eq!(desk.vim.status(), "VISUAL BLOCK");
    assert_eq!(desk.selections, [(4..5, false), (0..1, false)]);
    desk.keys("<esc>");
    assert_eq!(desk.selections, [(4..4, false)]);
}

#[test]
fn block_inserts_survive_others() {
    let mut desk = Desk::new("|a\nb");
    desk.keys("<c-v>jIx");
    desk.others(0..0, "new\n");
    desk.others(6..6, ".");
    desk.keys("y<esc>");
    assert_eq!(desk.text, "new\nxya.\nxyb");
}

#[test]
fn replace_mode_writes_over() {
    check("|abcd", "Rxy<esc>", "x|ycd");
    check("|ab", "Rxyz<esc>", "xy|z");
    check("|abcd", "Rxyz<bs><bs><esc>", "|xbcd");
    check("|ab", "Rxyz<bs><bs><bs><esc>", "|ab");
    check("a|b\nc", "Rx<cr>y<esc>", "ax\n|y\nc");
    check("|äbc", "Rx<bs>é<esc>", "|ébc");
    check("|abcdef", "2Rxy<esc>", "xyx|yef");
    check("|abcdef", "Rxy<esc>l.", "xyx|yef");
    check("a|b", "R<bs><bs>x<esc>", "|xb");
    let mut desk = Desk::new("|abcd");
    desk.keys("Rxy");
    assert_eq!(desk.vim.status(), "REPLACE");
    desk.others(0..0, "new ");
    desk.keys("<bs><bs><esc>");
    assert_eq!(desk.text, "new abcd");
}

#[test]
fn searches_take_patterns() {
    check("|ab a1 a2", r"/a\d<cr>n", "ab a1 |a2");
    check("|ab\na\nb", "/^b$<cr>", "ab\na\n|b");
    check("|one\ntwo", "/$<cr>n", "one\ntw|o");
    check("|(x) x", "/(x) <cr>", "|(x) x");
    check("|a (x", "/(x<cr>", "a |(x");
    check("|a A", r"/\Ba|A<cr>", "a |A");
    check("|a b b b", "/b<cr>2n", "a b b |b");
    check("|a b b b", "/b<cr>3N", "a |b b b");
    check("|one two", r"/\<t<cr>", "one |two");
    check("|a b", "/b<cr>0:s//c/<cr>", "|a c");
    check("|b a", ":s/a/b/<cr>n", "|b b");
    let mut desk = Desk::new("|abc");
    desk.keys("/a(<cr>");
    assert!(desk.vim.status().contains("not a valid pattern"));
    desk.keys("/(((a{1000}){1000}){1000}){9}<cr>");
    assert!(desk.vim.status().contains("not a valid pattern"));
    // Would take ages in other dialects.
    let mut desk = Desk::new(&format!("|{}", "a".repeat(50_000)));
    desk.keys("/(a*)*b<cr>9999n");
    assert!(desk.vim.status().starts_with("NORMAL"));
    // Each match looks at all that follows.
    let mut desk = Desk::new(&format!("|{}", "a".repeat(400_000)));
    desk.keys("/a*b|a<cr>");
    assert!(desk.vim.status().contains("takes too long"));
    desk.keys(":s/a*b|a/xx/g<cr>");
    assert!(desk.vim.status().contains("takes too long"));
    assert_eq!(desk.text.len(), 400_000);
}

fn mapped(vimrc: &str, before: &str) -> Desk {
    let mut desk = Desk::new(before);
    let vimrc = Vimrc::parse(vimrc);
    assert_eq!(vimrc.mistakes, []);
    desk.vim.configure(&Rc::new(vimrc));
    desk
}

#[test]
fn keys_stand_for_others() {
    let check = |vimrc: &str, before: &str, keys: &str, after: &str| {
        let mut desk = mapped(vimrc, before);
        assert_eq!(desk.keys(keys).shown(), after, "{vimrc}: {keys}");
    };
    check("nmap H $", "|abc", "H", "ab|c");
    // Also after a count, and in the middle of a command only for motions.
    check("nmap Q x", "|abcd", "2Q", "|cd");
    check("map H $", "|abc", "dH", "|");
    check("omap H $", "|abc", "dH", "|");
    check("nmap w $", "|a b c", "dw", "|b c");
    check("nmap x $", "|xax", "fx", "xa|x");
    check("vmap x $", "|abc", "vxd", "|");
    check("nmap a x", "|abc", "vad", "[a]bc");
    // Once more only without `nore`.
    check("nmap Q W\nnmap W x", "|ab", "Q", "|b");
    check("nnoremap Q W\nnmap W x", "|a b", "Q", "a |b");
    check("nnoremap x xx", "|abcd", "x", "|cd");
    check("nmap x xl", "|abcd", "x", "b|cd");
    check(
        "let mapleader=\" \"\nnnoremap <leader>d :d<CR>",
        "|a\nb",
        " d",
        "|b",
    );
    check("nmap <C-x> x\nnmap Q <Nop>", "|abc", "Q", "|abc");
    // Into insert mode and back.
    check("nmap Q ia<Esc>l", "|b", "Q", "a|b");
    // Keys that turn out to be something else still work.
    check("nmap dq x", "|ab cd", "dw", "|cd");
    check("nmap dq x", "|ab cd", "dq", "|b cd");
    check("nmap xyz $", "|abcd", "xyl", "|bcd");
}

#[test]
fn mappings_wait_only_for_a_while() {
    // Waiting leaves the caret where the mouse put it.
    let mut desk = mapped("nmap xx $", "|abc");
    desk.keys("l");
    desk.selections = vec![(0..0, false)];
    desk.keys("x");
    assert_eq!(desk.shown(), "|abc");
    let mut desk = mapped("nmap xx $\nnmap x l", "|abc");
    desk.keys("x");
    assert_eq!(desk.shown(), "|abc");
    assert_eq!(desk.vim.status(), "NORMAL x");
    desk.wait();
    assert_eq!(desk.shown(), "a|bc");
    assert_eq!(desk.vim.waits(), None);
    let mut desk = mapped("nmap dq x", "|ab cd");
    desk.keys("d");
    desk.wait();
    desk.keys("w");
    assert_eq!(desk.shown(), "|cd");
}

#[test]
fn mappings_in_insert_mode_delay_nothing() {
    let mut desk = mapped("inoremap jk <Esc>\nimap ;a \u{3b1}", "|");
    desk.keys("ij");
    assert_eq!(desk.shown(), "j|");
    desk.keys("k");
    assert_eq!(desk.shown(), "|");
    assert_eq!(desk.vim.mode(), Mode::Normal);
    desk.keys("ix;ay");
    assert_eq!(desk.shown(), "x\u{3b1}y|");
    // Slowly, it is just text.
    desk.keys("j");
    desk.wait();
    desk.keys("k");
    assert_eq!(desk.shown(), "x\u{3b1}yjk|");
    // The same change again, without the letters that went away.
    let mut desk = mapped("inoremap jk <Esc>", "|a\nb");
    desk.keys("ixjkj0.");
    assert_eq!(desk.shown(), "xa\n|xb");
    // And in a macro.
    let mut desk = mapped("inoremap jk <Esc>", "|a\nb");
    desk.keys("qqAxjkjq@q");
    assert_eq!(desk.shown(), "ax\nb|x");
    // Both keys have to be there.
    let mut desk = mapped("inoremap jk <Esc>", "|a");
    desk.keys("ij");
    desk.type_in(0..1, "");
    desk.keys("k");
    assert_eq!(desk.shown(), "k|a");
}

#[test]
fn mappings_cannot_hang() {
    for vimrc in ["nmap a b\nnmap b a", "nmap a ab", "nmap a ba\nnmap b a"] {
        let mut desk = mapped(vimrc, "|abc");
        desk.keys("a");
        assert!(!desk.vim.is_busy(), "{vimrc}");
        assert!(desk.text.len() < 2 * MOST_TEXT, "{vimrc}");
    }
    let mut desk = mapped("nmap a b\nnmap b a", "|abc");
    desk.keys("a");
    assert!(desk.vim.status().contains("stands for itself"));
    desk.keys("x");
    assert_eq!(desk.shown(), "|bc");
    let mut desk = mapped("nmap a ~ha", "|a");
    desk.keys("a");
    assert!(!desk.vim.is_busy());
}

#[test]
fn options_change_what_keys_do() {
    let mut desk = mapped("set noignorecase nowrapscan shiftwidth=4", "|a\nB\nb");
    assert_eq!(desk.keys("/b<cr>").shown(), "a\nB\n|b");
    assert_eq!(desk.keys("n").shown(), "a\nB\n|b");
    assert!(desk.vim.status().contains("NORMAL"));
    assert_eq!(desk.keys(">>").shown(), "a\nB\n    |b");
    assert_eq!(desk.keys("<<").shown(), "a\nB\n|b");
    let mut desk = mapped("set nosmartcase", "|a\nb");
    assert_eq!(desk.keys("/B<cr>").shown(), "a\n|b");
}

#[test]
fn a_mapping_can_record() {
    let mut desk = mapped("nnoremap Q qa\nnnoremap S q", "|abcd");
    desk.keys("Qx");
    assert_eq!(desk.vim.status(), "NORMAL @a");
    desk.keys("S@a");
    assert_eq!(desk.shown(), "|cd");
}

#[test]
fn blocks_take_carriage_returns() {
    // Such as from Enter in a macro, or the clipboard.
    let paste = |shape: Shape, new: &str, before: &str, keys: &str| {
        let mut desk = Desk::new(before);
        let text = new.to_string();
        desk.registers.insert('a', Register { text, shape });
        desk.keys(keys);
        desk.text
    };
    let block = paste(Shape::Block, "x\r\ny", "|ab\ncd", "\"aP");
    assert_eq!(block, "x\rab\ny cd");
    let over = "<c-v>j\"ap";
    let same = paste(Shape::Letters, "x\r", "|ab\ncd", over);
    assert_eq!(same, "x\rb\nx\rd");
    let block = paste(Shape::Block, "x\r\ny", "|ab\ncd", over);
    assert_eq!(block, "x\rb\ny d");
    let lines = paste(Shape::Letters, "x\r\ny", "|ab\ncd", over);
    assert_eq!(lines, "x\r\nyb\nd");
    // A macro with Enter in it, over a block.
    let mut desk = Desk::new("|ab\ncd\nef");
    desk.keys("qa<cr>xq<c-v>j\"ap");
    assert_eq!(desk.text, "ab\n\rx\n\rxf");
}
