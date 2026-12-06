//! Fleet Operations XML conditions evaluate `and` and `or` left to right.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token { Id(i32), And, Or, Open, Close }

/// A validated postfix expression over requirement IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expression(Vec<Token>);

impl Expression {
    pub(super) fn parse(text: &str, contains_id: impl Fn(i32) -> bool) -> Option<Self> {
        if text.len() > 4096 { return None; }
        let input = text.to_ascii_lowercase();
        let mut tokens = Vec::new();
        let mut text = input.as_str();
        loop {
            text = text.trim_start();
            if text.is_empty() { break; }
            let (token, length) = match text.as_bytes()[0] {
                b'(' => (Token::Open, 1),
                b')' => (Token::Close, 1),
                b'0'..=b'9' => {
                    let end = text.bytes().take_while(u8::is_ascii_digit).count();
                    let id = text[..end].parse().ok()?;
                    if !contains_id(id) { return None; }
                    (Token::Id(id), end)
                }
                b'a' if text.starts_with("and") => (Token::And, 3),
                b'o' if text.starts_with("or") => (Token::Or, 2),
                _ => return None,
            };
            tokens.push(token);
            text = &text[length..];
        }
        let mut remaining = tokens.as_slice();
        let mut compiled = Vec::new();
        group(&mut remaining, &mut compiled, 0)?;
        remaining.is_empty().then_some(Self(compiled))
    }

    pub(super) fn evaluate(&self, met: impl Fn(i32) -> bool) -> bool {
        let mut stack = Vec::new();
        for &token in &self.0 {
            match token {
                Token::Id(id) => stack.push(met(id)),
                Token::And | Token::Or => {
                    let right = stack.pop().expect("validated expression");
                    let left = stack.last_mut().expect("validated expression");
                    *left = if token == Token::And { *left && right } else { *left || right };
                }
                Token::Open | Token::Close => unreachable!("validated expression"),
            }
        }
        stack.pop().expect("validated expression")
    }

    pub(crate) fn canonical(&self) -> impl Iterator<Item = String> + '_ {
        self.0.iter().map(|token| match token {
            Token::Id(id) => id.to_string(),
            Token::And => "and".to_owned(),
            Token::Or => "or".to_owned(),
            _ => unreachable!("validated expression"),
        })
    }
}

fn group(tokens: &mut &[Token], out: &mut Vec<Token>, depth: usize) -> Option<()> {
    if depth > 32 { return None; }
    operand(tokens, out, depth)?;
    while let Some((&op @ (Token::And | Token::Or), rest)) = tokens.split_first() {
        *tokens = rest;
        operand(tokens, out, depth)?;
        out.push(op);
    }
    Some(())
}

fn operand(tokens: &mut &[Token], out: &mut Vec<Token>, depth: usize) -> Option<()> {
    let (&token, rest) = tokens.split_first()?;
    *tokens = rest;
    match token {
        Token::Id(_) => out.push(token),
        Token::Open => {
            group(tokens, out, depth + 1)?;
            *tokens = tokens.strip_prefix(&[Token::Close])?;
        }
        _ => return None,
    }
    Some(())
}
