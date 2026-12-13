use crate::{
    ast::{
        AssignOp, BinaryOp, Block, CallArg, Expr, ExprKind, FieldDef, Function, ImplBlock, Param,
        ParamMode, Program, Span, Stmt, StructDef, StructFieldInit, TypeRef, UnaryOp,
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
        let mut structs = Vec::new();
        let mut impls = Vec::new();
        let mut functions = Vec::new();

        while self.peek().kind != TokenKind::Eof {
            match self.peek().kind {
                TokenKind::Struct => structs.push(self.parse_struct_def()?),
                TokenKind::Impl => impls.push(self.parse_impl_block()?),
                TokenKind::Fun => functions.push(self.parse_function()?),
                ref other => {
                    let tok = self.peek();
                    return Err(format!(
                        "line {}, col {}: expected top-level 'struct', 'impl', or 'fun', found {:?}",
                        tok.line, tok.col, other
                    ));
                }
            }
        }

        Ok(Program {
            structs,
            impls,
            functions,
        })
    }

    fn parse_struct_def(&mut self) -> Result<StructDef, String> {
        let kw = self.expect(&TokenKind::Struct, "'struct'")?;
        let span = Span {
            line: kw.line,
            col: kw.col,
        };
        let (name, _) = self.expect_ident("struct name")?;
        self.expect(&TokenKind::LBrace, "'{'")?;

        let mut fields = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let field_span = self.span();
            let (field_name, _) = self.expect_ident("field name")?;
            self.expect(&TokenKind::Colon, "':'")?;
            let ty = self.parse_type_ref()?;
            fields.push(FieldDef {
                name: field_name,
                ty,
                span: field_span,
            });

            if self.peek().kind == TokenKind::Comma {
                self.advance();
            } else {
                break;
            }
        }

        self.expect(&TokenKind::RBrace, "'}'")?;
        Ok(StructDef { name, fields, span })
    }

    fn parse_impl_block(&mut self) -> Result<ImplBlock, String> {
        let kw = self.expect(&TokenKind::Impl, "'impl'")?;
        let span = Span {
            line: kw.line,
            col: kw.col,
        };
        let (target, _) = self.expect_ident("struct name after 'impl'")?;
        self.expect(&TokenKind::LBrace, "'{'")?;

        let mut methods = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            methods.push(self.parse_function()?);
        }

        self.expect(&TokenKind::RBrace, "'}'")?;
        Ok(ImplBlock {
            target,
            methods,
            span,
        })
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

        if self.peek().kind == TokenKind::SelfKw {
            self.advance();
            return Ok(Param {
                mode,
                name: "self".to_string(),
                is_self: true,
                ty: None,
                span,
            });
        }

        let (name, _) = self.expect_ident("parameter name")?;
        self.expect(&TokenKind::Colon, "':'")?;
        let ty = self.parse_type_ref()?;
        Ok(Param {
            mode,
            name,
            is_self: false,
            ty: Some(ty),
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
            _ => {
                let span = self.span();
                let expr = self.parse_expr()?;
                if let Some(op) = self.current_assign_op() {
                    self.advance();
                    let value = self.parse_expr()?;
                    self.expect(&TokenKind::Semicolon, "';'")?;
                    Ok(Stmt::Assign {
                        target: expr,
                        op,
                        value,
                        span,
                    })
                } else {
                    self.expect(&TokenKind::Semicolon, "';'")?;
                    Ok(Stmt::Expr { expr, span })
                }
            }
        }
    }

    fn current_assign_op(&self) -> Option<AssignOp> {
        match self.peek().kind {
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
        let cond = self.parse_expr_with_struct(false)?;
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
        let cond = self.parse_expr_with_struct(false)?;
        let body = self.parse_block()?;
        Ok(Stmt::While { cond, body, span })
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_expr_with_struct(true)
    }

    fn parse_expr_with_struct(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        self.parse_or(allow_struct_lit)
    }

    fn parse_or(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        let mut left = self.parse_and(allow_struct_lit)?;

        while self.peek().kind == TokenKind::OrOr {
            let span = left.span;
            self.advance();
            let right = self.parse_and(allow_struct_lit)?;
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

    fn parse_and(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        let mut left = self.parse_equality(allow_struct_lit)?;

        while self.peek().kind == TokenKind::AndAnd {
            let span = left.span;
            self.advance();
            let right = self.parse_equality(allow_struct_lit)?;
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

    fn parse_equality(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        let mut left = self.parse_comparison(allow_struct_lit)?;

        while matches!(self.peek().kind, TokenKind::EqualEqual | TokenKind::BangEqual) {
            let span = left.span;
            let op = match self.advance().kind {
                TokenKind::EqualEqual => BinaryOp::Eq,
                TokenKind::BangEqual => BinaryOp::Neq,
                _ => unreachable!(),
            };
            let right = self.parse_comparison(allow_struct_lit)?;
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

    fn parse_comparison(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        let mut left = self.parse_term(allow_struct_lit)?;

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
            let right = self.parse_term(allow_struct_lit)?;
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

    fn parse_term(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        let mut left = self.parse_factor(allow_struct_lit)?;

        while matches!(self.peek().kind, TokenKind::Plus | TokenKind::Minus) {
            let span = left.span;
            let op = match self.advance().kind {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => unreachable!(),
            };
            let right = self.parse_factor(allow_struct_lit)?;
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

    fn parse_factor(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        let mut left = self.parse_unary(allow_struct_lit)?;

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
            let right = self.parse_unary(allow_struct_lit)?;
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

    fn parse_unary(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        if matches!(self.peek().kind, TokenKind::Minus | TokenKind::Bang) {
            let span = self.span();
            let op = match self.advance().kind {
                TokenKind::Minus => UnaryOp::Neg,
                TokenKind::Bang => UnaryOp::Not,
                _ => unreachable!(),
            };
            let expr = self.parse_unary(allow_struct_lit)?;
            return Ok(Expr {
                kind: ExprKind::Unary {
                    op,
                    expr: Box::new(expr),
                },
                span,
            });
        }

        self.parse_postfix(allow_struct_lit)
    }

    fn parse_postfix(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        let mut expr = self.parse_primary(allow_struct_lit)?;

        while self.peek().kind == TokenKind::Dot {
            let span = expr.span;
            self.advance(); // consume '.'
            let (member, _) = self.expect_ident("field or method name after '.'")?;
            if self.peek().kind == TokenKind::LParen {
                let args = self.parse_call_args()?;
                expr = Expr {
                    kind: ExprKind::MethodCall {
                        receiver: Box::new(expr),
                        method: member,
                        args,
                    },
                    span,
                };
            } else {
                expr = Expr {
                    kind: ExprKind::FieldAccess {
                        base: Box::new(expr),
                        field: member,
                    },
                    span,
                };
            }
        }

        Ok(expr)
    }

    fn parse_primary(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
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
            TokenKind::SelfKw => {
                self.advance();
                Ok(Expr {
                    kind: ExprKind::Var("self".to_string()),
                    span,
                })
            }
            TokenKind::Ident(name) => {
                self.advance();
                if self.peek().kind == TokenKind::LParen {
                    let args = self.parse_call_args()?;
                    Ok(Expr {
                        kind: ExprKind::Call { callee: name, args },
                        span,
                    })
                } else if allow_struct_lit && self.peek().kind == TokenKind::LBrace {
                    self.parse_struct_lit(name, span)
                } else {
                    Ok(Expr {
                        kind: ExprKind::Var(name),
                        span,
                    })
                }
            }
            TokenKind::LParen => {
                self.advance();
                let inner = self.parse_expr_with_struct(true)?;
                self.expect(&TokenKind::RParen, "')'")?;
                Ok(inner)
            }
            other => Err(format!(
                "line {}, col {}: expected expression, found {:?}",
                tok.line, tok.col, other
            )),
        }
    }

    fn parse_call_args(&mut self) -> Result<Vec<CallArg>, String> {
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
        Ok(args)
    }

    fn parse_struct_lit(&mut self, name: String, span: Span) -> Result<Expr, String> {
        self.expect(&TokenKind::LBrace, "'{'")?;
        let mut fields = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let field_span = self.span();
            let (field_name, _) = self.expect_ident("field name")?;
            self.expect(&TokenKind::Colon, "':'")?;
            let value = self.parse_expr()?;
            fields.push(StructFieldInit {
                name: field_name,
                value,
                span: field_span,
            });
            if self.peek().kind == TokenKind::Comma {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(&TokenKind::RBrace, "'}'")?;
        Ok(Expr {
            kind: ExprKind::StructLit { name, fields },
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
    fn parses_structs_impls_and_field_assignments() {
        let program = parse_str(
            r#"
            struct Point {
                x: Int,
                y: Int,
            }

            impl Point {
                fun origin() Point {
                    return Point { x: 0, y: 0, };
                }

                fun shift(mut self, dx: Int) {
                    self.x += dx;
                }
            }

            fun main() {
                let mut p = Point.origin();
                if p.x == 0 {
                    p.shift(5);
                }
            }
            "#,
        );
        assert_eq!(program.structs.len(), 1);
        assert_eq!(program.structs[0].fields.len(), 2);
        assert_eq!(program.impls.len(), 1);
        assert_eq!(program.impls[0].methods.len(), 2);
        assert!(program.impls[0].methods[1].params[0].is_self);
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
