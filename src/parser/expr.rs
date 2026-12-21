use super::*;

impl Parser {
    pub(super) fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_expr_with_struct(true)
    }

    pub(super) fn parse_expr_with_struct(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        let start = self.parse_coalesce(allow_struct_lit)?;
        if self.peek().kind == TokenKind::DotDot {
            let span = start.span;
            self.advance();
            let end = self.parse_coalesce(allow_struct_lit)?;
            return Ok(Expr {
                kind: ExprKind::Range {
                    start: Box::new(start),
                    end: Box::new(end),
                },
                span,
            });
        }
        Ok(start)
    }

    fn parse_coalesce(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        let left = self.parse_or(allow_struct_lit)?;

        if self.peek().kind == TokenKind::QuestionQuestion {
            let span = left.span;
            self.advance();
            let right = self.parse_coalesce(allow_struct_lit)?;
            return Ok(Expr {
                kind: ExprKind::NullCoalesce {
                    expr: Box::new(left),
                    fallback: Box::new(right),
                },
                span,
            });
        }

        Ok(left)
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
        let mut left = self.parse_bitor(allow_struct_lit)?;

        while matches!(
            self.peek().kind,
            TokenKind::Less | TokenKind::LessEqual | TokenKind::Greater | TokenKind::GreaterEqual
        ) {
            if self.is_adjacent_shr() || self.is_adjacent_shr_assign() {
                break;
            }
            let span = left.span;
            let op = match self.advance().kind {
                TokenKind::Less => BinaryOp::Lt,
                TokenKind::LessEqual => BinaryOp::Lte,
                TokenKind::Greater => BinaryOp::Gt,
                TokenKind::GreaterEqual => BinaryOp::Gte,
                _ => unreachable!(),
            };
            let right = self.parse_bitor(allow_struct_lit)?;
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

    pub(super) fn is_adjacent_shr(&self) -> bool {
        if let (Some(t0), Some(t1)) = (self.tokens.get(self.pos), self.tokens.get(self.pos + 1)) {
            t0.kind == TokenKind::Greater
                && t1.kind == TokenKind::Greater
                && t0.line == t1.line
                && t1.col == t0.col + 1
        } else {
            false
        }
    }

    pub(super) fn is_adjacent_shr_assign(&self) -> bool {
        if let (Some(t0), Some(t1)) = (self.tokens.get(self.pos), self.tokens.get(self.pos + 1)) {
            t0.kind == TokenKind::Greater
                && t1.kind == TokenKind::GreaterEqual
                && t0.line == t1.line
                && t1.col == t0.col + 1
        } else {
            false
        }
    }

    fn parse_bitor(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        let mut left = self.parse_bitxor(allow_struct_lit)?;

        while self.peek().kind == TokenKind::Pipe {
            let span = left.span;
            self.advance();
            let right = self.parse_bitxor(allow_struct_lit)?;
            left = Expr {
                kind: ExprKind::Binary {
                    left: Box::new(left),
                    op: BinaryOp::BitOr,
                    right: Box::new(right),
                },
                span,
            };
        }

        Ok(left)
    }

    fn parse_bitxor(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        let mut left = self.parse_bitand(allow_struct_lit)?;

        while self.peek().kind == TokenKind::Caret {
            let span = left.span;
            self.advance();
            let right = self.parse_bitand(allow_struct_lit)?;
            left = Expr {
                kind: ExprKind::Binary {
                    left: Box::new(left),
                    op: BinaryOp::BitXor,
                    right: Box::new(right),
                },
                span,
            };
        }

        Ok(left)
    }

    fn parse_bitand(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        let mut left = self.parse_shift(allow_struct_lit)?;

        while self.peek().kind == TokenKind::Amp {
            let span = left.span;
            self.advance();
            let right = self.parse_shift(allow_struct_lit)?;
            left = Expr {
                kind: ExprKind::Binary {
                    left: Box::new(left),
                    op: BinaryOp::BitAnd,
                    right: Box::new(right),
                },
                span,
            };
        }

        Ok(left)
    }

    fn parse_shift(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        let mut left = self.parse_term(allow_struct_lit)?;

        loop {
            let op = if self.peek().kind == TokenKind::LessLess {
                self.advance();
                BinaryOp::Shl
            } else if self.is_adjacent_shr() {
                self.advance();
                self.advance();
                BinaryOp::Shr
            } else {
                break;
            };
            let span = left.span;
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
        let mut left = self.parse_cast(allow_struct_lit)?;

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
            let right = self.parse_cast(allow_struct_lit)?;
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

    fn parse_cast(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        let mut left = self.parse_unary(allow_struct_lit)?;
        while self.peek().kind == TokenKind::As {
            let span = left.span;
            self.advance();
            let target = self.parse_type_ref()?;
            left = Expr {
                kind: ExprKind::Cast {
                    expr: Box::new(left),
                    target,
                },
                span,
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
        if self.peek().kind == TokenKind::Move && !matches!(self.tokens.get(self.pos + 1).map(|t| &t.kind), Some(TokenKind::Fun)) {
            let span = self.span();
            self.advance();
            let expr = self.parse_postfix(allow_struct_lit)?;
            return Ok(Expr {
                kind: ExprKind::Move {
                    expr: Box::new(expr),
                },
                span,
            });
        }
        if matches!(
            self.peek().kind,
            TokenKind::Minus | TokenKind::Bang | TokenKind::Tilde
        ) {
            let span = self.span();
            let op = match self.advance().kind {
                TokenKind::Minus => UnaryOp::Neg,
                TokenKind::Bang => UnaryOp::Not,
                TokenKind::Tilde => UnaryOp::BitNot,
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
        if self.peek().kind == TokenKind::Wait {
            let wt = self.advance();
            let inner = self.parse_postfix_inner(allow_struct_lit, false)?;
            let expr = Expr {
                kind: ExprKind::Await {
                    expr: Box::new(inner),
                },
                span: Span {
                    line: wt.line,
                    col: wt.col,
                },
            };
            return self.continue_postfix(expr, Vec::new(), allow_struct_lit, true);
        }
        self.parse_postfix_inner(allow_struct_lit, true)
    }

    fn parse_postfix_inner(&mut self, allow_struct_lit: bool, allow_try: bool) -> Result<Expr, String> {
        let (expr, pending_recv_type_args) = self.parse_primary(allow_struct_lit)?;
        self.continue_postfix(expr, pending_recv_type_args, allow_struct_lit, allow_try)
    }

    fn continue_postfix(
        &mut self,
        mut expr: Expr,
        mut pending_recv_type_args: Vec<TypeRef>,
        allow_struct_lit: bool,
        allow_try: bool,
    ) -> Result<Expr, String> {
        while matches!(self.peek().kind, TokenKind::Dot | TokenKind::LBracket)
            || (allow_try && self.peek().kind == TokenKind::Question)
        {
            let span = expr.span;
            if allow_try && self.peek().kind == TokenKind::Question {
                pending_recv_type_args.clear();
                self.advance();
                expr = Expr {
                    kind: ExprKind::Try {
                        expr: Box::new(expr),
                    },
                    span,
                };
                continue;
            }
            if self.peek().kind == TokenKind::LBracket {
                pending_recv_type_args.clear();
                self.advance(); // consume '['
                let index = self.parse_expr()?;
                self.expect(&TokenKind::RBracket, "']'")?;
                expr = Expr {
                    kind: ExprKind::Index {
                        base: Box::new(expr),
                        index: Box::new(index),
                    },
                    span,
                };
                continue;
            }
            self.advance(); // consume '.'
            let member = match self.peek().kind {
                TokenKind::With => {
                    self.advance();
                    "with".to_string()
                }
                TokenKind::Spawn => {
                    self.advance();
                    "spawn".to_string()
                }
                TokenKind::Scope => {
                    self.advance();
                    "scope".to_string()
                }
                _ => {
                    let (name, _) = self.expect_ident("field, variant, or method name after '.'")?;
                    name
                }
            };

            let saved = self.pos;
            let member_type_args = if self.peek().kind == TokenKind::Less {
                if let Some(args) = self.try_parse_type_args() {
                    if self.peek().kind == TokenKind::LParen
                        || self.peek().kind == TokenKind::Dot
                        || (allow_struct_lit
                            && matches!(expr.kind, ExprKind::Var(_))
                            && self.peek().kind == TokenKind::LBrace)
                    {
                        args
                    } else {
                        self.pos = saved;
                        Vec::new()
                    }
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };

            if self.peek().kind == TokenKind::LParen {
                let args = self.parse_call_args()?;
                expr = Expr {
                    kind: ExprKind::MethodCall {
                        receiver: Box::new(expr),
                        receiver_type_args: std::mem::take(&mut pending_recv_type_args),
                        method: member,
                        type_args: member_type_args,
                        args,
                    },
                    span,
                };
            } else if allow_struct_lit
                && matches!(expr.kind, ExprKind::Var(_))
                && pending_recv_type_args.is_empty()
                && self.peek().kind == TokenKind::LBrace
            {
                let ExprKind::Var(mod_name) = expr.kind else {
                    unreachable!();
                };
                expr = self.parse_struct_lit(format!("{mod_name}.{member}"), member_type_args, span)?;
            } else if !member_type_args.is_empty() && self.peek().kind == TokenKind::Dot {
                pending_recv_type_args = member_type_args;
                expr = Expr {
                    kind: ExprKind::FieldAccess {
                        base: Box::new(expr),
                        field: member,
                    },
                    span,
                };
            } else {
                pending_recv_type_args.clear();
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

    fn parse_if_expr(&mut self) -> Result<Expr, String> {
        let span = self.span();
        self.advance(); // consume `if`
        let cond = self.parse_expr_with_struct(false)?;
        self.expect(&TokenKind::LBrace, "'{' after `if` condition")?;
        let then_expr = self.parse_expr()?;
        self.expect(&TokenKind::RBrace, "'}' after `if` expression branch")?;
        self.expect(&TokenKind::Else, "'else' in `if` expression")?;
        let else_expr = if self.peek().kind == TokenKind::If {
            self.parse_if_expr()?
        } else {
            self.expect(&TokenKind::LBrace, "'{' after `else` in `if` expression")?;
            let e = self.parse_expr()?;
            self.expect(&TokenKind::RBrace, "'}' after `else` expression branch")?;
            e
        };
        Ok(Expr {
            kind: ExprKind::IfExpr {
                cond: Box::new(cond),
                then_expr: Box::new(then_expr),
                else_expr: Box::new(else_expr),
            },
            span,
        })
    }

    fn parse_match_expr(&mut self) -> Result<Expr, String> {
        let span = self.span();
        self.advance(); // consume `match`
        let expr = self.parse_expr_with_struct(false)?;
        self.expect(&TokenKind::LBrace, "'{'")?;

        let mut arms = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            self.expect(&TokenKind::Case, "'case' in match expression arm")?;
            let arm_span = self.span();
            let pattern = self.parse_pattern()?;
            let guard = if self.peek().kind == TokenKind::If {
                self.advance();
                Some(self.parse_expr_with_struct(false)?)
            } else {
                None
            };
            self.expect(&TokenKind::LBrace, "'{' after match expression pattern")?;
            let mut stmts = Vec::new();
            let mut value = None;
            while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
                if matches!(
                    self.peek().kind,
                    TokenKind::Let
                        | TokenKind::Mut
                        | TokenKind::Return
                        | TokenKind::Break
                        | TokenKind::Continue
                        | TokenKind::While
                        | TokenKind::For
                        | TokenKind::With
                        | TokenKind::Scope
                        | TokenKind::Spawn
                        | TokenKind::Unsafe
                ) {
                    stmts.push(self.parse_stmt()?);
                    continue;
                }
                let expr_span = self.span();
                let arm_expr = self.parse_expr()?;
                if self.peek().kind == TokenKind::RBrace {
                    value = Some(arm_expr);
                    break;
                }
                if let Some(op) = self.consume_assign_op() {
                    let rhs = self.parse_expr()?;
                    self.expect(&TokenKind::Semicolon, "';'")?;
                    stmts.push(Stmt::Assign {
                        target: arm_expr,
                        op,
                        value: rhs,
                        span: expr_span,
                    });
                } else {
                    self.expect(&TokenKind::Semicolon, "';' or '}' in match expression arm")?;
                    stmts.push(Stmt::Expr {
                        expr: arm_expr,
                        span: expr_span,
                    });
                }
            }
            self.expect(&TokenKind::RBrace, "'}' after match expression arm")?;
            arms.push(crate::ast::MatchExprArm {
                pattern,
                guard,
                stmts,
                value,
                span: arm_span,
            });
        }

        self.expect(&TokenKind::RBrace, "'}'")?;
        Ok(Expr {
            kind: ExprKind::MatchExpr {
                expr: Box::new(expr),
                arms,
            },
            span,
        })
    }

    fn parse_primary(&mut self, allow_struct_lit: bool) -> Result<(Expr, Vec<TypeRef>), String> {
        let tok = self.peek().clone();
        let span = Span {
            line: tok.line,
            col: tok.col,
        };
        match tok.kind {
            TokenKind::Int(n) => {
                self.advance();
                Ok((
                    Expr {
                        kind: ExprKind::Int(n),
                        span,
                    },
                    Vec::new(),
                ))
            }
            TokenKind::Float(f) => {
                self.advance();
                Ok((
                    Expr {
                        kind: ExprKind::Float(f),
                        span,
                    },
                    Vec::new(),
                ))
            }
            TokenKind::If => {
                let expr = self.parse_if_expr()?;
                Ok((expr, Vec::new()))
            }
            TokenKind::Match => {
                let expr = self.parse_match_expr()?;
                Ok((expr, Vec::new()))
            }
            TokenKind::True => {
                self.advance();
                Ok((
                    Expr {
                        kind: ExprKind::Bool(true),
                        span,
                    },
                    Vec::new(),
                ))
            }
            TokenKind::False => {
                self.advance();
                Ok((
                    Expr {
                        kind: ExprKind::Bool(false),
                        span,
                    },
                    Vec::new(),
                ))
            }
            TokenKind::String(s) => {
                self.advance();
                Ok((
                    Expr {
                        kind: ExprKind::String(s),
                        span,
                    },
                    Vec::new(),
                ))
            }
            TokenKind::FString(raw_parts) => {
                self.advance();
                let mut parts = Vec::with_capacity(raw_parts.len());
                for part in raw_parts {
                    match part {
                        crate::lexer::FStringTokenPart::Literal(s) => {
                            parts.push(crate::ast::FStringPart::Literal(s));
                        }
                        crate::lexer::FStringTokenPart::Placeholder { line, col } => {
                            parts.push(crate::ast::FStringPart::Placeholder(Span { line, col }));
                        }
                        crate::lexer::FStringTokenPart::Expr { source, line, col } => {
                            let mut sub_tokens = crate::lexer::tokenize(&source).map_err(|e| {
                                format!("line {line}, col {col}: invalid string interpolation expression: {e}")
                            })?;
                            for tok in &mut sub_tokens {
                                if tok.line == 1 {
                                    tok.col = col + tok.col.saturating_sub(1);
                                }
                                tok.line = line + tok.line.saturating_sub(1);
                            }
                            let mut sub_parser = Parser::new(sub_tokens);
                            let expr = sub_parser.parse_expr()?;
                            if sub_parser.peek().kind != TokenKind::Eof {
                                let t = sub_parser.peek();
                                return Err(format!(
                                    "line {}, col {}: unexpected token '{:?}' in string interpolation",
                                    t.line, t.col, t.kind
                                ));
                            }
                            parts.push(crate::ast::FStringPart::Expr(expr));
                        }
                    }
                }
                Ok((
                    Expr {
                        kind: ExprKind::FString { parts },
                        span,
                    },
                    Vec::new(),
                ))
            }
            TokenKind::LBracket => {
                self.advance(); // consume '['
                let mut items = Vec::new();
                while !matches!(self.peek().kind, TokenKind::RBracket | TokenKind::Eof) {
                    items.push(self.parse_expr()?);
                    if self.peek().kind == TokenKind::Comma {
                        self.advance();
                    } else {
                        break;
                    }
                }
                self.expect(&TokenKind::RBracket, "']'")?;
                Ok((
                    Expr {
                        kind: ExprKind::ListLit { items },
                        span,
                    },
                    Vec::new(),
                ))
            }
            TokenKind::Fun | TokenKind::Move => {
                let is_owned_closure = if self.peek().kind == TokenKind::Move {
                    self.advance(); // consume 'move'
                    self.expect(&TokenKind::Fun, "'fun' after 'move' in closure expression")?;
                    true
                } else {
                    self.advance(); // consume 'fun'
                    false
                };
                self.expect(&TokenKind::LParen, "'(' after 'fun'")?;
                let mut params = Vec::new();
                while !matches!(self.peek().kind, TokenKind::RParen | TokenKind::Eof) {
                    let p_span = self.span();
                    let mode = match self.peek().kind {
                        TokenKind::In => {
                            self.advance();
                            ParamMode::In
                        }
                        TokenKind::Mut => {
                            self.advance();
                            ParamMode::Mut
                        }
                        TokenKind::Move => {
                            self.advance();
                            ParamMode::Move
                        }
                        _ => ParamMode::In,
                    };
                    let (p_name, _) = self.expect_ident("parameter name")?;
                    let p_ty = if self.peek().kind == TokenKind::Colon {
                        self.advance();
                        Some(self.parse_type_ref()?)
                    } else {
                        None
                    };
                    params.push(CallbackParam {
                        mode,
                        name: p_name,
                        ty: p_ty,
                        span: p_span,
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
                self.expect(&TokenKind::RParen, "')'")?;
                let return_type = if is_owned_closure
                    && !matches!(self.peek().kind, TokenKind::LBrace | TokenKind::FatArrow)
                {
                    Some(Box::new(self.parse_type_ref()?))
                } else {
                    None
                };
                let (body, arrow_expr) = if self.peek().kind == TokenKind::FatArrow {
                    self.advance();
                    (Block { statements: Vec::new() }, Some(Box::new(self.parse_expr()?)))
                } else {
                    (self.parse_block()?, None)
                };
                let kind = if is_owned_closure {
                    ExprKind::Closure {
                        params,
                        return_type,
                        body,
                        arrow_expr,
                    }
                } else {
                    ExprKind::Callback {
                        params,
                        body,
                        arrow_expr,
                    }
                };
                Ok((Expr { kind, span }, Vec::new()))
            }
            TokenKind::SelfKw => {
                self.advance();
                Ok((
                    Expr {
                        kind: ExprKind::Var("self".to_string()),
                        span,
                    },
                    Vec::new(),
                ))
            }
            TokenKind::Ident(name) => {
                self.advance();
                let saved = self.pos;
                let type_args = if self.peek().kind == TokenKind::Less {
                    if let Some(args) = self.try_parse_type_args() {
                        let valid_follow = matches!(
                            self.peek().kind,
                            TokenKind::LParen | TokenKind::Dot
                        ) || (allow_struct_lit
                            && self.peek().kind == TokenKind::LBrace);
                        if valid_follow {
                            args
                        } else {
                            self.pos = saved;
                            Vec::new()
                        }
                    } else {
                        Vec::new()
                    }
                } else {
                    Vec::new()
                };

                if self.peek().kind == TokenKind::LParen {
                    let args = self.parse_call_args()?;
                    Ok((
                        Expr {
                            kind: ExprKind::Call {
                                callee: name,
                                type_args,
                                args,
                            },
                            span,
                        },
                        Vec::new(),
                    ))
                } else if allow_struct_lit && self.peek().kind == TokenKind::LBrace {
                    let lit = self.parse_struct_lit(name, type_args, span)?;
                    Ok((lit, Vec::new()))
                } else {
                    Ok((
                        Expr {
                            kind: ExprKind::Var(name),
                            span,
                        },
                        type_args,
                    ))
                }
            }
            TokenKind::LParen => {
                self.advance();
                let inner = self.parse_expr_with_struct(true)?;
                self.expect(&TokenKind::RParen, "')'")?;
                Ok((inner, Vec::new()))
            }
            other => Err(format!(
                "line {}, col {}: expected expression, found {}",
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
                let mode = match self.peek().kind {
                    TokenKind::Mut => {
                        self.advance();
                        ArgMode::Mut
                    }
                    TokenKind::Move if !matches!(self.tokens.get(self.pos + 1).map(|t| &t.kind), Some(TokenKind::Fun)) => {
                        self.advance();
                        ArgMode::Move
                    }
                    _ => ArgMode::In,
                };
                let expr = self.parse_expr()?;
                args.push(CallArg {
                    mode,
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

    fn parse_struct_lit(
        &mut self,
        name: String,
        type_args: Vec<TypeRef>,
        span: Span,
    ) -> Result<Expr, String> {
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
            kind: ExprKind::StructLit {
                name,
                type_args,
                fields,
            },
            span,
        })
    }
}

