#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    Int(i64),
    Ident(String),

    Let,
    True,
    False,

    Plus,
    Minus,
    Star,
    Slash,
    Percent,

    Equal,
    EqualEqual,
    Bang,
    BangEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,

    LParen,
    RParen,

    Semicolon,
    Newline,

    Eof
}

#[derive(Debug, Clone, PartialEq, Eq)]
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
                ' ' | '\t' | '\r' => continue,

                '\n' => TokenKind::Newline,
                ';' => TokenKind::Semicolon,
                '(' => TokenKind::LParen,
                ')' => TokenKind::RParen,

                '+' => TokenKind::Plus,
                '-' => TokenKind::Minus,
                '*' => TokenKind::Star,
                '%' => TokenKind::Percent,

                '/' => {
                    if self.match_char('/') {
                        while let Some(c) = self.peek() {
                            if c == '\n' {
                                break;
                            }
                            self.advance();
                        }
                        continue;
                    } else {
                        TokenKind::Slash
                    }
                }

                '=' => {
                    if self.match_char('=') {
                        TokenKind::EqualEqual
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


    fn scan_number(&mut self, first: char, line: usize, col: usize) -> Result<TokenKind, String> {
        let mut text = String::new();
        text.push(first);

        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                text.push(c);
                self.advance();
            } else if c == '_' {
                self.advance();
            } else {
                break;
            }
        }

        let value = text.parse::<i64>()
            .map_err(|_| {
                format!("line {line}, col {col}: integer literal '{text}' is too large for 64-bit Int")
            })?;

        Ok(TokenKind::Int(value))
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
            "let" => TokenKind::Let,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            _ => TokenKind::Ident(text)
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
    fn lexes_let_and_math_expression() {
        let src = "let math = 10 + 2 * 3";
        assert_eq!(
            kinds(src),
            vec![
                TokenKind::Let,
                TokenKind::Ident("math".to_string()),
                TokenKind::Equal,
                TokenKind::Int(10),
                TokenKind::Plus,
                TokenKind::Int(2),
                TokenKind::Star,
                TokenKind::Int(3),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn lexes_two_char_operators_and_comments() {
        let src = "// check bounds\n10 <= 20 != false == true";
        assert_eq!(
            kinds(src),
            vec![
                TokenKind::Newline,
                TokenKind::Int(10),
                TokenKind::LessEqual,
                TokenKind::Int(20),
                TokenKind::BangEqual,
                TokenKind::False,
                TokenKind::EqualEqual,
                TokenKind::True,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn respects_maximal_munch_for_keywords() {
        // "letter" starts with "let", but must be ONE identifier!
        assert_eq!(
            kinds("letter true_value"),
            vec![
                TokenKind::Ident("letter".to_string()),
                TokenKind::Ident("true_value".to_string()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn tracks_line_and_column_positions() {
        let tokens = tokenize("let x = 1\n  x + 2").unwrap();
        // 'x' on line 2 starts at column 3 (after two spaces)
        let second_x = &tokens[5];
        assert_eq!(second_x.kind, TokenKind::Ident("x".to_string()));
        assert_eq!(second_x.line, 2);
        assert_eq!(second_x.col, 3);
    }

    #[test]
    fn reports_unexpected_character_with_location() {
        let err = tokenize("let x = @").unwrap_err();
        assert!(err.contains("line 1, col 9"));
        assert!(err.contains("'@'"));
    }
}