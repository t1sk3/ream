//! What the keys of a command mean.

use super::{
    Mode,
    block::BlockSize,
    control, marks,
    places::{Motion, Object},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operator {
    Delete,
    Change,
    Copy,
    Indent,
    Outdent,
    Upper,
    Lower,
    Flip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Selection,
    /// So many letters or lines from the caret on.
    Letters,
    Lines,
    Motion(Motion),
    /// And whether what is around it belongs to it.
    Object(Object, bool),
    /// From the caret on.
    Block(BlockSize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Here,
    Behind,
    LineStart,
    LineEnd,
    Below,
    Above,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Move(Motion),
    /// By lines as they are on the screen.
    Rows(bool),
    Center,
    Operate(Operator, Target),
    Object(Object, bool),
    Insert(Place),
    /// In front of a block or behind it. When it is repeated, of this size
    /// from the caret on.
    InsertAtBlock {
        behind: bool,
        size: Option<BlockSize>,
    },
    /// Replace mode.
    Overwrite,
    Put {
        before: bool,
    },
    Replace(char),
    FlipCase,
    Join,
    Undo,
    Redo,
    Repeat,
    Visual(Mode),
    Swap,
    SwapColumns,
    /// Everything from the start of a block to the end of its lines.
    ToLineEnds(Operator),
    Mark(char),
    /// Keep the next keys in a register.
    Record(char),
    /// `None` is the last one.
    Play(Option<char>),
    Prompt(char),
}

impl What {
    pub fn is_change(self) -> bool {
        matches!(
            self,
            Self::Operate(..)
                | Self::Insert(_)
                | Self::InsertAtBlock { .. }
                | Self::Overwrite
                | Self::Put { .. }
                | Self::Replace(_)
                | Self::FlipCase
                | Self::Join
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub register: char,
    pub count: Option<usize>,
    pub what: What,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    /// There is no command yet, at most a count and a register.
    Command,
    /// There is an operator, but not what it works on.
    Motion,
    /// The command is not complete in another way.
    More,
    Bad,
}

struct Keys<'a>(&'a [char]);

impl Keys<'_> {
    fn next(&mut self) -> Result<char, Stop> {
        let (first, rest) = self.0.split_first().ok_or(Stop::More)?;
        self.0 = rest;
        Ok(*first)
    }

    fn count(&mut self) -> Option<usize> {
        let mut count = None;
        while let Some(digit) = self.0.first().and_then(|it| it.to_digit(10)) {
            // A zero alone goes to the start of the line.
            if count.is_none() && digit == 0 {
                break;
            }
            // Nobody means more, and it would take forever.
            count = Some((count.unwrap_or(0) * 10 + digit as usize).min(10_000));
            self.0 = &self.0[1..];
        }
        count
    }
}

pub fn parse(typed: &[char], mode: Mode) -> Result<Action, Stop> {
    let is_visual = mode.is_visual();
    let mut keys = Keys(typed);
    let mut register = '"';
    let mut count = keys.count();
    if keys.0.first() == Some(&'"') {
        keys.next()?;
        register = keys.next()?;
        if register == '*' {
            register = '+';
        }
        if !register.is_ascii_alphanumeric() && !['"', '+', '_'].contains(&register) {
            return Err(Stop::Bad);
        }
        count = times(count, keys.count());
    }
    let first = keys.next().map_err(|_| Stop::Command)?;
    let what = match operator(first, &mut keys)? {
        Some((operator, name)) => {
            if is_visual {
                What::Operate(operator, Target::Selection)
            } else {
                count = times(count, keys.count());
                What::Operate(operator, target(name, &mut keys)?)
            }
        }
        None if mode == Mode::VisualBlock => in_block(first, &mut keys)?,
        None if is_visual => in_visual(first, &mut keys)?,
        None => in_normal(first, &mut keys)?,
    };
    Ok(Action {
        register,
        count,
        what,
    })
}

fn times(one: Option<usize>, other: Option<usize>) -> Option<usize> {
    match (one, other) {
        (Some(one), Some(other)) => Some((one * other).min(10_000)),
        (one, other) => one.or(other),
    }
}

/// With the key that stands for whole lines if it comes again.
fn operator(first: char, keys: &mut Keys) -> Result<Option<(Operator, char)>, Stop> {
    let operator = match first {
        'd' => Operator::Delete,
        'c' => Operator::Change,
        'y' => Operator::Copy,
        '>' => Operator::Indent,
        '<' => Operator::Outdent,
        'g' => {
            let (operator, name) = match keys.0.first() {
                None => return Err(Stop::More),
                Some('U') => (Operator::Upper, 'U'),
                Some('u') => (Operator::Lower, 'u'),
                Some('~') => (Operator::Flip, '~'),
                Some(_) => return Ok(None),
            };
            keys.next()?;
            return Ok(Some((operator, name)));
        }
        _ => return Ok(None),
    };
    Ok(Some((operator, first)))
}

fn target(name: char, keys: &mut Keys) -> Result<Target, Stop> {
    let first = keys.next().map_err(|_| Stop::Motion)?;
    if first == name {
        return Ok(Target::Lines);
    }
    if matches!(first, 'i' | 'a') {
        let object = object(keys.next()?).ok_or(Stop::Bad)?;
        return Ok(Target::Object(object, first == 'a'));
    }
    motion(first, keys)?.map(Target::Motion).ok_or(Stop::Bad)
}

fn object(name: char) -> Option<Object> {
    Some(match name {
        'w' => Object::Word { big: false },
        'W' => Object::Word { big: true },
        'p' => Object::Paragraph,
        '"' | '\'' | '`' => Object::Quoted(name),
        '$' => Object::Quoted('$'),
        '(' | ')' | 'b' => Object::Block('(', ')'),
        '{' | '}' | 'B' => Object::Block('{', '}'),
        '[' | ']' => Object::Block('[', ']'),
        '<' | '>' => Object::Block('<', '>'),
        'e' => Object::Environment,
        _ => return None,
    })
}

fn motion(first: char, keys: &mut Keys) -> Result<Option<Motion>, Stop> {
    const HALF_DOWN: char = control('d');
    const HALF_UP: char = control('u');
    const PAGE_DOWN: char = control('f');
    const PAGE_UP: char = control('b');
    Ok(Some(match first {
        'h' => Motion::Left,
        'l' | ' ' => Motion::Right,
        'j' => Motion::Down,
        'k' => Motion::Up,
        'w' | 'W' => Motion::Word { big: first == 'W' },
        'b' | 'B' => Motion::WordBack { big: first == 'B' },
        'e' | 'E' => Motion::WordEnd { big: first == 'E' },
        '0' => Motion::LineStart,
        '^' => Motion::FirstLetter,
        '$' => Motion::LineEnd,
        '_' => Motion::ThisLine,
        '\r' | '+' => Motion::NextLine,
        '-' => Motion::LineBefore,
        'G' => Motion::LastLine,
        '{' => Motion::Paragraph { back: true },
        '}' => Motion::Paragraph { back: false },
        'f' | 'F' | 't' | 'T' => Motion::Find {
            what: keys.next()?,
            till: matches!(first, 't' | 'T'),
            back: matches!(first, 'F' | 'T'),
        },
        ';' => Motion::FindAgain { reverse: false },
        ',' => Motion::FindAgain { reverse: true },
        '\'' | '`' => {
            let name = keys.next()?;
            let is_known = marks::is_name(name) || matches!(name, '\'' | '`' | '<' | '>' | '.');
            if !is_known {
                return Err(Stop::Bad);
            }
            Motion::Mark {
                name,
                line: first == '\'',
            }
        }
        '%' => Motion::Partner,
        'n' => Motion::SearchAgain { reverse: false },
        'N' => Motion::SearchAgain { reverse: true },
        '*' => Motion::SearchWord { back: false },
        '#' => Motion::SearchWord { back: true },
        HALF_DOWN | HALF_UP => Motion::Scroll {
            half: true,
            down: first == HALF_DOWN,
        },
        PAGE_DOWN | PAGE_UP => Motion::Scroll {
            half: false,
            down: first == PAGE_DOWN,
        },
        'g' => match keys.next()? {
            'g' => Motion::FirstLine,
            'e' => Motion::WordEndBack { big: false },
            'E' => Motion::WordEndBack { big: true },
            _ => return Err(Stop::Bad),
        },
        _ => return Ok(None),
    }))
}

/// What works with and without a selection.
fn in_both(first: char, keys: &mut Keys) -> Result<What, Stop> {
    const BLOCK: char = control('v');
    Ok(match first {
        BLOCK => What::Visual(Mode::VisualBlock),
        'm' => What::Mark(
            Some(keys.next()?)
                .filter(|it| marks::is_name(*it))
                .ok_or(Stop::Bad)?,
        ),
        'q' => What::Record(Some(keys.next()?).filter(is_register).ok_or(Stop::Bad)?),
        '@' => What::Play(match keys.next()? {
            '@' => None,
            '*' => Some('+'),
            it if is_register(&it) || it == '+' => Some(it),
            _ => return Err(Stop::Bad),
        }),
        'g' if matches!(keys.0.first(), Some('j' | 'k')) => What::Rows(keys.next()? == 'j'),
        'z' => match keys.next()? {
            'z' | '.' | 't' | 'b' => What::Center,
            _ => return Err(Stop::Bad),
        },
        'r' => What::Replace(keys.next()?),
        'J' => What::Join,
        'p' | 'P' => What::Put {
            before: first == 'P',
        },
        'v' => What::Visual(Mode::Visual),
        'V' => What::Visual(Mode::VisualLine),
        ':' | '/' | '?' => What::Prompt(first),
        _ => What::Move(motion(first, keys)?.ok_or(Stop::Bad)?),
    })
}

fn is_register(name: &char) -> bool {
    name.is_ascii_alphanumeric() || *name == '"'
}

fn in_block(first: char, keys: &mut Keys) -> Result<What, Stop> {
    Ok(match first {
        'I' | 'A' => What::InsertAtBlock {
            behind: first == 'A',
            size: None,
        },
        'O' => What::SwapColumns,
        'C' => What::ToLineEnds(Operator::Change),
        'D' => What::ToLineEnds(Operator::Delete),
        _ => in_visual(first, keys)?,
    })
}

fn in_visual(first: char, keys: &mut Keys) -> Result<What, Stop> {
    let operate = |operator| What::Operate(operator, Target::Selection);
    Ok(match first {
        'x' | 'X' | 'D' => operate(Operator::Delete),
        's' | 'C' | 'S' => operate(Operator::Change),
        'Y' => operate(Operator::Copy),
        'u' => operate(Operator::Lower),
        'U' => operate(Operator::Upper),
        '~' => operate(Operator::Flip),
        'o' | 'O' => What::Swap,
        'i' | 'a' => What::Object(object(keys.next()?).ok_or(Stop::Bad)?, first == 'a'),
        _ => in_both(first, keys)?,
    })
}

fn in_normal(first: char, keys: &mut Keys) -> Result<What, Stop> {
    const REDO: char = control('r');
    let to = |operator, motion| What::Operate(operator, Target::Motion(motion));
    Ok(match first {
        'x' => to(Operator::Delete, Motion::Right),
        'X' => to(Operator::Delete, Motion::Left),
        'D' => to(Operator::Delete, Motion::LineEnd),
        's' => to(Operator::Change, Motion::Right),
        'C' => to(Operator::Change, Motion::LineEnd),
        'S' => What::Operate(Operator::Change, Target::Lines),
        'Y' => What::Operate(Operator::Copy, Target::Lines),
        'i' => What::Insert(Place::Here),
        'a' => What::Insert(Place::Behind),
        'I' => What::Insert(Place::LineStart),
        'A' => What::Insert(Place::LineEnd),
        'o' => What::Insert(Place::Below),
        'O' => What::Insert(Place::Above),
        'R' => What::Overwrite,
        '~' => What::FlipCase,
        'u' => What::Undo,
        REDO => What::Redo,
        '.' => What::Repeat,
        _ => in_both(first, keys)?,
    })
}
