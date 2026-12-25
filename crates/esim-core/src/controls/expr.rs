//! Safe Recursive-Descent Expression Parser & Evaluator for `CustomBlock` (Phase 5).
//! Zero `unsafe`, identical results on Native Desktop and WebAssembly.
//!
//! Supported:
//! - Operators: `+`, `-`, `*`, `/`, `^`, unary `+`/`-`, parentheses `(...)`
//! - Variables: `in0`..`in7`, `t`, `dt`, `state`, `pi`
//! - Functions: `sin`, `cos`, `abs`, `sqrt`, `min`, `max`, `clamp`

#[derive(Debug, Clone)]
pub struct EvalContext {
    pub inputs: [f64; 8],
    pub t: f64,
    pub dt: f64,
    pub state: f64,
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    LParen,
    RParen,
    Comma,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Number(f64),
    Var(String),
    Neg(Box<Expr>),
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
}

#[derive(Debug, Clone, Copy)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match ch {
            '+' => {
                tokens.push(Token::Plus);
                i += 1;
            }
            '-' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            '*' => {
                tokens.push(Token::Star);
                i += 1;
            }
            '/' => {
                tokens.push(Token::Slash);
                i += 1;
            }
            '^' => {
                tokens.push(Token::Caret);
                i += 1;
            }
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            ',' => {
                tokens.push(Token::Comma);
                i += 1;
            }
            '0'..='9' | '.' => {
                let start = i;
                while i < bytes.len() && ((bytes[i] as char).is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
                    let exp_start = i;
                    i += 1;
                    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
                        i += 1;
                    }
                    let d_start = i;
                    while i < bytes.len() && (bytes[i] as char).is_ascii_digit() {
                        i += 1;
                    }
                    if i == d_start {
                        i = exp_start;
                    }
                }
                let raw = &input[start..i];
                let num: f64 = raw
                    .parse()
                    .map_err(|_| format!("Invalid number literal '{}'", raw))?;
                tokens.push(Token::Number(num));
            }
            'a'..='z' | 'A'..='Z' | '_' => {
                let start = i;
                while i < bytes.len()
                    && ((bytes[i] as char).is_ascii_alphanumeric() || bytes[i] == b'_')
                {
                    i += 1;
                }
                tokens.push(Token::Ident(input[start..i].to_ascii_lowercase()));
            }
            other => {
                return Err(format!("Unexpected character '{}' at position {}", other, i));
            }
        }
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
        if self.pos < self.tokens.len() {
            let t = self.tokens[self.pos].clone();
            self.pos += 1;
            Some(t)
        } else {
            None
        }
    }

    fn parse_add_sub(&mut self) -> Result<Expr, String> {
        let mut node = self.parse_mul_div()?;
        while let Some(tok) = self.peek() {
            let op = match tok {
                Token::Plus => BinOp::Add,
                Token::Minus => BinOp::Sub,
                _ => break,
            };
            self.next();
            let rhs = self.parse_mul_div()?;
            node = Expr::Binary {
                op,
                left: Box::new(node),
                right: Box::new(rhs),
            };
        }
        Ok(node)
    }

    fn parse_mul_div(&mut self) -> Result<Expr, String> {
        let mut node = self.parse_pow()?;
        while let Some(tok) = self.peek() {
            let op = match tok {
                Token::Star => BinOp::Mul,
                Token::Slash => BinOp::Div,
                _ => break,
            };
            self.next();
            let rhs = self.parse_pow()?;
            node = Expr::Binary {
                op,
                left: Box::new(node),
                right: Box::new(rhs),
            };
        }
        Ok(node)
    }

    fn parse_pow(&mut self) -> Result<Expr, String> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.next();
            let exp = self.parse_pow()?;
            Ok(Expr::Binary {
                op: BinOp::Pow,
                left: Box::new(base),
                right: Box::new(exp),
            })
        } else {
            Ok(base)
        }
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Some(Token::Plus) => {
                self.next();
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.next();
                Ok(Expr::Neg(Box::new(self.parse_unary()?)))
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Token::Number(n)) => Ok(Expr::Number(n)),
            Some(Token::Ident(name)) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.next(); // consume '('
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        loop {
                            args.push(self.parse_add_sub()?);
                            if matches!(self.peek(), Some(Token::Comma)) {
                                self.next();
                            } else {
                                break;
                            }
                        }
                    }
                    if !matches!(self.next(), Some(Token::RParen)) {
                        return Err(format!("Missing closing ')' for function '{}'", name));
                    }
                    validate_func_arity(&name, args.len())?;
                    Ok(Expr::Call { name, args })
                } else {
                    validate_var_name(&name)?;
                    Ok(Expr::Var(name))
                }
            }
            Some(Token::LParen) => {
                let inner = self.parse_add_sub()?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return Err("Missing closing ')'".to_string());
                }
                Ok(inner)
            }
            Some(other) => Err(format!("Unexpected token {:?}", other)),
            None => Err("Unexpected end of expression".to_string()),
        }
    }
}

fn validate_var_name(name: &str) -> Result<(), String> {
    match name {
        "in0" | "in1" | "in2" | "in3" | "in4" | "in5" | "in6" | "in7" | "t" | "dt" | "state"
        | "pi" => Ok(()),
        _ => Err(format!(
            "Unknown variable '{}' (allowed: in0..in7, t, dt, state, pi)",
            name
        )),
    }
}

fn validate_func_arity(name: &str, argc: usize) -> Result<(), String> {
    let expected = match name {
        "sin" | "cos" | "abs" | "sqrt" => 1,
        "min" | "max" => 2,
        "clamp" => 3,
        _ => {
            return Err(format!(
                "Unknown function '{}' (allowed: sin, cos, abs, sqrt, min, max, clamp)",
                name
            ))
        }
    };
    if argc != expected {
        return Err(format!(
            "Function '{}' expects {} argument(s), got {}",
            name, expected, argc
        ));
    }
    Ok(())
}

/// Parse and validate a `CustomBlock` expression string.
pub fn parse_expr(input: &str) -> Result<Expr, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("CustomBlock expression cannot be empty".to_string());
    }
    let tokens = tokenize(trimmed)?;
    let mut parser = Parser { tokens, pos: 0 };
    let expr = parser.parse_add_sub()?;
    if parser.pos < parser.tokens.len() {
        return Err(format!(
            "Unexpected trailing token {:?}",
            parser.tokens[parser.pos]
        ));
    }
    Ok(expr)
}

impl Expr {
    pub fn eval(&self, ctx: &EvalContext) -> f64 {
        let val = match self {
            Expr::Number(n) => *n,
            Expr::Var(name) => match name.as_str() {
                "in0" => ctx.inputs[0],
                "in1" => ctx.inputs[1],
                "in2" => ctx.inputs[2],
                "in3" => ctx.inputs[3],
                "in4" => ctx.inputs[4],
                "in5" => ctx.inputs[5],
                "in6" => ctx.inputs[6],
                "in7" => ctx.inputs[7],
                "t" => ctx.t,
                "dt" => ctx.dt,
                "state" => ctx.state,
                "pi" => std::f64::consts::PI,
                _ => 0.0,
            },
            Expr::Neg(inner) => -inner.eval(ctx),
            Expr::Binary { op, left, right } => {
                let l = left.eval(ctx);
                let r = right.eval(ctx);
                match op {
                    BinOp::Add => l + r,
                    BinOp::Sub => l - r,
                    BinOp::Mul => l * r,
                    BinOp::Div => {
                        if r.abs() < 1e-18 {
                            0.0
                        } else {
                            l / r
                        }
                    }
                    BinOp::Pow => l.powf(r),
                }
            }
            Expr::Call { name, args } => match name.as_str() {
                "sin" => args[0].eval(ctx).sin(),
                "cos" => args[0].eval(ctx).cos(),
                "abs" => args[0].eval(ctx).abs(),
                "sqrt" => args[0].eval(ctx).max(0.0).sqrt(),
                "min" => args[0].eval(ctx).min(args[1].eval(ctx)),
                "max" => args[0].eval(ctx).max(args[1].eval(ctx)),
                "clamp" => {
                    let x = args[0].eval(ctx);
                    let lo = args[1].eval(ctx);
                    let hi = args[2].eval(ctx);
                    if lo <= hi {
                        x.clamp(lo, hi)
                    } else {
                        x.clamp(hi, lo)
                    }
                }
                _ => 0.0,
            },
        };
        if val.is_finite() {
            val
        } else {
            0.0
        }
    }
}
