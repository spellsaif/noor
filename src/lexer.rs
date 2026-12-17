#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Int(i64),
    Float(f64),
    String(String),
    Ident(String),

    Fun,
    Task,
    Wait,
    Scope,
    Spawn,
    Struct,
    Enum,
    Trait,
    Impl,
    Let,
    Mut,
    In,
    Move,
    SelfKw,
    Return,
    If,
    Else,
    While,
    For,
    Match,
    Case,
    With,
    As,
    Unsafe,
    Extern,
    Import,
    Break,
    Continue,
    True,
    False,

    Plus,
    PlusEqual,
    Minus,
    MinusEqual,
    Star,
    StarEqual,
    Slash,
    SlashEqual,
    Percent,
    PercentEqual,

    Equal,
    EqualEqual,
    FatArrow,
    Bang,
    BangEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    AndAnd,
    OrOr,
    Pipe,

    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Dot,
    DotDot,
    Comma,
    Colon,
    Semicolon,
    Question,
    QuestionQuestion,

    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
    pub col: usize,
}

pub fn tokenize(source: &str) -> Result<Vec<Token>, String> {
    let mut lexer = Lexer::new(source);
    lexer.run()
}

struct Lexer {
    chars: Vec<char>,
    pos: usize,
    line: usize,
    col: usize,
}

impl Lexer {
    fn new(source: &str) -> Self {
        Self {
            chars: source.chars().collect(),
            pos: 0,
            line: 1,
            col: 1,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_next(&self) -> Option<char> {
        self.chars.get(self.pos + 1).copied()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = *self.chars.get(self.pos)?;
        self.pos += 1;
        if ch == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(ch)
    }

    fn match_char(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn run(&mut self) -> Result<Vec<Token>, String> {
        let mut tokens = Vec::new();

        while self.peek().is_some() {
            let start_line = self.line;
            let start_col = self.col;
            let ch = self.advance().unwrap();

            let kind = match ch {
                ' ' | '\t' | '\r' | '\n' => continue,

                ';' => TokenKind::Semicolon,
                ':' => TokenKind::Colon,
                ',' => TokenKind::Comma,
                '.' => {
                    if self.match_char('.') {
                        TokenKind::DotDot
                    } else {
                        TokenKind::Dot
                    }
                }
                '?' => {
                    if self.match_char('?') {
                        TokenKind::QuestionQuestion
                    } else {
                        TokenKind::Question
                    }
                }
                '(' => TokenKind::LParen,
                ')' => TokenKind::RParen,
                '{' => TokenKind::LBrace,
                '}' => TokenKind::RBrace,
                '[' => TokenKind::LBracket,
                ']' => TokenKind::RBracket,
                '"' => self.scan_string(start_line, start_col)?,

                '+' => {
                    if self.match_char('=') {
                        TokenKind::PlusEqual
                    } else {
                        TokenKind::Plus
                    }
                }
                '-' => {
                    if self.match_char('=') {
                        TokenKind::MinusEqual
                    } else {
                        TokenKind::Minus
                    }
                }
                '*' => {
                    if self.match_char('=') {
                        TokenKind::StarEqual
                    } else {
                        TokenKind::Star
                    }
                }
                '%' => {
                    if self.match_char('=') {
                        TokenKind::PercentEqual
                    } else {
                        TokenKind::Percent
                    }
                }

                '/' => {
                    if self.match_char('/') {
                        while let Some(c) = self.peek() {
                            if c == '\n' {
                                break;
                            }
                            self.advance();
                        }
                        continue;
                    } else if self.match_char('=') {
                        TokenKind::SlashEqual
                    } else {
                        TokenKind::Slash
                    }
                }

                '=' => {
                    if self.match_char('=') {
                        TokenKind::EqualEqual
                    } else if self.match_char('>') {
                        TokenKind::FatArrow
                    } else {
                        TokenKind::Equal
                    }
                }
                '!' => {
                    if self.match_char('=') {
                        TokenKind::BangEqual
                    } else {
                        TokenKind::Bang
                    }
                }
                '<' => {
                    if self.match_char('=') {
                        TokenKind::LessEqual
                    } else {
                        TokenKind::Less
                    }
                }
                '>' => {
                    if self.match_char('=') {
                        TokenKind::GreaterEqual
                    } else {
                        TokenKind::Greater
                    }
                }
                '&' => {
                    if self.match_char('&') {
                        TokenKind::AndAnd
                    } else {
                        return Err(format!(
                            "line {start_line}, col {start_col}: unexpected character '&' (did you mean '&&'?)"
                        ));
                    }
                }
                '|' => {
                    if self.match_char('|') {
                        TokenKind::OrOr
                    } else {
                        TokenKind::Pipe
                    }
                }

                c if c.is_ascii_digit() => self.scan_number(c, start_line, start_col)?,

                c if c.is_ascii_alphabetic() || c == '_' => self.scan_identifier(c),

                other => {
                    return Err(format!(
                        "line {start_line}, col {start_col}: unexpected character '{other}'"
                    ));
                }
            };

            tokens.push(Token {
                kind,
                line: start_line,
                col: start_col,
            });
        }

        tokens.push(Token {
            kind: TokenKind::Eof,
            line: self.line,
            col: self.col,
        });

        Ok(tokens)
    }

    fn scan_string(&mut self, line: usize, col: usize) -> Result<TokenKind, String> {
        let mut text = String::new();
        while let Some(c) = self.peek() {
            if c == '"' {
                self.advance();
                return Ok(TokenKind::String(text));
            }
            if c == '\n' {
                return Err(format!(
                    "line {line}, col {col}: unterminated string literal"
                ));
            }
            self.advance();
            if c == '\\' {
                let esc = self.advance().ok_or_else(|| {
                    format!("line {line}, col {col}: unterminated escape sequence in string")
                })?;
                match esc {
                    'n' => text.push('\n'),
                    't' => text.push('\t'),
                    'r' => text.push('\r'),
                    '\\' => text.push('\\'),
                    '"' => text.push('"'),
                    '0' => text.push('\0'),
                    other => {
                        return Err(format!(
                            "line {line}, col {col}: unknown escape '\\{other}' in string"
                        ));
                    }
                }
            } else {
                text.push(c);
            }
        }
        Err(format!("line {line}, col {col}: unterminated string literal"))
    }

    fn scan_number(&mut self, first: char, line: usize, col: usize) -> Result<TokenKind, String> {
        let mut text = String::new();
        text.push(first);
        let mut is_float = false;

        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                text.push(c);
                self.advance();
            } else if c == '_' {
                self.advance();
            } else if c == '.' && !is_float && self.peek_next().is_some_and(|n| n.is_ascii_digit()) {
                is_float = true;
                text.push(c);
                self.advance();
            } else {
                break;
            }
        }

        if is_float {
            let value = text.parse::<f64>().map_err(|_| {
                format!("line {line}, col {col}: invalid float literal '{text}'")
            })?;
            Ok(TokenKind::Float(value))
        } else {
            let value = text.parse::<i64>().map_err(|_| {
                format!("line {line}, col {col}: integer literal '{text}' is too large for 64-bit Int")
            })?;
            Ok(TokenKind::Int(value))
        }
    }

    fn scan_identifier(&mut self, first: char) -> TokenKind {
        let mut text = String::new();
        text.push(first);

        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '_' {
                text.push(c);
                self.advance();
            } else {
                break;
            }
        }

        match text.as_str() {
            "fun" => TokenKind::Fun,
            "task" => TokenKind::Task,
            "wait" => TokenKind::Wait,
            "scope" => TokenKind::Scope,
            "spawn" => TokenKind::Spawn,
            "struct" => TokenKind::Struct,
            "enum" => TokenKind::Enum,
            "trait" => TokenKind::Trait,
            "impl" => TokenKind::Impl,
            "let" => TokenKind::Let,
            "mut" => TokenKind::Mut,
            "in" => TokenKind::In,
            "move" => TokenKind::Move,
            "self" => TokenKind::SelfKw,
            "return" => TokenKind::Return,
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "while" => TokenKind::While,
            "for" => TokenKind::For,
            "match" => TokenKind::Match,
            "case" => TokenKind::Case,
            "with" => TokenKind::With,
            "as" => TokenKind::As,
            "unsafe" => TokenKind::Unsafe,
            "extern" => TokenKind::Extern,
            "import" => TokenKind::Import,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            _ => TokenKind::Ident(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<TokenKind> {
        tokenize(source)
            .expect("lexing should succeed")
            .into_iter()
            .map(|t| t.kind)
            .collect()
    }

    #[test]
    fn lexes_function_signature_and_semicolons() {
        let src = "fun sum(in x: Int, mut y: Int) Int {\n    y += x;\n    return y;\n}";
        assert_eq!(
            kinds(src),
            vec![
                TokenKind::Fun,
                TokenKind::Ident("sum".to_string()),
                TokenKind::LParen,
                TokenKind::In,
                TokenKind::Ident("x".to_string()),
                TokenKind::Colon,
                TokenKind::Ident("Int".to_string()),
                TokenKind::Comma,
                TokenKind::Mut,
                TokenKind::Ident("y".to_string()),
                TokenKind::Colon,
                TokenKind::Ident("Int".to_string()),
                TokenKind::RParen,
                TokenKind::Ident("Int".to_string()),
                TokenKind::LBrace,
                TokenKind::Ident("y".to_string()),
                TokenKind::PlusEqual,
                TokenKind::Ident("x".to_string()),
                TokenKind::Semicolon,
                TokenKind::Return,
                TokenKind::Ident("y".to_string()),
                TokenKind::Semicolon,
                TokenKind::RBrace,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn lexes_floats_logic_and_comments() {
        let src = "// check bounds\n10.5 <= 20.0 && !false || true;";
        assert_eq!(
            kinds(src),
            vec![
                TokenKind::Float(10.5),
                TokenKind::LessEqual,
                TokenKind::Float(20.0),
                TokenKind::AndAnd,
                TokenKind::Bang,
                TokenKind::False,
                TokenKind::OrOr,
                TokenKind::True,
                TokenKind::Semicolon,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn respects_maximal_munch_for_keywords() {
        assert_eq!(
            kinds("letter funny input mutability"),
            vec![
                TokenKind::Ident("letter".to_string()),
                TokenKind::Ident("funny".to_string()),
                TokenKind::Ident("input".to_string()),
                TokenKind::Ident("mutability".to_string()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn tracks_line_and_column_positions() {
        let tokens = tokenize("let x = 1;\n  x + 2;").unwrap();
        let second_x = &tokens[5];
        assert_eq!(second_x.kind, TokenKind::Ident("x".to_string()));
        assert_eq!(second_x.line, 2);
        assert_eq!(second_x.col, 3);
    }

    #[test]
    fn reports_unexpected_character_with_location() {
        let err = tokenize("let x = @;").unwrap_err();
        assert!(err.contains("line 1, col 9"));
        assert!(err.contains("'@'"));
    }
}
