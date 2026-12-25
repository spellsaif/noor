#[derive(Debug, Clone, PartialEq)]
pub enum FStringTokenPart {
    Literal(String),
    Expr {
        source: String,
        line: usize,
        col: usize,
    },
    Placeholder {
        line: usize,
        col: usize,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    Int(i64),
    Float(f64),
    String(String),
    FString(Vec<FStringTokenPart>),
    Ident(String),

    Fun,
    Task,
    Wait,
    Scope,
    Spawn,
    Struct,
    Enum,
    Trait,
    Dyn,
    Impl,
    Const,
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
    Amp,
    AmpEqual,
    Pipe,
    PipeEqual,
    Caret,
    CaretEqual,
    Tilde,
    LessLess,
    LessLessEqual,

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
    At,
    Semicolon,
    Question,
    QuestionQuestion,

    Eof,
}

impl std::fmt::Display for TokenKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.display_name())
    }
}

impl TokenKind {
    /// Human-readable token description for user-facing parser diagnostics.
    pub fn display_name(&self) -> String {
        match self {
            TokenKind::Int(n) => format!("integer '{n}'"),
            TokenKind::Float(f) => format!("float '{f}'"),
            TokenKind::String(_) => "string literal".to_string(),
            TokenKind::FString(_) => "interpolated string".to_string(),
            TokenKind::Ident(name) => format!("'{name}'"),
            TokenKind::Fun => "'fun'".to_string(),
            TokenKind::Task => "'task'".to_string(),
            TokenKind::Wait => "'wait'".to_string(),
            TokenKind::Scope => "'scope'".to_string(),
            TokenKind::Spawn => "'spawn'".to_string(),
            TokenKind::Struct => "'struct'".to_string(),
            TokenKind::Enum => "'enum'".to_string(),
            TokenKind::Trait => "'trait'".to_string(),
            TokenKind::Dyn => "'dyn'".to_string(),
            TokenKind::Impl => "'impl'".to_string(),
            TokenKind::Const => "'const'".to_string(),
            TokenKind::Let => "'let'".to_string(),
            TokenKind::Mut => "'mut'".to_string(),
            TokenKind::In => "'in'".to_string(),
            TokenKind::Move => "'move'".to_string(),
            TokenKind::SelfKw => "'self'".to_string(),
            TokenKind::Return => "'return'".to_string(),
            TokenKind::If => "'if'".to_string(),
            TokenKind::Else => "'else'".to_string(),
            TokenKind::While => "'while'".to_string(),
            TokenKind::For => "'for'".to_string(),
            TokenKind::Match => "'match'".to_string(),
            TokenKind::Case => "'case'".to_string(),
            TokenKind::With => "'with'".to_string(),
            TokenKind::As => "'as'".to_string(),
            TokenKind::Unsafe => "'unsafe'".to_string(),
            TokenKind::Extern => "'extern'".to_string(),
            TokenKind::Import => "'import'".to_string(),
            TokenKind::Break => "'break'".to_string(),
            TokenKind::Continue => "'continue'".to_string(),
            TokenKind::True => "'true'".to_string(),
            TokenKind::False => "'false'".to_string(),
            TokenKind::Plus => "'+'".to_string(),
            TokenKind::PlusEqual => "'+='".to_string(),
            TokenKind::Minus => "'-'".to_string(),
            TokenKind::MinusEqual => "'-='".to_string(),
            TokenKind::Star => "'*'".to_string(),
            TokenKind::StarEqual => "'*='".to_string(),
            TokenKind::Slash => "'/'".to_string(),
            TokenKind::SlashEqual => "'/='".to_string(),
            TokenKind::Percent => "'%'".to_string(),
            TokenKind::PercentEqual => "'%='".to_string(),
            TokenKind::Equal => "'='".to_string(),
            TokenKind::EqualEqual => "'=='".to_string(),
            TokenKind::FatArrow => "'=>'".to_string(),
            TokenKind::Bang => "'!'".to_string(),
            TokenKind::BangEqual => "'!='".to_string(),
            TokenKind::Less => "'<'".to_string(),
            TokenKind::LessEqual => "'<='".to_string(),
            TokenKind::Greater => "'>'".to_string(),
            TokenKind::GreaterEqual => "'>='".to_string(),
            TokenKind::AndAnd => "'&&'".to_string(),
            TokenKind::OrOr => "'||'".to_string(),
            TokenKind::Amp => "'&'".to_string(),
            TokenKind::AmpEqual => "'&='".to_string(),
            TokenKind::Pipe => "'|'".to_string(),
            TokenKind::PipeEqual => "'|='".to_string(),
            TokenKind::Caret => "'^'".to_string(),
            TokenKind::CaretEqual => "'^='".to_string(),
            TokenKind::Tilde => "'~'".to_string(),
            TokenKind::LessLess => "'<<'".to_string(),
            TokenKind::LessLessEqual => "'<<='".to_string(),
            TokenKind::LParen => "'('".to_string(),
            TokenKind::RParen => "')'".to_string(),
            TokenKind::LBrace => "'{'".to_string(),
            TokenKind::RBrace => "'}'".to_string(),
            TokenKind::LBracket => "'['".to_string(),
            TokenKind::RBracket => "']'".to_string(),
            TokenKind::Dot => "'.'".to_string(),
            TokenKind::DotDot => "'..'".to_string(),
            TokenKind::Comma => "','".to_string(),
            TokenKind::Colon => "':'".to_string(),
            TokenKind::At => "'@'".to_string(),
            TokenKind::Semicolon => "';'".to_string(),
            TokenKind::Question => "'?'".to_string(),
            TokenKind::QuestionQuestion => "'??'".to_string(),
            TokenKind::Eof => "end of file".to_string(),
        }
    }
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
            let Some(ch) = self.advance() else { break; };

            let kind = match ch {
                ' ' | '\t' | '\r' | '\n' => continue,

                ';' => TokenKind::Semicolon,
                ':' => TokenKind::Colon,
                ',' => TokenKind::Comma,
                '@' => TokenKind::At,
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
                '`' => self.scan_raw_string(start_line, start_col)?,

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
                    if self.match_char('<') {
                        if self.match_char('=') {
                            TokenKind::LessLessEqual
                        } else {
                            TokenKind::LessLess
                        }
                    } else if self.match_char('=') {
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
                    } else if self.match_char('=') {
                        TokenKind::AmpEqual
                    } else {
                        TokenKind::Amp
                    }
                }
                '|' => {
                    if self.match_char('|') {
                        TokenKind::OrOr
                    } else if self.match_char('=') {
                        TokenKind::PipeEqual
                    } else {
                        TokenKind::Pipe
                    }
                }
                '^' => {
                    if self.match_char('=') {
                        TokenKind::CaretEqual
                    } else {
                        TokenKind::Caret
                    }
                }
                '~' => TokenKind::Tilde,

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

    fn scan_raw_string(&mut self, line: usize, col: usize) -> Result<TokenKind, String> {
        let mut text = String::new();
        while let Some(c) = self.peek() {
            self.advance();
            if c == '`' {
                return Ok(TokenKind::String(text));
            }
            if c == '\r' && self.peek() == Some('\n') {
                continue;
            }
            text.push(c);
        }
        Err(format!(
            "line {line}, col {col}: unterminated raw string literal"
        ))
    }

    fn scan_string(&mut self, line: usize, col: usize) -> Result<TokenKind, String> {
        let mut parts = Vec::new();
        let mut lit = String::new();
        let mut has_interpolation = false;
        while let Some(c) = self.peek() {
            if c == '"' {
                self.advance();
                if !has_interpolation {
                    return Ok(TokenKind::String(lit));
                }
                if !lit.is_empty() {
                    parts.push(FStringTokenPart::Literal(lit));
                }
                return Ok(TokenKind::FString(parts));
            }
            if c == '\n' {
                return Err(format!(
                    "line {line}, col {col}: unterminated string literal"
                ));
            }
            self.advance();
            match c {
                '\\' => {
                    let esc = self.advance().ok_or_else(|| {
                        format!("line {line}, col {col}: unterminated escape sequence in string")
                    })?;
                    match esc {
                        'n' => lit.push('\n'),
                        't' => lit.push('\t'),
                        'r' => lit.push('\r'),
                        '\\' => lit.push('\\'),
                        '"' => lit.push('"'),
                        '0' => lit.push('\0'),
                        other => {
                            return Err(format!(
                                "line {line}, col {col}: unknown escape '\\{other}' in string"
                            ));
                        }
                    }
                }
                '{' => {
                    if self.peek() == Some('{') {
                        self.advance();
                        lit.push('{');
                    } else {
                        has_interpolation = true;
                        if !lit.is_empty() {
                            parts.push(FStringTokenPart::Literal(std::mem::take(&mut lit)));
                        }
                        let expr_line = self.line;
                        let expr_col = self.col;
                        let mut expr_src = String::new();
                        let mut depth = 1usize;
                        let mut in_str = false;
                        while let Some(ec) = self.peek() {
                            if ec == '\n' {
                                return Err(format!(
                                    "line {line}, col {col}: unclosed '{{' in string"
                                ));
                            }
                            self.advance();
                            if in_str {
                                expr_src.push(ec);
                                if ec == '\\' {
                                    if let Some(next) = self.advance() {
                                        expr_src.push(next);
                                    }
                                } else if ec == '"' {
                                    in_str = false;
                                }
                                continue;
                            }
                            match ec {
                                '"' => {
                                    in_str = true;
                                    expr_src.push(ec);
                                }
                                '{' => {
                                    depth += 1;
                                    expr_src.push(ec);
                                }
                                '}' => {
                                    depth -= 1;
                                    if depth == 0 {
                                        break;
                                    }
                                    expr_src.push(ec);
                                }
                                _ => expr_src.push(ec),
                            }
                        }
                        if depth != 0 {
                            return Err(format!(
                                "line {line}, col {col}: unclosed '{{' in string"
                            ));
                        }
                        if expr_src.trim().is_empty() {
                            parts.push(FStringTokenPart::Placeholder {
                                line: expr_line,
                                col: expr_col,
                            });
                        } else {
                            parts.push(FStringTokenPart::Expr {
                                source: expr_src,
                                line: expr_line,
                                col: expr_col,
                            });
                        }
                    }
                }
                '}' => {
                    if self.peek() == Some('}') {
                        self.advance();
                        lit.push('}');
                    } else {
                        return Err(format!(
                            "line {line}, col {col}: unmatched '}}' in string (use '}}}}' for a literal brace)"
                        ));
                    }
                }
                _ => lit.push(c),
            }
        }
        Err(format!(
            "line {line}, col {col}: unterminated string literal"
        ))
    }

    fn scan_number(&mut self, first: char, line: usize, col: usize) -> Result<TokenKind, String> {
        if first == '0'
            && let Some(prefix @ ('x' | 'X' | 'b' | 'B' | 'o' | 'O')) = self.peek()
        {
            self.advance();
            let (radix, label): (u32, &str) = match prefix {
                'x' | 'X' => (16, "hex"),
                'b' | 'B' => (2, "binary"),
                'o' | 'O' => (8, "octal"),
                _ => unreachable!(),
            };
            let mut digits = String::new();
            while let Some(c) = self.peek() {
                if c == '_' {
                    self.advance();
                } else if c.is_ascii_alphanumeric() {
                    if c.to_digit(radix).is_none() {
                        return Err(format!(
                            "line {line}, col {col}: invalid {label} digit '{c}' in integer literal"
                        ));
                    }
                    digits.push(c);
                    self.advance();
                } else {
                    break;
                }
            }
            if digits.is_empty() {
                return Err(format!(
                    "line {line}, col {col}: invalid {label} literal '0{prefix}': expected digits"
                ));
            }
            let value = i64::from_str_radix(&digits, radix).map_err(|_| {
                format!(
                    "line {line}, col {col}: {label} integer literal '0{prefix}{digits}' is too large for 64-bit Int"
                )
            })?;
            return Ok(TokenKind::Int(value));
        }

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

        if let Some(exp @ ('e' | 'E')) = self.peek() {
            is_float = true;
            self.advance();
            text.push(exp);
            if let Some(sign @ ('+' | '-')) = self.peek() {
                self.advance();
                text.push(sign);
            }
            let mut exp_digits = 0usize;
            while let Some(c) = self.peek() {
                if c.is_ascii_digit() {
                    text.push(c);
                    exp_digits += 1;
                    self.advance();
                } else if c == '_' {
                    self.advance();
                } else {
                    break;
                }
            }
            if exp_digits == 0 {
                return Err(format!(
                    "line {line}, col {col}: invalid float literal '{text}': expected exponent digits"
                ));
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
                "dyn" => TokenKind::Dyn,
            "impl" => TokenKind::Impl,
            "const" => TokenKind::Const,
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
        let err = tokenize("let x = $;").unwrap_err();
        assert!(err.contains("line 1, col 9"));
        assert!(err.contains("'$'"));
    }

    #[test]
    fn lexes_scientific_notation_floats() {
        assert_eq!(
            kinds("1e30 1.5e-3 2E+4 1_000e-2"),
            vec![
                TokenKind::Float(1e30),
                TokenKind::Float(1.5e-3),
                TokenKind::Float(2e4),
                TokenKind::Float(10.0),
                TokenKind::Eof,
            ]
        );
        let err = tokenize("1e").unwrap_err();
        assert!(err.contains("expected exponent digits"));
        let err2 = tokenize("1.5E+").unwrap_err();
        assert!(err2.contains("expected exponent digits"));
    }

    #[test]
    fn lexes_hex_binary_octal_and_bitwise_tokens() {
        assert_eq!(
            kinds("0xFF 0Xdead_beef 0b1010_0101 0o755 & | ^ ~ << &= |= ^= <<="),
            vec![
                TokenKind::Int(255),
                TokenKind::Int(0xdead_beef),
                TokenKind::Int(0b1010_0101),
                TokenKind::Int(0o755),
                TokenKind::Amp,
                TokenKind::Pipe,
                TokenKind::Caret,
                TokenKind::Tilde,
                TokenKind::LessLess,
                TokenKind::AmpEqual,
                TokenKind::PipeEqual,
                TokenKind::CaretEqual,
                TokenKind::LessLessEqual,
                TokenKind::Eof,
            ]
        );
        assert!(tokenize("0x").unwrap_err().contains("expected digits"));
        assert!(tokenize("0b102").unwrap_err().contains("invalid binary digit"));
        assert!(tokenize("0o89").unwrap_err().contains("invalid octal digit"));
        assert!(tokenize("0x1G").unwrap_err().contains("invalid hex digit"));
    }

    #[test]
    fn lexes_string_interpolation_placeholders_and_escapes() {
        assert_eq!(
            kinds(r#""Hello {name}, {{x}} = {a + 1}, {}!" "" "{{plain}}""#),
            vec![
                TokenKind::FString(vec![
                    FStringTokenPart::Literal("Hello ".to_string()),
                    FStringTokenPart::Expr {
                        source: "name".to_string(),
                        line: 1,
                        col: 9,
                    },
                    FStringTokenPart::Literal(", {x} = ".to_string()),
                    FStringTokenPart::Expr {
                        source: "a + 1".to_string(),
                        line: 1,
                        col: 25,
                    },
                    FStringTokenPart::Literal(", ".to_string()),
                    FStringTokenPart::Placeholder { line: 1, col: 34 },
                    FStringTokenPart::Literal("!".to_string()),
                ]),
                TokenKind::String(String::new()),
                TokenKind::String("{plain}".to_string()),
                TokenKind::Eof,
            ]
        );
        assert!(tokenize(r#""unclosed {name""#).unwrap_err().contains("unclosed"));
        assert!(tokenize(r#""stray }""#).unwrap_err().contains("unmatched"));
        assert!(tokenize(r#""unterminated"#).unwrap_err().contains("unterminated"));
    }

    #[test]
    fn lexes_backtick_raw_strings() {
        assert_eq!(
            kinds("`{\"ok\": true}` `C:\\Users\\noor` `line1\nline2` ``"),
            vec![
                TokenKind::String("{\"ok\": true}".to_string()),
                TokenKind::String("C:\\Users\\noor".to_string()),
                TokenKind::String("line1\nline2".to_string()),
                TokenKind::String(String::new()),
                TokenKind::Eof,
            ]
        );
        assert!(
            tokenize("`unterminated raw")
                .unwrap_err()
                .contains("unterminated raw string")
        );
    }
}
