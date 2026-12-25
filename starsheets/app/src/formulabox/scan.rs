//! Reads a formula while it is typed: which function the caret is in and which of its parts, and
//! a function's signature as a list of parts. Reads forwards, so an open quote, a bracket
//! without a name or a bracket in a sheet's name don't hide the function (card 642).

/// The function call the caret is in.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Call {
    pub name: String,
    /// Which of its arguments, counted from 0.
    pub arg: usize,
    /// Nothing has been typed in the call yet: `=SUM(`.
    pub empty: bool,
}

/// What stands before the caret.
#[derive(Debug, PartialEq, Eq, Clone, Default)]
pub struct Place {
    /// The innermost call with a name.
    pub call: Option<Call>,
    /// The caret is straight after an opening bracket or a separator: a new part begins.
    pub fresh: bool,
}

/// One open bracket.
struct Open {
    name: Option<String>,
    arg: usize,
    empty: bool,
}

/// Walks `text`, telling `each` every character outside quotes, sheet names and `[…]`.
/// Returns whether the text ended inside one of those.
fn walk(text: &str, mut each: impl FnMut(usize, char)) -> bool {
    let mut quote = None;
    let mut square = 0u32;
    for (i, c) in text.char_indices() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
            }
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                each(i, c);
            }
            None if c == '[' => {
                square += 1;
                each(i, c);
            }
            None if c == ']' => square = square.saturating_sub(1),
            None if square > 0 => {}
            None => each(i, c),
        }
    }
    quote.is_some() || square > 0
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '.' || c == '_'
}

/// Where the caret is, from the text `before` it (with or without the `=`).
pub fn place(before: &str, separator: char) -> Place {
    let mut open: Vec<Open> = Vec::new();
    let mut fresh = false;
    let inside = walk(before, |i, c| {
        if c.is_whitespace() {
            return;
        }
        if c != ')'
            && let Some(o) = open.last_mut()
        {
            o.empty = false;
        }
        fresh = false;
        match c {
            '(' | '{' => {
                let head = before.get(..i).unwrap_or("");
                let start = head.trim_end_matches(is_name).len();
                let name = head.get(start..).unwrap_or("");
                let name = (c == '(' && !name.is_empty()).then(|| name.to_ascii_uppercase());
                open.push(Open { name, arg: 0, empty: true });
                fresh = true;
            }
            ')' | '}' => {
                open.pop();
            }
            c if c == separator => {
                if let Some(o) = open.last_mut() {
                    o.arg += 1;
                }
                fresh = true;
            }
            _ => {}
        }
    });
    let call = open.into_iter().rev().find_map(|o| Some(Call { name: o.name?, arg: o.arg, empty: o.empty }));
    Place { call, fresh: fresh && !inside }
}

/// Whether `part` of a formula can be read by itself: its brackets match and no separator stands
/// outside them ("A1, 2" is two parts of something).
pub fn stands_alone(part: &str, separator: char) -> bool {
    let mut depth = 0i32;
    let mut alone = true;
    walk(part, |_, c| match c {
        '(' | '{' => depth += 1,
        ')' | '}' => {
            depth -= 1;
            alone &= depth >= 0;
        }
        c if c == separator && depth <= 0 => alone = false,
        _ => {}
    });
    alone
}

/// What an unfinished formula still needs at its end: the closing quote and brackets. `None` when
/// a sheet's name is still open or a bracket closes that was never opened.
pub fn closers(text: &str) -> Option<String> {
    let mut stack = Vec::new();
    let mut last_quote = None;
    let mut fine = true;
    let inside = walk(text, |_, c| {
        last_quote = matches!(c, '"' | '\'' | '[').then_some(c);
        match c {
            '(' => stack.push(')'),
            '{' => stack.push('}'),
            ')' | '}' => fine &= stack.pop() == Some(c),
            _ => {}
        }
    });
    let mut end = String::new();
    if inside {
        if last_quote != Some('"') {
            return None;
        }
        end.push('"');
    }
    end.extend(stack.into_iter().rev());
    fine.then_some(end)
}

/// One part of a signature: `number1`, `[number2]` or `...`.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Token {
    /// As it stands in the signature, with its square brackets.
    pub shown: String,
    pub name: String,
    pub optional: bool,
    pub dots: bool,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Signature {
    pub name: String,
    pub tokens: Vec<Token>,
}

impl Signature {
    /// `SUM(number1, [number2], ...)`. A bracket may go round two parts
    /// (`[criteria_range2, criteria2]`), and the dots may be one character.
    pub fn parse(text: &str) -> Option<Signature> {
        let (name, rest) = text.split_once('(')?;
        let inner = rest.trim_end().strip_suffix(')')?;
        let mut depth = 0usize;
        let tokens = inner
            .split(',')
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(|t| {
                depth += t.matches('[').count();
                let optional = depth > 0;
                depth = depth.saturating_sub(t.matches(']').count());
                let name = t.trim_matches(['[', ']']).trim();
                let dots = matches!(name, "..." | "…");
                Token { shown: t.replace("...", "…"), name: name.to_string(), optional, dots }
            })
            .collect();
        Some(Signature { name: name.to_string(), tokens })
    }

    /// How many parts must be there.
    pub fn required(&self) -> usize {
        self.tokens.iter().filter(|t| !t.optional && !t.dots).count()
    }

    /// The parts that come again after the dots: the last ones before them that share a number
    /// (`test1, value1, ...` → both; `number1, [number2], ...` → the second).
    pub fn repeating(&self) -> std::ops::Range<usize> {
        let Some(dots) = self.tokens.iter().position(|t| t.dots) else { return 0..0 };
        let number = |t: &Token| t.name.trim_start_matches(|c: char| !c.is_ascii_digit()).to_string();
        let Some(last) = dots.checked_sub(1).map(|i| number(&self.tokens[i])) else { return dots..dots };
        let same = self.tokens[..dots].iter().rev().take_while(|t| !last.is_empty() && number(t) == last).count().max(1);
        dots - same..dots
    }

    /// Which token the argument `arg` (from 0) belongs to; `None` when there is no such part.
    pub fn token_at(&self, arg: usize) -> Option<usize> {
        let Some(dots) = self.tokens.iter().position(|t| t.dots) else {
            return (arg < self.tokens.len()).then_some(arg);
        };
        if arg < dots {
            return Some(arg);
        }
        let group = self.repeating();
        if group.is_empty() {
            return None;
        }
        let step = (arg - dots) % group.len();
        // `LET(name1, value1, ..., calculation)`: where a new pair could begin, the part that has
        // to come last is the likelier one.
        match self.tokens.get(dots + 1) {
            Some(last) if step == 0 && !last.optional => Some(dots + 1),
            _ => Some(group.start + step),
        }
    }
}

#[cfg(test)]
#[path = "scan_tests.rs"]
mod tests;
