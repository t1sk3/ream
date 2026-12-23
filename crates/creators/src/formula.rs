//! Formulas of one variable `x`, such as `2x^2 + sin(x)`, as people type
//! them, written for pgfplots and for Typst. pgfplots takes angles in
//! degrees and Typst has no `^`, so the two differ more than they look.

use anyhow::{Result, bail};

#[derive(Clone, Debug, PartialEq)]
enum Term {
    Number(f64),
    X,
    Pi,
    E,
    Negative(Box<Term>),
    Sum(Box<Term>, Box<Term>),
    Difference(Box<Term>, Box<Term>),
    Product(Box<Term>, Box<Term>),
    Quotient(Box<Term>, Box<Term>),
    Power(Box<Term>, Box<Term>),
    Call(Function, Box<Term>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Function {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Exp,
    Ln,
    Log,
    Sqrt,
    Abs,
}

const FUNCTIONS: [(&str, Function); 11] = [
    ("sin", Function::Sin),
    ("cos", Function::Cos),
    ("tan", Function::Tan),
    ("asin", Function::Asin),
    ("acos", Function::Acos),
    ("atan", Function::Atan),
    ("exp", Function::Exp),
    ("ln", Function::Ln),
    ("log", Function::Log),
    ("sqrt", Function::Sqrt),
    ("abs", Function::Abs),
];

/// A formula, read.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula(Term);

impl Formula {
    /// Reads `text`, or says in a sentence what is wrong with it.
    pub fn parse(text: &str) -> Result<Self> {
        let tokens = tokens(text)?;
        if tokens.is_empty() {
            bail!(tr!("The formula is empty"));
        }
        let mut reader = Reader { tokens, at: 0 };
        let term = reader.sum()?;
        if let Some(token) = reader.tokens.get(reader.at) {
            bail!(tr!(
                "The formula has {sign} where it should end or go on with a sign such as +",
                sign = token.to_string()
            ));
        }
        Ok(Self(term))
    }

    /// For pgfplots, as in `\addplot {...}`.
    pub fn pgfplots(&self) -> String {
        pgfplots(&self.0)
    }

    /// A Typst expression in `x`, as in `x => ...`.
    pub fn typst(&self) -> String {
        typst(&self.0)
    }

    /// The value at `x`, for the preview in the window; not a number
    /// where it has none.
    pub fn at(&self, x: f64) -> f64 {
        value(&self.0, x)
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    Sign(char),
}

impl std::fmt::Display for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Token::Number(it) => write!(f, "{it}"),
            Token::Name(it) => write!(f, "“{it}”"),
            Token::Sign(it) => write!(f, "“{it}”"),
        }
    }
}

fn tokens(text: &str) -> Result<Vec<Token>> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        let c = chars[at];
        if c.is_whitespace() {
            at += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let start = at;
            while at < chars.len() && (chars[at].is_ascii_digit() || chars[at] == '.') {
                at += 1;
            }
            // 1e-3, but not 2e as in 2 times e.
            if at + 1 < chars.len()
                && chars[at] == 'e'
                && (chars[at + 1].is_ascii_digit()
                    || (chars[at + 1] == '-'
                        && chars.get(at + 2).is_some_and(char::is_ascii_digit)))
            {
                at += 2;
                while at < chars.len() && chars[at].is_ascii_digit() {
                    at += 1;
                }
            }
            let number: String = chars[start..at].iter().collect();
            let Ok(number) = number.parse() else {
                bail!(tr!("{number} is not a number", number = number));
            };
            tokens.push(Token::Number(number));
        } else if c.is_alphabetic() {
            let start = at;
            while at < chars.len() && chars[at].is_alphanumeric() {
                at += 1;
            }
            tokens.push(Token::Name(chars[start..at].iter().collect()));
        } else if "+-*/^()".contains(c) {
            tokens.push(Token::Sign(c));
            at += 1;
        } else if c == '·' || c == '×' {
            tokens.push(Token::Sign('*'));
            at += 1;
        } else if c == '−' {
            tokens.push(Token::Sign('-'));
            at += 1;
        } else {
            bail!(tr!("A formula cannot have “{sign}”", sign = c.to_string()));
        }
    }
    Ok(tokens)
}

struct Reader {
    tokens: Vec<Token>,
    at: usize,
}

impl Reader {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn is_sign(&self, sign: char) -> bool {
        self.peek() == Some(&Token::Sign(sign))
    }

    fn sum(&mut self) -> Result<Term> {
        let mut term = self.product()?;
        loop {
            if self.is_sign('+') {
                self.at += 1;
                term = Term::Sum(term.into(), self.product()?.into());
            } else if self.is_sign('-') {
                self.at += 1;
                term = Term::Difference(term.into(), self.product()?.into());
            } else {
                return Ok(term);
            }
        }
    }

    fn product(&mut self) -> Result<Term> {
        let mut term = self.negative()?;
        loop {
            if self.is_sign('*') {
                self.at += 1;
                term = Term::Product(term.into(), self.negative()?.into());
            } else if self.is_sign('/') {
                self.at += 1;
                term = Term::Quotient(term.into(), self.negative()?.into());
            } else if matches!(self.peek(), Some(Token::Name(_) | Token::Number(_)))
                || self.is_sign('(')
            {
                // Written next to each other, as in 2x or 3(x + 1).
                term = Term::Product(term.into(), self.power()?.into());
            } else {
                return Ok(term);
            }
        }
    }

    fn negative(&mut self) -> Result<Term> {
        if self.is_sign('-') {
            self.at += 1;
            return Ok(Term::Negative(self.negative()?.into()));
        }
        if self.is_sign('+') {
            self.at += 1;
        }
        self.power()
    }

    fn power(&mut self) -> Result<Term> {
        let base = self.atom()?;
        if self.is_sign('^') {
            self.at += 1;
            // To the right first, as 2^3^2 is 2^9; -x^2 is -(x^2).
            let exponent = self.negative()?;
            return Ok(Term::Power(base.into(), exponent.into()));
        }
        Ok(base)
    }

    fn atom(&mut self) -> Result<Term> {
        let Some(token) = self.peek().cloned() else {
            bail!(tr!("The formula ends too early"));
        };
        self.at += 1;
        match token {
            Token::Number(it) => Ok(Term::Number(it)),
            Token::Sign('(') => {
                let term = self.sum()?;
                if !self.is_sign(')') {
                    bail!(tr!("A bracket is not closed"));
                }
                self.at += 1;
                Ok(term)
            }
            Token::Name(name) => {
                let lower = name.to_lowercase();
                match lower.as_str() {
                    "x" => return Ok(Term::X),
                    "pi" | "π" => return Ok(Term::Pi),
                    "e" => return Ok(Term::E),
                    _ => {}
                }
                let Some((_, function)) = FUNCTIONS.iter().find(|it| it.0 == lower) else {
                    bail!(tr!(
                        "The formula knows x, pi, e and functions such as sin and sqrt, not {name}",
                        name = name
                    ));
                };
                if !self.is_sign('(') {
                    bail!(tr!("{name} needs brackets, as in {name}(x)", name = lower));
                }
                let argument = self.atom()?;
                Ok(Term::Call(*function, argument.into()))
            }
            Token::Sign(sign) => bail!(tr!(
                "The formula has “{sign}” where a number or x should be",
                sign = sign.to_string()
            )),
        }
    }
}

fn number(it: f64) -> String {
    let text = format!("{it}");
    // Typst and pgfplots both read 1e-7, but not 1e-7 written by Rust as
    // 0.0000001 always; this keeps it short either way.
    if text.len() > 12 {
        format!("{it:e}")
    } else {
        text
    }
}

fn pgfplots(term: &Term) -> String {
    let both = |a: &Term, sign: &str, b: &Term| format!("({}{sign}{})", pgfplots(a), pgfplots(b));
    match term {
        Term::Number(it) => number(*it),
        Term::X => "x".into(),
        Term::Pi => "pi".into(),
        Term::E => "e".into(),
        Term::Negative(it) => format!("(-{})", pgfplots(it)),
        Term::Sum(a, b) => both(a, " + ", b),
        Term::Difference(a, b) => both(a, " - ", b),
        Term::Product(a, b) => both(a, "*", b),
        Term::Quotient(a, b) => both(a, "/", b),
        Term::Power(a, b) => both(a, "^", b),
        Term::Call(function, it) => {
            let it = pgfplots(it);
            // pgfplots works in degrees.
            match function {
                Function::Sin => format!("sin(deg({it}))"),
                Function::Cos => format!("cos(deg({it}))"),
                Function::Tan => format!("tan(deg({it}))"),
                Function::Asin => format!("rad(asin({it}))"),
                Function::Acos => format!("rad(acos({it}))"),
                Function::Atan => format!("rad(atan({it}))"),
                Function::Exp => format!("exp({it})"),
                Function::Ln => format!("ln({it})"),
                Function::Log => format!("log10({it})"),
                Function::Sqrt => format!("sqrt({it})"),
                Function::Abs => format!("abs({it})"),
            }
        }
    }
}

fn typst(term: &Term) -> String {
    let both = |a: &Term, sign: &str, b: &Term| format!("({}{sign}{})", typst(a), typst(b));
    match term {
        // A float, so that 1/2 is never cut to a whole number.
        Term::Number(it) if it.fract() == 0.0 && it.abs() < 1e15 => format!("{it:.1}"),
        Term::Number(it) => number(*it),
        Term::X => "x".into(),
        Term::Pi => "calc.pi".into(),
        Term::E => "calc.e".into(),
        Term::Negative(it) => format!("(-{})", typst(it)),
        Term::Sum(a, b) => both(a, " + ", b),
        Term::Difference(a, b) => both(a, " - ", b),
        Term::Product(a, b) => both(a, " * ", b),
        Term::Quotient(a, b) => both(a, " / ", b),
        Term::Power(a, b) => format!("calc.pow({}, {})", typst(a), typst(b)),
        Term::Call(function, it) => {
            let it = typst(it);
            let name = match function {
                Function::Sin => "sin",
                Function::Cos => "cos",
                Function::Tan => "tan",
                Function::Asin => "asin",
                Function::Acos => "acos",
                Function::Atan => "atan",
                Function::Exp => "exp",
                Function::Ln => "ln",
                Function::Log => "log",
                Function::Sqrt => "sqrt",
                Function::Abs => "abs",
            };
            match function {
                // Typst gives these as angles.
                Function::Asin | Function::Acos | Function::Atan => {
                    format!("calc.{name}({it}).rad()")
                }
                _ => format!("calc.{name}({it})"),
            }
        }
    }
}

fn value(term: &Term, x: f64) -> f64 {
    match term {
        Term::Number(it) => *it,
        Term::X => x,
        Term::Pi => std::f64::consts::PI,
        Term::E => std::f64::consts::E,
        Term::Negative(it) => -value(it, x),
        Term::Sum(a, b) => value(a, x) + value(b, x),
        Term::Difference(a, b) => value(a, x) - value(b, x),
        Term::Product(a, b) => value(a, x) * value(b, x),
        Term::Quotient(a, b) => value(a, x) / value(b, x),
        Term::Power(a, b) => value(a, x).powf(value(b, x)),
        Term::Call(function, it) => {
            let it = value(it, x);
            match function {
                Function::Sin => it.sin(),
                Function::Cos => it.cos(),
                Function::Tan => it.tan(),
                Function::Asin => it.asin(),
                Function::Acos => it.acos(),
                Function::Atan => it.atan(),
                Function::Exp => it.exp(),
                Function::Ln => it.ln(),
                Function::Log => it.log10(),
                Function::Sqrt => it.sqrt(),
                Function::Abs => it.abs(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_formulas_as_people_type_them() {
        let it = Formula::parse("2x^2 + sin(x)").unwrap();
        assert_eq!(it.pgfplots(), "((2*(x^2)) + sin(deg(x)))");
        assert_eq!(it.typst(), "((2.0 * calc.pow(x, 2.0)) + calc.sin(x))");
        assert!((it.at(1.0) - (2.0 + 1f64.sin())).abs() < 1e-12);

        assert_eq!(Formula::parse("-x^2").unwrap().at(3.0), -9.0);
        assert_eq!(Formula::parse("2^3^2").unwrap().at(0.0), 512.0);
        assert_eq!(Formula::parse("1/2x").unwrap().at(4.0), 2.0);
        assert_eq!(Formula::parse("3(x + 1)").unwrap().at(1.0), 6.0);
        assert_eq!(
            Formula::parse("2 · π").unwrap().at(0.0),
            2.0 * std::f64::consts::PI
        );
        assert_eq!(Formula::parse("1e-3 x").unwrap().at(1000.0), 1.0);
        assert_eq!(
            Formula::parse("2e").unwrap().at(0.0),
            2.0 * std::f64::consts::E
        );
        assert_eq!(Formula::parse("log(100)").unwrap().at(0.0), 2.0);
        assert!(
            Formula::parse("atan(1)")
                .unwrap()
                .typst()
                .ends_with(".rad()")
        );
    }

    #[test]
    fn says_what_is_wrong() {
        for wrong in ["", "x +", "(x", "y", "sin x", "x $ 2", "x)"] {
            assert!(Formula::parse(wrong).is_err(), "{wrong}");
        }
    }
}
