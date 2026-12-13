//! The formula engine: an expression over decimals, and nothing else.
//!
//! ADR 0020 is the decision; this is the whole of it. A formula is text a
//! workspace writes — a unit conversion today, a method's calculation in
//! phase 3 — and this file reads it, says which names it needs, and works it
//! out over `rust_decimal`, exactly until the decimal runs out of digits.
//!
//! **What it can reach is nothing.** It takes a map from name to decimal and
//! answers a decimal. No database, no clock, no randomness, no input or output,
//! no `async`: `an_expression_cannot_loop_recurse_or_reach_outside_itself`
//! scans this file for anything that could. The previous system's evaluator
//! bound every variable as a float, crashed the process on deep nesting, and
//! answered division by zero and a missing variable with the same generic
//! error; each of those is a named refusal here.
//!
//! **The grammar is closed and may only grow.** Numbers, ASCII names, `+ - * /`,
//! unary minus, brackets, and calls of `BALANCE`, `DEBIT` and `CREDIT`. A
//! formula stored today means the same in every later build; a new function
//! may be added, an existing construct never changes meaning. A call is not
//! worked out here: the caller substitutes a decimal for each one first
//! (ADR 0020, ADR 0050). The engine still reaches nothing.
//!
//! ```text
//! sum     := product (("+" | "-") product)*
//! product := unary (("*" | "/") unary)*
//! unary   := "-" unary | atom
//! atom    := number | call | name | "(" sum ")"
//! call    := ("BALANCE" | "DEBIT" | "CREDIT") "(" arg ("," arg) ("," arg) ")"
//! arg     := number | name | string
//! number  := digits, with at most one point
//! name    := [A-Za-z_][A-Za-z0-9_]*
//! string  := '"' characters '"'
//! ```
//!
//! **The one rounding it does is the decimal's own**, and ADR 0020 names it:
//! each operation is exact when its result fits in the decimal — at most 28
//! decimal places, and at most 79228162514264337593543950335 as a whole number
//! once the point is taken out, which is about 29 significant digits — and when
//! it does not the last kept place is rounded half to even. A result the
//! decimal could only hold as zero is refused rather than rounded to zero.
//! Anything shorter is the caller's, by a named `Rounding`, once, at the end.

use std::collections::{BTreeMap, BTreeSet};

use rust_decimal::Decimal;

use crate::error::{AppError, Result};

/// The longest formula, in characters — what a person counts, and what the
/// refusal says. Counted before anything else is read, so a letter outside the
/// grammar in a short enough text is refused where it stands, by position.
pub const MAX_LENGTH: usize = 500;
/// How deep brackets and unary minus may nest. Deeper was how the previous
/// system's evaluator overflowed its stack and took the process with it.
pub const MAX_DEPTH: usize = 32;

/// A formula, read and checked, ready to be worked out any number of times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expression {
    root: Node,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    Number(Decimal),
    Name(String),
    Negate(Box<Node>),
    Binary(Op, Box<Node>, Box<Node>),
    Call(Call),
}

/// One function call, as written. The engine does not run it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Call {
    pub name: String,
    pub args: Vec<String>,
}

/// `BALANCE`, `DEBIT` and `CREDIT`. Any other name followed by a bracket is
/// still `formula.unknown_function`, which is what a stored formula that
/// never parsed already met.
const ACCOUNT_FUNCTIONS: [&str; 3] = ["BALANCE", "DEBIT", "CREDIT"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Add,
    Subtract,
    Multiply,
    Divide,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Number(String),
    Name(String),
    Plus,
    Minus,
    Star,
    Slash,
    Open,
    Close,
    Comma,
    String(String),
}

impl Expression {
    /// Read a formula. Every way it can be wrong is a named refusal, and where
    /// the text is wrong the refusal says at which character, counted from 1.
    pub fn parse(text: &str) -> Result<Self> {
        // At most `MAX_LENGTH + 1` characters are looked at, so a very long
        // text costs no more than a long enough one.
        if text.chars().nth(MAX_LENGTH).is_some() {
            return Err(AppError::new("formula.too_long").with("max", MAX_LENGTH));
        }
        if text.trim().is_empty() {
            return Err(AppError::new("formula.empty"));
        }
        let tokens = tokens(text)?;
        let mut reader = Reader {
            tokens: &tokens,
            at: 0,
            depth: 0,
            // One past the last character that is not a space: where a text
            // that stopped too soon is wrong. Not one past the last token's
            // start, which pointed into the middle of `(m_wet - m_tare`.
            end: text.trim_end().chars().count() + 1,
        };
        let root = reader.sum()?;
        if let Some((_, position)) = reader.tokens.get(reader.at) {
            return Err(AppError::new("formula.syntax").with("at", position));
        }
        Ok(Self { root })
    }

    /// Every name the formula uses, sorted, each once — known before anything
    /// is worked out, so a caller can ask for exactly these. An argument of a
    /// call is not a name: it is text the caller reads.
    pub fn variables(&self) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        collect(&self.root, &mut names);
        names
    }

    /// Every call, in the order it is written. The same call twice is here
    /// twice; a caller may answer it once.
    pub fn calls(&self) -> Vec<Call> {
        let mut found = vec![];
        gather(&self.root, &mut found);
        found
    }

    /// Replace each call with the decimal its caller already resolved. A call
    /// with no answer is `formula.call_open`. What remains is numbers, names
    /// and arithmetic, which [`evaluate`](Self::evaluate) works out.
    pub fn substitute(&self, answers: &BTreeMap<Call, Decimal>) -> Result<Self> {
        Ok(Self {
            root: replaced(&self.root, answers)?,
        })
    }

    /// Work the formula out. A name with no value is refused before any
    /// arithmetic runs, so a missing input is never mistaken for a zero or
    /// hidden behind a division by one. A call that was not substituted is
    /// `formula.call_open`: this function does not ask anyone for it.
    pub fn evaluate(&self, values: &BTreeMap<String, Decimal>) -> Result<Decimal> {
        if let Some(missing) = self
            .variables()
            .into_iter()
            .find(|name| !values.contains_key(name))
        {
            return Err(AppError::new("formula.missing_variable").with("name", missing));
        }
        Ok(walk(&self.root, values)?.normalize())
    }
}

fn collect(node: &Node, names: &mut BTreeSet<String>) {
    match node {
        Node::Number(_) | Node::Call(_) => {}
        Node::Name(name) => {
            names.insert(name.clone());
        }
        Node::Negate(inner) => collect(inner, names),
        Node::Binary(_, left, right) => {
            collect(left, names);
            collect(right, names);
        }
    }
}

fn gather(node: &Node, found: &mut Vec<Call>) {
    match node {
        Node::Number(_) | Node::Name(_) => {}
        Node::Call(call) => found.push(call.clone()),
        Node::Negate(inner) => gather(inner, found),
        Node::Binary(_, left, right) => {
            gather(left, found);
            gather(right, found);
        }
    }
}

fn replaced(node: &Node, answers: &BTreeMap<Call, Decimal>) -> Result<Node> {
    match node {
        Node::Number(_) | Node::Name(_) => Ok(node.clone()),
        Node::Call(call) => {
            let number = answers.get(call).copied().ok_or_else(|| {
                AppError::new("formula.call_open").with("name", call.name.clone())
            })?;
            Ok(Node::Number(number))
        }
        Node::Negate(inner) => Ok(Node::Negate(Box::new(replaced(inner, answers)?))),
        Node::Binary(op, left, right) => Ok(Node::Binary(
            *op,
            Box::new(replaced(left, answers)?),
            Box::new(replaced(right, answers)?),
        )),
    }
}

fn walk(node: &Node, values: &BTreeMap<String, Decimal>) -> Result<Decimal> {
    match node {
        Node::Number(number) => Ok(*number),
        Node::Name(name) => values
            .get(name)
            .copied()
            .ok_or_else(|| AppError::new("formula.missing_variable").with("name", name)),
        Node::Negate(inner) => subtract(Decimal::ZERO, walk(inner, values)?),
        Node::Call(call) => Err(AppError::new("formula.call_open").with("name", call.name.clone())),
        Node::Binary(op, left, right) => {
            let (a, b) = (walk(left, values)?, walk(right, values)?);
            match op {
                Op::Add => add(a, b),
                Op::Subtract => subtract(a, b),
                Op::Multiply => multiply(a, b),
                Op::Divide => divide(a, b),
            }
        }
    }
}

/// `a + b`, or `formula.overflow`.
pub fn add(a: Decimal, b: Decimal) -> Result<Decimal> {
    a.checked_add(b)
        .ok_or_else(|| AppError::new("formula.overflow"))
}

/// `a - b`, or `formula.overflow`.
pub fn subtract(a: Decimal, b: Decimal) -> Result<Decimal> {
    a.checked_sub(b)
        .ok_or_else(|| AppError::new("formula.overflow"))
}

/// `a * b`, or `formula.overflow`; and `formula.too_small` when two numbers
/// that are not zero multiply to a result the decimal can only hold as zero —
/// which the library would otherwise return quietly.
pub fn multiply(a: Decimal, b: Decimal) -> Result<Decimal> {
    let product = a
        .checked_mul(b)
        .ok_or_else(|| AppError::new("formula.overflow"))?;
    if product.is_zero() && !a.is_zero() && !b.is_zero() {
        return Err(AppError::new("formula.too_small"));
    }
    Ok(product)
}

/// `a / b`. A zero divisor is `formula.division_by_zero`, asked first, because
/// the library answers `None` for zero and for overflow alike; then as
/// `multiply`.
pub fn divide(a: Decimal, b: Decimal) -> Result<Decimal> {
    if b.is_zero() {
        return Err(AppError::new("formula.division_by_zero"));
    }
    let quotient = a
        .checked_div(b)
        .ok_or_else(|| AppError::new("formula.overflow"))?;
    if quotient.is_zero() && !a.is_zero() {
        return Err(AppError::new("formula.too_small"));
    }
    Ok(quotient)
}

/// The text as tokens, each with the character it starts at, counted from 1.
fn tokens(text: &str) -> Result<Vec<(Token, usize)>> {
    let characters: Vec<char> = text.chars().collect();
    let mut found = vec![];
    let mut i = 0;
    while i < characters.len() {
        let c = characters[i];
        let at = i + 1;
        match c {
            ' ' | '\t' | '\n' | '\r' => i += 1,
            '+' => {
                found.push((Token::Plus, at));
                i += 1;
            }
            '-' => {
                found.push((Token::Minus, at));
                i += 1;
            }
            '*' => {
                found.push((Token::Star, at));
                i += 1;
            }
            '/' => {
                found.push((Token::Slash, at));
                i += 1;
            }
            '(' => {
                found.push((Token::Open, at));
                i += 1;
            }
            ')' => {
                found.push((Token::Close, at));
                i += 1;
            }
            ',' => {
                found.push((Token::Comma, at));
                i += 1;
            }
            '"' => {
                let mut end = i + 1;
                while end < characters.len()
                    && characters[end] != '"'
                    && characters[end] != '\n'
                    && characters[end] != '\r'
                {
                    end += 1;
                }
                if characters.get(end) != Some(&'"') {
                    return Err(AppError::new("formula.syntax").with("at", at));
                }
                let text: String = characters[i + 1..end].iter().collect();
                found.push((Token::String(text), at));
                i = end + 1;
            }
            '0'..='9' | '.' => {
                let start = i;
                let mut points = 0;
                while i < characters.len()
                    && (characters[i].is_ascii_digit() || characters[i] == '.')
                {
                    if characters[i] == '.' {
                        points += 1;
                    }
                    i += 1;
                }
                let number: String = characters[start..i].iter().collect();
                // `1.2.3`, a lone point, and `1e3` — a letter straight after
                // digits — are not numbers.
                let followed_by_a_letter = characters
                    .get(i)
                    .is_some_and(|next| next.is_ascii_alphabetic() || *next == '_');
                if points > 1 || number == "." || followed_by_a_letter {
                    return Err(AppError::new("formula.syntax").with("at", at));
                }
                found.push((Token::Number(number), at));
            }
            'A'..='Z' | 'a'..='z' | '_' => {
                let start = i;
                while i < characters.len()
                    && (characters[i].is_ascii_alphanumeric() || characters[i] == '_')
                {
                    i += 1;
                }
                found.push((Token::Name(characters[start..i].iter().collect()), at));
            }
            // Anything else — `=`, `;`, `.` after a name, `:`, `[`, `^`, a
            // letter outside ASCII — is not in the grammar. A comma and a
            // quote are tokens; they are only legal inside a call.
            _ => return Err(AppError::new("formula.syntax").with("at", at)),
        }
    }
    Ok(found)
}

struct Reader<'a> {
    tokens: &'a [(Token, usize)],
    at: usize,
    depth: usize,
    end: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at).map(|(token, _)| token)
    }

    /// Where the reader is, for a refusal: the next token's character, or one
    /// past the end when the text stopped too soon.
    fn position(&self) -> usize {
        self.tokens.get(self.at).map_or(self.end, |(_, at)| *at)
    }

    fn deeper(&mut self) -> Result<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(AppError::new("formula.too_deep").with("max", MAX_DEPTH));
        }
        Ok(())
    }

    fn sum(&mut self) -> Result<Node> {
        let mut left = self.product()?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => Op::Add,
                Some(Token::Minus) => Op::Subtract,
                _ => return Ok(left),
            };
            self.at += 1;
            let right = self.product()?;
            left = Node::Binary(op, Box::new(left), Box::new(right));
        }
    }

    fn product(&mut self) -> Result<Node> {
        let mut left = self.unary()?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => Op::Multiply,
                Some(Token::Slash) => Op::Divide,
                _ => return Ok(left),
            };
            self.at += 1;
            let right = self.unary()?;
            left = Node::Binary(op, Box::new(left), Box::new(right));
        }
    }

    fn unary(&mut self) -> Result<Node> {
        if self.peek() == Some(&Token::Minus) {
            self.at += 1;
            self.deeper()?;
            let inner = self.unary()?;
            self.depth -= 1;
            return Ok(Node::Negate(Box::new(inner)));
        }
        self.atom()
    }

    fn atom(&mut self) -> Result<Node> {
        let at = self.position();
        match self.tokens.get(self.at).map(|(token, _)| token.clone()) {
            Some(Token::Number(text)) => {
                self.at += 1;
                // Exactly as written, never rounded: more places than the
                // decimal holds, or a number larger than it, is refused.
                Decimal::from_str_exact(&text)
                    .map(Node::Number)
                    .map_err(|_| AppError::new("formula.number_invalid").with("text", text))
            }
            Some(Token::Name(name)) => {
                self.at += 1;
                if self.peek() == Some(&Token::Open) {
                    if !ACCOUNT_FUNCTIONS.contains(&name.as_str()) {
                        // Still not a function. The grammar grows by naming
                        // one, and until then a call is named as what it is.
                        return Err(AppError::new("formula.unknown_function").with("name", name));
                    }
                    return self.call(name);
                }
                Ok(Node::Name(name))
            }
            Some(Token::Open) => {
                self.at += 1;
                self.deeper()?;
                let inner = self.sum()?;
                if self.peek() != Some(&Token::Close) {
                    return Err(AppError::new("formula.syntax").with("at", self.position()));
                }
                self.at += 1;
                self.depth -= 1;
                Ok(inner)
            }
            _ => Err(AppError::new("formula.syntax").with("at", at)),
        }
    }

    /// A known function and its three arguments. Depth counts the call the
    /// way a bracket counts, so a call cannot be a way past the cap.
    fn call(&mut self, name: String) -> Result<Node> {
        self.at += 1;
        self.deeper()?;
        let mut args = vec![];
        if self.peek() != Some(&Token::Close) {
            loop {
                args.push(self.literal()?);
                if self.peek() == Some(&Token::Comma) {
                    self.at += 1;
                    continue;
                }
                break;
            }
        }
        if self.peek() != Some(&Token::Close) {
            return Err(AppError::new("formula.syntax").with("at", self.position()));
        }
        self.at += 1;
        self.depth -= 1;
        if args.len() != 3 {
            return Err(AppError::new("formula.bad_call").with("name", name));
        }
        Ok(Node::Call(Call { name, args }))
    }

    /// An argument is text: a number as written, a name, or a quoted string.
    /// It is not an expression, so `2026-01-01` is not a date and not a sum.
    fn literal(&mut self) -> Result<String> {
        let at = self.position();
        match self.tokens.get(self.at).map(|(token, _)| token.clone()) {
            Some(Token::Number(text) | Token::Name(text) | Token::String(text)) => {
                self.at += 1;
                if self.peek() == Some(&Token::Open) {
                    return Err(AppError::new("formula.syntax").with("at", at));
                }
                Ok(text)
            }
            _ => Err(AppError::new("formula.syntax").with("at", at)),
        }
    }
}
