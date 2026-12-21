//! The plural rule of a language, as gettext writes it in a `.po` file, such
//! as `nplurals=3; plural=(n==1 ? 0 : n%10>=2 && n%10<=4 ? 1 : 2);`.

#[derive(Debug, Clone, PartialEq)]
pub enum Rule {
    N,
    Number(u64),
    Not(Box<Rule>),
    Both(Box<Rule>, Op, Box<Rule>),
    Choice(Box<Rule>, Box<Rule>, Box<Rule>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op {
    Or,
    And,
    Equal,
    Unequal,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Plus,
    Minus,
    Times,
    Divided,
    Remainder,
}

impl Op {
    /// How strongly it binds; `None` for what is no operator.
    fn strength(token: &str) -> Option<(Self, u8)> {
        Some(match token {
            "||" => (Self::Or, 1),
            "&&" => (Self::And, 2),
            "==" => (Self::Equal, 3),
            "!=" => (Self::Unequal, 3),
            "<" => (Self::Less, 4),
            "<=" => (Self::LessOrEqual, 4),
            ">" => (Self::Greater, 4),
            ">=" => (Self::GreaterOrEqual, 4),
            "+" => (Self::Plus, 5),
            "-" => (Self::Minus, 5),
            "*" => (Self::Times, 6),
            "/" => (Self::Divided, 6),
            "%" => (Self::Remainder, 6),
            _ => return None,
        })
    }
}

impl Rule {
    /// English, and every language with one form for one and another for
    /// the rest.
    pub fn english() -> Self {
        Self::Both(Box::new(Self::N), Op::Unequal, Box::new(Self::Number(1)))
    }

    /// Reads the `plural=` part of a `Plural-Forms` header.
    pub fn parse(header: &str) -> Option<Self> {
        let rule = header
            .split(';')
            .find_map(|it| it.trim().strip_prefix("plural="))?;
        let tokens = tokens(rule)?;
        let mut parser = Parser { tokens, at: 0 };
        let rule = parser.choice()?;
        (parser.at == parser.tokens.len()).then_some(rule)
    }

    /// Which of the forms goes with `n`.
    pub fn form(&self, n: u64) -> usize {
        usize::try_from(self.value(n)).unwrap_or(0)
    }

    fn value(&self, n: u64) -> u64 {
        match self {
            Self::N => n,
            Self::Number(number) => *number,
            Self::Not(rule) => u64::from(rule.value(n) == 0),
            Self::Choice(test, yes, no) => {
                if test.value(n) == 0 {
                    no.value(n)
                } else {
                    yes.value(n)
                }
            }
            Self::Both(one, op, other) => {
                let (a, b) = (one.value(n), other.value(n));
                match op {
                    Op::Or => u64::from(a != 0 || b != 0),
                    Op::And => u64::from(a != 0 && b != 0),
                    Op::Equal => u64::from(a == b),
                    Op::Unequal => u64::from(a != b),
                    Op::Less => u64::from(a < b),
                    Op::LessOrEqual => u64::from(a <= b),
                    Op::Greater => u64::from(a > b),
                    Op::GreaterOrEqual => u64::from(a >= b),
                    Op::Plus => a.wrapping_add(b),
                    Op::Minus => a.wrapping_sub(b),
                    Op::Times => a.wrapping_mul(b),
                    Op::Divided => a.checked_div(b).unwrap_or(0),
                    Op::Remainder => a.checked_rem(b).unwrap_or(0),
                }
            }
        }
    }
}

fn tokens(text: &str) -> Option<Vec<String>> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(char) = chars.next() {
        match char {
            ' ' | '\t' => {}
            '0'..='9' => {
                let mut number = char.to_string();
                while let Some(digit) = chars.next_if(char::is_ascii_digit) {
                    number.push(digit);
                }
                tokens.push(number);
            }
            'n' | '?' | ':' | '(' | ')' | '+' | '-' | '*' | '/' | '%' => {
                tokens.push(char.to_string());
            }
            '|' | '&' => {
                chars.next_if_eq(&char)?;
                tokens.push(format!("{char}{char}"));
            }
            '=' | '!' | '<' | '>' => {
                if chars.next_if_eq(&'=').is_some() {
                    tokens.push(format!("{char}="));
                } else if char == '=' {
                    return None;
                } else {
                    tokens.push(char.to_string());
                }
            }
            _ => return None,
        }
    }
    Some(tokens)
}

struct Parser {
    tokens: Vec<String>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&str> {
        self.tokens.get(self.at).map(String::as_str)
    }

    fn take(&mut self, token: &str) -> Option<()> {
        (self.peek()? == token).then(|| self.at += 1)
    }

    fn choice(&mut self) -> Option<Rule> {
        let test = self.both(1)?;
        if self.take("?").is_none() {
            return Some(test);
        }
        let yes = self.choice()?;
        self.take(":")?;
        let no = self.choice()?;
        Some(Rule::Choice(Box::new(test), Box::new(yes), Box::new(no)))
    }

    fn both(&mut self, least: u8) -> Option<Rule> {
        let mut rule = self.single()?;
        while let Some((op, strength)) = self.peek().and_then(Op::strength) {
            if strength < least {
                break;
            }
            self.at += 1;
            let other = self.both(strength + 1)?;
            rule = Rule::Both(Box::new(rule), op, Box::new(other));
        }
        Some(rule)
    }

    fn single(&mut self) -> Option<Rule> {
        let token = self.peek()?.to_owned();
        self.at += 1;
        match token.as_str() {
            "n" => Some(Rule::N),
            "!" => Some(Rule::Not(Box::new(self.single()?))),
            "(" => {
                let rule = self.choice()?;
                self.take(")")?;
                Some(rule)
            }
            number => number.parse().ok().map(Rule::Number),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forms(header: &str, numbers: &[u64]) -> Vec<usize> {
        let rule = Rule::parse(header).unwrap();
        numbers.iter().map(|it| rule.form(*it)).collect()
    }

    #[test]
    fn rules_of_languages_are_followed() {
        assert_eq!(forms("nplurals=2; plural=(n != 1);", &[0, 1, 2]), [1, 0, 1]);
        assert_eq!(forms("nplurals=2; plural=(n > 1);", &[0, 1, 2]), [0, 0, 1]);
        assert_eq!(forms("nplurals=1; plural=0;", &[0, 1, 5]), [0, 0, 0]);
        let polish = "nplurals=3; plural=(n==1 ? 0 : n%10>=2 && n%10<=4 && \
                      (n%100<10 || n%100>=20) ? 1 : 2);";
        assert_eq!(forms(polish, &[1, 2, 5, 12, 22, 25]), [0, 1, 2, 2, 1, 2]);
        assert_eq!(Rule::parse("plural=n ="), None);
        assert_eq!(Rule::parse("plural=(n"), None);
        assert_eq!(Rule::parse("nplurals=2"), None);
    }
}
