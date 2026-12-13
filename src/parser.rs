use crate::{ast::{BinaryOp, Expr, Program, Stmt, UnaryOp}, lexer::{Token, TokenKind}};



pub fn parse(tokens: Vec<Token>) -> Result<Program, String> {
    let mut parser = Parser::new(tokens);
    parser.parse_program()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0}
    }

    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().expect("token stream always ends with Eof"))
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn skip_separators(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline | TokenKind::Semicolon) {
            self.advance();
        }
    }

    fn expect(&mut self, expected: &TokenKind, description: &str) -> Result<Token, String> {
        if &self.peek().kind == expected {
            Ok(self.advance())
        } else {
            let tok = self.peek();
            Err(format!(
                "line {}, col {}: expected {description}, found {:?}",
                tok.line, tok.col, tok.kind
            ))
        }
    }


    fn parse_program(&mut self) -> Result<Program, String> {
        let mut statements = Vec::new();
        self.skip_separators();

        while self.peek().kind != TokenKind::Eof {
            statements.push(self.parse_stmt()?);

            // Every statement must end with a newline, semicolon, or end-of-file.
            if !matches!(
                self.peek().kind,
                TokenKind::Newline | TokenKind::Semicolon | TokenKind::Eof
            ) {
                let tok = self.peek();
                return Err(format!(
                    "line {}, col {}: expected newline or ';' after statement, found {:?}",
                    tok.line, tok.col, tok.kind
                ));
            }
            self.skip_separators();
        }

        Ok(Program { statements })
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        if self.peek().kind == TokenKind::Let {
            self.parse_let_stmt()
        } else {
            let expr = self.parse_expr()?;
            Ok(Stmt::Expr(expr))
        }
    }

    fn parse_let_stmt(&mut self) -> Result<Stmt, String> {
        self.advance(); // consume `let`

        let name = match self.peek().kind.clone() {
            TokenKind::Ident(name) => {
                self.advance();
                name
            }
            other => {
                let tok = self.peek();
                return Err(format!(
                    "line {}, col {}: expected variable name after 'let', found {:?}",
                    tok.line, tok.col, other
                ));
            }
        };

        self.expect(&TokenKind::Equal, "'='")?;
        let value = self.parse_expr()?;

        Ok(Stmt::Let { name, value })
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_equality()
    }

    fn parse_equality(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_comparison()?;

        while matches!(self.peek().kind, TokenKind::EqualEqual | TokenKind::BangEqual) {
            let op = match self.advance().kind {
                TokenKind::EqualEqual => BinaryOp::Eq,
                TokenKind::BangEqual => BinaryOp::Neq,
                _ => unreachable!(),
            };
            let right = self.parse_comparison()?;
            left = Expr::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_term()?;

        while matches!(
            self.peek().kind,
            TokenKind::Less | TokenKind::LessEqual | TokenKind::Greater | TokenKind::GreaterEqual
        ) {
            let op = match self.advance().kind {
                TokenKind::Less => BinaryOp::Lt,
                TokenKind::LessEqual => BinaryOp::Lte,
                TokenKind::Greater => BinaryOp::Gt,
                TokenKind::GreaterEqual => BinaryOp::Gte,
                _ => unreachable!(),
            };
            let right = self.parse_term()?;
            left = Expr::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    fn parse_term(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_factor()?;

        while matches!(self.peek().kind, TokenKind::Plus | TokenKind::Minus) {
            let op = match self.advance().kind {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => unreachable!(),
            };
            let right = self.parse_factor()?;
            left = Expr::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;

        while matches!(
            self.peek().kind,
            TokenKind::Star | TokenKind::Slash | TokenKind::Percent
        ) {
            let op = match self.advance().kind {
                TokenKind::Star => BinaryOp::Mul,
                TokenKind::Slash => BinaryOp::Div,
                TokenKind::Percent => BinaryOp::Mod,
                _ => unreachable!(),
            };
            let right = self.parse_unary()?;
            left = Expr::Binary {
                left: Box::new(left),
                op,
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if matches!(self.peek().kind, TokenKind::Minus | TokenKind::Bang) {
            let op = match self.advance().kind {
                TokenKind::Minus => UnaryOp::Neg,
                TokenKind::Bang => UnaryOp::Not,
                _ => unreachable!(),
            };
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op,
                expr: Box::new(expr),
            });
        }

        self.parse_primary()
    }

   
    fn parse_primary(&mut self) -> Result<Expr, String> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Int(n) => {
                self.advance();
                Ok(Expr::Int(n))
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr::Bool(true))
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr::Bool(false))
            }
            TokenKind::Ident(name) => {
                self.advance();
                Ok(Expr::Var(name))
            }
            TokenKind::LParen => {
                self.advance(); // consume '('
                let inner = self.parse_expr()?;
                self.expect(&TokenKind::RParen, "')'")?;
                Ok(inner)
            }
            other => Err(format!(
                "line {}, col {}: expected expression, found {:?}",
                tok.line, tok.col, other
            )),
        }
    }

}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;

    fn parse_str(src: &str) -> Program {
        let tokens = tokenize(src).expect("lexing failed");
        parse(tokens).expect("parsing failed")
    }

    #[test]
    fn respects_multiplication_precedence() {
        let program = parse_str("10 + 2 * 3");
        let expected = Expr::Binary {
            left: Box::new(Expr::Int(10)),
            op: BinaryOp::Add,
            right: Box::new(Expr::Binary {
                left: Box::new(Expr::Int(2)),
                op: BinaryOp::Mul,
                right: Box::new(Expr::Int(3)),
            }),
        };
        assert_eq!(program.statements, vec![Stmt::Expr(expected)]);
    }

    #[test]
    fn respects_left_associativity_for_subtraction() {
        // 10 - 3 - 2 must parse as (10 - 3) - 2, NOT 10 - (3 - 2)
        let program = parse_str("10 - 3 - 2");
        let expected = Expr::Binary {
            left: Box::new(Expr::Binary {
                left: Box::new(Expr::Int(10)),
                op: BinaryOp::Sub,
                right: Box::new(Expr::Int(3)),
            }),
            op: BinaryOp::Sub,
            right: Box::new(Expr::Int(2)),
        };
        assert_eq!(program.statements, vec![Stmt::Expr(expected)]);
    }

    #[test]
    fn parses_parentheses_and_unary_operators() {
        let program = parse_str("-(10 + 2)");
        let expected = Expr::Unary {
            op: UnaryOp::Neg,
            expr: Box::new(Expr::Binary {
                left: Box::new(Expr::Int(10)),
                op: BinaryOp::Add,
                right: Box::new(Expr::Int(2)),
            }),
        };
        assert_eq!(program.statements, vec![Stmt::Expr(expected)]);
    }

    #[test]
    fn parses_let_statements_and_comments() {
        let program = parse_str("// comment\nlet score = 10 + 2 * 3\nscore == 16");
        assert_eq!(program.statements.len(), 2);
        assert!(matches!(&program.statements[0], Stmt::Let { name, .. } if name == "score"));
        assert!(matches!(&program.statements[1], Stmt::Expr(Expr::Binary { op: BinaryOp::Eq, .. })));
    }

    #[test]
    fn reports_missing_closing_paren() {
        let tokens = tokenize("(1 + 2").unwrap();
        let err = parse(tokens).unwrap_err();
        assert!(err.contains("expected ')'"));
    }
}