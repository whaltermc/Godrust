use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokKind {
    Ident,
    Int,
    Float,
    Punct,
    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokKind,
    pub text: String,
    pub line: u32,
    pub col: u32,
}

impl Token {
    pub fn is_punct(&self, p: &str) -> bool {
        self.kind == TokKind::Punct && self.text == p
    }

    pub fn is_ident(&self, name: &str) -> bool {
        self.kind == TokKind::Ident && self.text == name
    }
}

#[derive(Debug, Clone)]
pub struct ShaderError {
    pub line: u32,
    pub col: u32,
    pub message: String,
}

impl fmt::Display for ShaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}, column {}: {}",
            self.line, self.col, self.message
        )
    }
}

impl ShaderError {
    pub fn new(line: u32, col: u32, message: impl Into<String>) -> Self {
        Self {
            line,
            col,
            message: message.into(),
        }
    }
}

const PUNCTUATORS: &[&str] = &[
    "<<=", ">>=", "&&", "||", "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "%=", "&=", "|=",
    "^=", "<<", ">>", "++", "--", "+", "-", "*", "/", "%", "=", "<", ">", "!", "&", "|", "^", "~",
    "?", ":", ".", ",", ";", "(", ")", "[", "]", "{", "}",
];

pub struct Lexer {
    chars: Vec<char>,
    pos: usize,
    line: u32,
    col: u32,
}

impl Lexer {
    pub fn new(source: &str) -> Self {
        Self {
            chars: source.chars().collect(),
            pos: 0,
            line: 1,
            col: 1,
        }
    }

    pub fn tokenize(mut self) -> Result<Vec<Token>, ShaderError> {
        let mut out = Vec::new();
        loop {
            self.skip_trivia();
            if self.pos >= self.chars.len() {
                out.push(Token {
                    kind: TokKind::Eof,
                    text: String::new(),
                    line: self.line,
                    col: self.col,
                });
                return Ok(out);
            }
            let line = self.line;
            let col = self.col;
            let c = self.chars[self.pos];
            if c.is_ascii_alphabetic() || c == '_' {
                let text = self.read_ident();
                out.push(Token {
                    kind: TokKind::Ident,
                    text,
                    line,
                    col,
                });
                continue;
            }
            if c.is_ascii_digit() || (c == '.' && self.peek_digit(1)) {
                let (text, is_float) = self.read_number()?;
                out.push(Token {
                    kind: if is_float {
                        TokKind::Float
                    } else {
                        TokKind::Int
                    },
                    text,
                    line,
                    col,
                });
                continue;
            }
            let mut matched = None;
            for p in PUNCTUATORS {
                if self.starts_with(p) {
                    matched = Some(*p);
                    break;
                }
            }
            match matched {
                Some(p) => {
                    for _ in p.chars() {
                        self.bump();
                    }
                    out.push(Token {
                        kind: TokKind::Punct,
                        text: p.to_string(),
                        line,
                        col,
                    });
                }
                None => {
                    return Err(ShaderError::new(
                        line,
                        col,
                        format!("unexpected character '{c}'"),
                    ));
                }
            }
        }
    }

    fn peek(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn peek_digit(&self, offset: usize) -> bool {
        matches!(self.peek(offset), Some(c) if c.is_ascii_digit())
    }

    fn starts_with(&self, s: &str) -> bool {
        let mut i = self.pos;
        for c in s.chars() {
            match self.chars.get(i) {
                Some(&x) if x == c => i += 1,
                _ => return false,
            }
        }
        true
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.chars.get(self.pos).copied()?;
        self.pos += 1;
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(c)
    }

    fn skip_trivia(&mut self) {
        loop {
            match self.peek(0) {
                Some(c) if c.is_whitespace() => {
                    self.bump();
                }
                Some('/') if self.peek(1) == Some('/') => {
                    while let Some(c) = self.peek(0) {
                        if c == '\n' {
                            break;
                        }
                        self.bump();
                    }
                }
                Some('/') if self.peek(1) == Some('*') => {
                    self.bump();
                    self.bump();
                    while self.pos < self.chars.len() {
                        if self.peek(0) == Some('*') && self.peek(1) == Some('/') {
                            self.bump();
                            self.bump();
                            break;
                        }
                        self.bump();
                    }
                }
                _ => return,
            }
        }
    }

    fn read_ident(&mut self) -> String {
        let mut s = String::new();
        while let Some(c) = self.peek(0) {
            if c.is_ascii_alphanumeric() || c == '_' {
                s.push(c);
                self.bump();
            } else {
                break;
            }
        }
        s
    }

    fn read_number(&mut self) -> Result<(String, bool), ShaderError> {
        let line = self.line;
        let col = self.col;
        let mut s = String::new();
        let mut is_float = false;
        if self.peek(0) == Some('0') && matches!(self.peek(1), Some('x') | Some('X')) {
            self.bump();
            self.bump();
            while let Some(c) = self.peek(0) {
                if c.is_ascii_hexdigit() {
                    s.push(c);
                    self.bump();
                } else {
                    break;
                }
            }
            if s.is_empty() {
                return Err(ShaderError::new(line, col, "malformed hexadecimal literal"));
            }
            return Ok((format!("0x{s}"), false));
        }
        while let Some(c) = self.peek(0) {
            if c.is_ascii_digit() {
                s.push(c);
                self.bump();
            } else {
                break;
            }
        }
        if self.peek(0) == Some('.') {
            is_float = true;
            s.push('.');
            self.bump();
            while let Some(c) = self.peek(0) {
                if c.is_ascii_digit() {
                    s.push(c);
                    self.bump();
                } else {
                    break;
                }
            }
        }
        if matches!(self.peek(0), Some('e') | Some('E')) {
            let next = self.peek(1);
            let exponent = match next {
                Some('+') | Some('-') => matches!(self.peek(2), Some(c) if c.is_ascii_digit()),
                Some(c) if c.is_ascii_digit() => true,
                _ => false,
            };
            if exponent {
                is_float = true;
                s.push(self.bump().unwrap());
                if matches!(self.peek(0), Some('+') | Some('-')) {
                    s.push(self.bump().unwrap());
                }
                while let Some(c) = self.peek(0) {
                    if c.is_ascii_digit() {
                        s.push(c);
                        self.bump();
                    } else {
                        break;
                    }
                }
            }
        }
        if is_float && s.ends_with('.') {
            s.push('0');
        }
        if s.is_empty() {
            return Err(ShaderError::new(line, col, "malformed numeric literal"));
        }
        Ok((s, is_float))
    }
}
