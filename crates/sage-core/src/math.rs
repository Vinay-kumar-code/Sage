use thiserror::Error;

const MAX_DEPTH: usize = 64;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum MathError {
    #[error("Empty expression")]
    Empty,
    #[error("Division by zero")]
    DivisionByZero,
    #[error("Unsupported function: {0}")]
    UnsupportedFunction(String),
    #[error("Unknown identifier: {0}")]
    UnknownIdentifier(String),
    #[error("Invalid syntax near '{0}'")]
    Syntax(String),
    #[error("Expression nesting too deep")]
    TooDeep,
    #[error("Result is not finite")]
    NonFinite,
    #[error("Wrong argument count for {0}")]
    Arity(String),
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
    Comma,
}

fn tokenize(input: &str) -> Result<Vec<Token>, MathError> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || ch == '.' {
            let start = i;
            let mut dot_seen = ch == '.';
            i += 1;
            while i < chars.len() {
                let c = chars[i];
                if c.is_ascii_digit() {
                    i += 1;
                } else if c == '.' && !dot_seen {
                    dot_seen = true;
                    i += 1;
                } else {
                    break;
                }
            }
            let s: String = chars[start..i].iter().collect();
            let val = s.parse::<f64>().map_err(|_| MathError::Syntax(s))?;
            tokens.push(Token::Number(val));
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            tokens.push(Token::Ident(s.to_ascii_lowercase()));
            continue;
        }
        let tok = match ch {
            '+' => Token::Plus,
            '-' => Token::Minus,
            '*' | '×' => Token::Star,
            '/' | '÷' => Token::Slash,
            '%' => Token::Percent,
            '^' => Token::Caret,
            '(' => Token::LParen,
            ')' => Token::RParen,
            ',' => Token::Comma,
            _ => return Err(MathError::Syntax(ch.to_string())),
        };
        tokens.push(tok);
        i += 1;
    }
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let tok = self.tokens.get(self.pos).cloned();
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn parse_expr(&mut self, depth: usize) -> Result<f64, MathError> {
        if depth > MAX_DEPTH {
            return Err(MathError::TooDeep);
        }
        let mut lhs = self.parse_term(depth + 1)?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.next();
                    lhs += self.parse_term(depth + 1)?;
                }
                Token::Minus => {
                    self.next();
                    lhs -= self.parse_term(depth + 1)?;
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_term(&mut self, depth: usize) -> Result<f64, MathError> {
        let mut lhs = self.parse_unary(depth + 1)?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Star => {
                    self.next();
                    lhs *= self.parse_unary(depth + 1)?;
                }
                Token::Slash => {
                    self.next();
                    let rhs = self.parse_unary(depth + 1)?;
                    if rhs == 0.0 {
                        return Err(MathError::DivisionByZero);
                    }
                    lhs /= rhs;
                }
                Token::Percent => {
                    self.next();
                    let rhs = self.parse_unary(depth + 1)?;
                    if rhs == 0.0 {
                        return Err(MathError::DivisionByZero);
                    }
                    lhs %= rhs;
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self, depth: usize) -> Result<f64, MathError> {
        if depth > MAX_DEPTH {
            return Err(MathError::TooDeep);
        }
        match self.peek() {
            Some(Token::Plus) => {
                self.next();
                self.parse_unary(depth + 1)
            }
            Some(Token::Minus) => {
                self.next();
                Ok(-self.parse_unary(depth + 1)?)
            }
            _ => self.parse_power(depth + 1),
        }
    }

    fn parse_power(&mut self, depth: usize) -> Result<f64, MathError> {
        let base = self.parse_primary(depth + 1)?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.next();
            let exp = self.parse_unary(depth + 1)?;
            Ok(base.powf(exp))
        } else {
            Ok(base)
        }
    }

    fn parse_primary(&mut self, depth: usize) -> Result<f64, MathError> {
        if depth > MAX_DEPTH {
            return Err(MathError::TooDeep);
        }
        match self.next() {
            Some(Token::Number(n)) => Ok(n),
            Some(Token::LParen) => {
                let val = self.parse_expr(depth + 1)?;
                match self.next() {
                    Some(Token::RParen) => Ok(val),
                    _ => Err(MathError::Syntax("expected ')'".to_string())),
                }
            }
            Some(Token::Ident(name)) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.next();
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        loop {
                            args.push(self.parse_expr(depth + 1)?);
                            match self.peek() {
                                Some(Token::Comma) => {
                                    self.next();
                                }
                                Some(Token::RParen) => break,
                                _ => return Err(MathError::Syntax("expected ',' or ')'".to_string())),
                            }
                        }
                    }
                    self.next(); // consume ')'
                    call_func(&name, &args)
                } else {
                    match name.as_str() {
                        "pi" => Ok(std::f64::consts::PI),
                        "e" => Ok(std::f64::consts::E),
                        _ => Err(MathError::UnknownIdentifier(name)),
                    }
                }
            }
            Some(other) => Err(MathError::Syntax(format!("{other:?}"))),
            None => Err(MathError::Empty),
        }
    }
}

fn call_func(name: &str, args: &[f64]) -> Result<f64, MathError> {
    let one = || {
        if args.len() == 1 {
            Ok(args[0])
        } else {
            Err(MathError::Arity(name.to_string()))
        }
    };
    let two = || {
        if args.len() == 2 {
            Ok((args[0], args[1]))
        } else {
            Err(MathError::Arity(name.to_string()))
        }
    };
    match name {
        "sqrt" => Ok(one()?.sqrt()),
        "abs" => Ok(one()?.abs()),
        "sin" => Ok(one()?.sin()),
        "cos" => Ok(one()?.cos()),
        "tan" => Ok(one()?.tan()),
        "asin" => Ok(one()?.asin()),
        "acos" => Ok(one()?.acos()),
        "atan" => Ok(one()?.atan()),
        "ln" => Ok(one()?.ln()),
        "log" | "log10" => Ok(one()?.log10()),
        "exp" => Ok(one()?.exp()),
        "floor" => Ok(one()?.floor()),
        "ceil" => Ok(one()?.ceil()),
        "round" => Ok(one()?.round()),
        "pow" => {
            let (a, b) = two()?;
            Ok(a.powf(b))
        }
        "min" => {
            if args.is_empty() {
                return Err(MathError::Arity(name.to_string()));
            }
            Ok(args.iter().copied().fold(f64::INFINITY, f64::min))
        }
        "max" => {
            if args.is_empty() {
                return Err(MathError::Arity(name.to_string()));
            }
            Ok(args.iter().copied().fold(f64::NEG_INFINITY, f64::max))
        }
        _ => Err(MathError::UnsupportedFunction(name.to_string())),
    }
}

pub fn eval_expression(input: &str) -> Result<f64, MathError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(MathError::Empty);
    }
    let tokens = tokenize(trimmed)?;
    if tokens.is_empty() {
        return Err(MathError::Empty);
    }
    let mut parser = Parser { tokens, pos: 0 };
    let val = parser.parse_expr(0)?;
    if parser.pos < parser.tokens.len() {
        return Err(MathError::Syntax("unexpected trailing tokens".to_string()));
    }
    if !val.is_finite() {
        return Err(MathError::NonFinite);
    }
    Ok(val)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sage_spec_math_check() {
        let v = eval_expression("sqrt(144) + 25 * 4").unwrap();
        assert!((v - 112.0).abs() < 1e-9);
    }

    #[test]
    fn rejects_div_by_zero_and_unknown_functions() {
        assert_eq!(eval_expression("10 / 0"), Err(MathError::DivisionByZero));
        assert!(matches!(
            eval_expression("system('rm')"),
            Err(MathError::Syntax(_)) | Err(MathError::UnsupportedFunction(_))
        ));
        assert_eq!(
            eval_expression("exec(1)"),
            Err(MathError::UnsupportedFunction("exec".to_string()))
        );
    }

    #[test]
    fn repeated_signs_respect_nesting_limit() {
        assert_eq!(
            eval_expression(&format!("{}1", "-".repeat(10000))),
            Err(MathError::TooDeep)
        );
    }
}
