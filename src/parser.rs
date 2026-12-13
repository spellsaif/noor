use crate::{
    ast::{
        AssignOp, BinaryOp, Block, CallArg, Expr, ExprKind, Function, Param, ParamMode, Program,
        Span, Stmt, TypeRef, UnaryOp,
    },
    lexer::{Token, TokenKind},
};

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
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().expect("token stream always ends with Eof"))
    }

    fn peek_next(&self) -> &Token {
        self.tokens
            .get(self.pos + 1)
            .unwrap_or_else(|| self.tokens.last().expect("token stream always ends with Eof"))
    }

    fn span(&self) -> Span {
        let tok = self.peek();
        Span {
            line: tok.line,
            col: tok.col,
        }
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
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

    fn expect_ident(&mut self, description: &str) -> Result<(String, Span), String> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Ident(name) => {
                self.advance();
                Ok((
                    name,
                    Span {
                        line: tok.line,
                        col: tok.col,
                    },
                ))
            }
            other => Err(format!(
                "line {}, col {}: expected {description}, found {:?}",
                tok.line, tok.col, other
            )),
        }
    }

    fn parse_program(&mut self) -> Result<Program, String> {
        let mut functions = Vec::new();
        while self.peek().kind != TokenKind::Eof {
            functions.push(self.parse_function()?);
        }
        Ok(Program { functions })
    }

    fn parse_function(&mut self) -> Result<Function, String> {
        let fn_tok = self.expect(&TokenKind::Fun, "'fun'")?;
        let span = Span {
            line: fn_tok.line,
            col: fn_tok.col,
        };
        let (name, _) = self.expect_ident("function name")?;
        self.expect(&TokenKind::LParen, "'('")?;

        let mut params = Vec::new();
        if self.peek().kind != TokenKind::RParen {
            loop {
                params.push(self.parse_param()?);
                if self.peek().kind == TokenKind::Comma {
                    self.advance();
                    if self.peek().kind == TokenKind::RParen {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        self.expect(&TokenKind::RParen, "')'")?;

        let return_type = if self.peek().kind == TokenKind::LBrace {
            None
        } else {
            Some(self.parse_type_ref()?)
        };

        let body = self.parse_block()?;
        Ok(Function {
            name,
            params,
            return_type,
            body,
            span,
        })
    }

    fn parse_param(&mut self) -> Result<Param, String> {
        let span = self.span();
        let mode = match self.peek().kind {
            TokenKind::In => {
                self.advance();
                ParamMode::In
            }
            TokenKind::Mut => {
                self.advance();
                ParamMode::Mut
            }
            _ => ParamMode::In,
        };

        let (name, _) = self.expect_ident("parameter name")?;
        self.expect(&TokenKind::Colon, "':'")?;
        let ty = self.parse_type_ref()?;
        Ok(Param {
            mode,
            name,
            ty,
            span,
        })
    }

    fn parse_type_ref(&mut self) -> Result<TypeRef, String> {
        let (name, span) = self.expect_ident("type name")?;
        Ok(TypeRef { name, span })
    }

    fn parse_block(&mut self) -> Result<Block, String> {
        self.expect(&TokenKind::LBrace, "'{'")?;
        let mut statements = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            statements.push(self.parse_stmt()?);
        }
        self.expect(&TokenKind::RBrace, "'}'")?;
        Ok(Block { statements })
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        match self.peek().kind {
            TokenKind::Let => self.parse_let_stmt(),
            TokenKind::Return => self.parse_return_stmt(),
            TokenKind::If => self.parse_if_stmt(),
            TokenKind::While => self.parse_while_stmt(),
            TokenKind::Break => {
                let span = self.span();
                self.advance();
                self.expect(&TokenKind::Semicolon, "';' after 'break'")?;
                Ok(Stmt::Break { span })
            }
            TokenKind::Continue => {
                let span = self.span();
                self.advance();
                self.expect(&TokenKind::Semicolon, "';' after 'continue'")?;
                Ok(Stmt::Continue { span })
            }
            TokenKind::Ident(_) if self.peek_assign_op().is_some() => self.parse_assign_stmt(),
            _ => {
                let span = self.span();
                let expr = self.parse_expr()?;
                self.expect(&TokenKind::Semicolon, "';'")?;
                Ok(Stmt::Expr { expr, span })
            }
        }
    }

    fn peek_assign_op(&self) -> Option<AssignOp> {
        match self.peek_next().kind {
            TokenKind::Equal => Some(AssignOp::Assign),
            TokenKind::PlusEqual => Some(AssignOp::AddAssign),
            TokenKind::MinusEqual => Some(AssignOp::SubAssign),
            TokenKind::StarEqual => Some(AssignOp::MulAssign),
            TokenKind::SlashEqual => Some(AssignOp::DivAssign),
            TokenKind::PercentEqual => Some(AssignOp::ModAssign),
            _ => None,
        }
    }

    fn parse_let_stmt(&mut self) -> Result<Stmt, String> {
        let span = self.span();
        self.advance(); // consume `let`

        let mutable = if self.peek().kind == TokenKind::Mut {
            self.advance();
            true
        } else {
            false
        };

        let (name, _) = self.expect_ident("variable name after 'let'")?;

        let ty = if self.peek().kind == TokenKind::Colon {
            self.advance();
            Some(self.parse_type_ref()?)
        } else {
            None
        };

        self.expect(&TokenKind::Equal, "'='")?;
        let value = self.parse_expr()?;
        self.expect(&TokenKind::Semicolon, "';'")?;

        Ok(Stmt::Let {
            mutable,
            name,
            ty,
            value,
            span,
        })
    }

    fn parse_assign_stmt(&mut self) -> Result<Stmt, String> {
        let op = self.peek_assign_op().expect("checked by caller");
        let (name, span) = self.expect_ident("variable name")?;
        self.advance(); // consume assignment operator
        let value = self.parse_expr()?;
        self.expect(&TokenKind::Semicolon, "';'")?;
        Ok(Stmt::Assign {
            name,
            op,
            value,
            span,
        })
    }

    fn parse_return_stmt(&mut self) -> Result<Stmt, String> {
        let span = self.span();
        self.advance(); // consume `return`
        let value = if self.peek().kind == TokenKind::Semicolon {
            None
        } else {
            Some(self.parse_expr()?)
        };
        self.expect(&TokenKind::Semicolon, "';'")?;
        Ok(Stmt::Return { value, span })
    }

    fn parse_if_stmt(&mut self) -> Result<Stmt, String> {
        let span = self.span();
        self.advance(); // consume `if`
        let cond = self.parse_expr()?;
        let then_block = self.parse_block()?;

        let else_block = if self.peek().kind == TokenKind::Else {
            self.advance();
            if self.peek().kind == TokenKind::If {
                let nested_if = self.parse_if_stmt()?;
                Some(Block {
                    statements: vec![nested_if],
                })
            } else {
                Some(self.parse_block()?)
            }
        } else {
            None
        };

        Ok(Stmt::If {
            cond,
            then_block,
            else_block,
            span,
        })
    }

    fn parse_while_stmt(&mut self) -> Result<Stmt, String> {
        let span = self.span();
        self.advance(); // consume `while`
        let cond = self.parse_expr()?;
        let body = self.parse_block()?;
        Ok(Stmt::While { cond, body, span })
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and()?;

        while self.peek().kind == TokenKind::OrOr {
            let span = left.span;
            self.advance();
            let right = self.parse_and()?;
            left = Expr {
                kind: ExprKind::Binary {
                    left: Box::new(left),
                    op: BinaryOp::Or,
                    right: Box::new(right),
                },
                span,
            };
        }

        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_equality()?;

        while self.peek().kind == TokenKind::AndAnd {
            let span = left.span;
            self.advance();
            let right = self.parse_equality()?;
            left = Expr {
                kind: ExprKind::Binary {
                    left: Box::new(left),
                    op: BinaryOp::And,
                    right: Box::new(right),
                },
                span,
            };
        }

        Ok(left)
    }

    fn parse_equality(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_comparison()?;

        while matches!(self.peek().kind, TokenKind::EqualEqual | TokenKind::BangEqual) {
            let span = left.span;
            let op = match self.advance().kind {
                TokenKind::EqualEqual => BinaryOp::Eq,
                TokenKind::BangEqual => BinaryOp::Neq,
                _ => unreachable!(),
            };
            let right = self.parse_comparison()?;
            left = Expr {
                kind: ExprKind::Binary {
                    left: Box::new(left),
                    op,
                    right: Box::new(right),
                },
                span,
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
            let span = left.span;
            let op = match self.advance().kind {
                TokenKind::Less => BinaryOp::Lt,
                TokenKind::LessEqual => BinaryOp::Lte,
                TokenKind::Greater => BinaryOp::Gt,
                TokenKind::GreaterEqual => BinaryOp::Gte,
                _ => unreachable!(),
            };
            let right = self.parse_term()?;
            left = Expr {
                kind: ExprKind::Binary {
                    left: Box::new(left),
                    op,
                    right: Box::new(right),
                },
                span,
            };
        }

        Ok(left)
    }

    fn parse_term(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_factor()?;

        while matches!(self.peek().kind, TokenKind::Plus | TokenKind::Minus) {
            let span = left.span;
            let op = match self.advance().kind {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => unreachable!(),
            };
            let right = self.parse_factor()?;
            left = Expr {
                kind: ExprKind::Binary {
                    left: Box::new(left),
                    op,
                    right: Box::new(right),
                },
                span,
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
            let span = left.span;
            let op = match self.advance().kind {
                TokenKind::Star => BinaryOp::Mul,
                TokenKind::Slash => BinaryOp::Div,
                TokenKind::Percent => BinaryOp::Mod,
                _ => unreachable!(),
            };
            let right = self.parse_unary()?;
            left = Expr {
                kind: ExprKind::Binary {
                    left: Box::new(left),
                    op,
                    right: Box::new(right),
                },
                span,
            };
        }

        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if matches!(self.peek().kind, TokenKind::Minus | TokenKind::Bang) {
            let span = self.span();
            let op = match self.advance().kind {
                TokenKind::Minus => UnaryOp::Neg,
                TokenKind::Bang => UnaryOp::Not,
                _ => unreachable!(),
            };
            let expr = self.parse_unary()?;
            return Ok(Expr {
                kind: ExprKind::Unary {
                    op,
                    expr: Box::new(expr),
                },
                span,
            });
        }

        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        let tok = self.peek().clone();
        let span = Span {
            line: tok.line,
            col: tok.col,
        };
        match tok.kind {
            TokenKind::Int(n) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Int(n),
                    span,
                })
            }
            TokenKind::Float(f) => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Float(f),
                    span,
                })
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Bool(true),
                    span,
                })
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Bool(false),
                    span,
                })
            }
            TokenKind::Ident(name) => {
                self.advance();
                if self.peek().kind == TokenKind::LParen {
                    self.parse_call(name, span)
                } else {
                    Ok(Expr {
                        kind: ExprKind::Var(name),
                        span,
                    })
                }
            }
            TokenKind::LParen => {
                self.advance();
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

    fn parse_call(&mut self, callee: String, span: Span) -> Result<Expr, String> {
        self.expect(&TokenKind::LParen, "'('")?;
        let mut args = Vec::new();
        if self.peek().kind != TokenKind::RParen {
            loop {
                let arg_span = self.span();
                let is_mut = if self.peek().kind == TokenKind::Mut {
                    self.advance();
                    true
                } else {
                    false
                };
                let expr = self.parse_expr()?;
                args.push(CallArg {
                    is_mut,
                    expr,
                    span: arg_span,
                });

                if self.peek().kind == TokenKind::Comma {
                    self.advance();
                    if self.peek().kind == TokenKind::RParen {
                        break;
                    }
                } else {
                    break;
                }
            }
        }
        self.expect(&TokenKind::RParen, "')'")?;
        Ok(Expr {
            kind: ExprKind::Call { callee, args },
            span,
        })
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
    fn parses_function_with_in_and_mut_params() {
        let program = parse_str(
            "fun sum(in x: Int, mut y: Int) Int {\n    y += x;\n    return y;\n}",
        );
        assert_eq!(program.functions.len(), 1);
        let f = &program.functions[0];
        assert_eq!(f.name, "sum");
        assert_eq!(f.params.len(), 2);
        assert_eq!(f.params[0].mode, ParamMode::In);
        assert_eq!(f.params[1].mode, ParamMode::Mut);
        assert_eq!(f.return_type.as_ref().unwrap().name, "Int");
        assert_eq!(f.body.statements.len(), 2);
    }

    #[test]
    fn respects_operator_precedence_and_associativity() {
        let program = parse_str("fun main() { let x = 10 - 3 - 2 * 4; }");
        let Stmt::Let { value, .. } = &program.functions[0].body.statements[0] else {
            panic!("expected let");
        };
        assert!(matches!(
            value.kind,
            ExprKind::Binary {
                op: BinaryOp::Sub,
                ..
            }
        ));
    }

    #[test]
    fn parses_if_else_and_while() {
        let program = parse_str(
            "fun main() {\n\
                let mut i = 0;\n\
                while i < 5 {\n\
                    if i == 2 {\n\
                        i += 2;\n\
                    } else {\n\
                        i += 1;\n\
                    }\n\
                }\n\
            }",
        );
        assert_eq!(program.functions[0].body.statements.len(), 2);
        assert!(matches!(
            program.functions[0].body.statements[1],
            Stmt::While { .. }
        ));
    }

    #[test]
    fn reports_missing_semicolon() {
        let tokens = tokenize("fun main() { let x = 1 }").unwrap();
        let err = parse(tokens).unwrap_err();
        assert!(err.contains("expected ';'"));
    }
}
