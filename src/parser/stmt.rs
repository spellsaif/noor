use super::*;

impl Parser {
    pub(super) fn parse_block(&mut self) -> Result<Block, String> {
        self.expect(&TokenKind::LBrace, "'{'")?;
        let mut statements = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            statements.push(self.parse_stmt()?);
        }
        self.expect(&TokenKind::RBrace, "'}'")?;
        Ok(Block { statements })
    }

    pub(super) fn parse_stmt(&mut self) -> Result<Stmt, String> {
        match self.peek().kind {
            TokenKind::Let => self.parse_binding_stmt(false),
            TokenKind::Mut => self.parse_binding_stmt(true),
            TokenKind::Return => self.parse_return_stmt(),
            TokenKind::If => self.parse_if_stmt(),
            TokenKind::While => self.parse_while_stmt(),
            TokenKind::For => self.parse_for_stmt(),
            TokenKind::Match => self.parse_match_stmt(),
            TokenKind::With => self.parse_with_stmt(),
            TokenKind::Scope => {
                let span = self.span();
                self.advance();
                let body = self.parse_block()?;
                Ok(Stmt::Scope { body, span })
            }
            TokenKind::Spawn => {
                let span = self.span();
                self.advance();
                let body = self.parse_block()?;
                if self.peek().kind == TokenKind::Semicolon {
                    self.advance();
                }
                Ok(Stmt::Spawn { body, span })
            }
            TokenKind::Unsafe => {
                let span = self.span();
                self.advance();
                let body = self.parse_block()?;
                Ok(Stmt::Unsafe { body, span })
            }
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
            TokenKind::Ident(ref kw) if kw == "requires" || kw == "ensures" => {
                let span = self.span();
                self.advance();
                let cond = self.parse_expr()?;
                self.expect(&TokenKind::Semicolon, "';' after contract condition")?;
                Ok(Stmt::Expr {
                    expr: Expr {
                        kind: ExprKind::Call {
                            callee: "assert".to_string(),
                            type_args: Vec::new(),
                            args: vec![CallArg {
                                mode: ArgMode::In,
                                expr: cond,
                                span,
                            }],
                        },
                        span,
                    },
                    span,
                })
            }
            _ => {
                let span = self.span();
                let expr = self.parse_expr()?;
                if let Some(op) = self.consume_assign_op() {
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

    pub(super) fn consume_assign_op(&mut self) -> Option<AssignOp> {
        if self.is_adjacent_shr_assign() {
            self.advance();
            self.advance();
            return Some(AssignOp::ShrAssign);
        }
        let op = match self.peek().kind {
            TokenKind::Equal => AssignOp::Assign,
            TokenKind::PlusEqual => AssignOp::AddAssign,
            TokenKind::MinusEqual => AssignOp::SubAssign,
            TokenKind::StarEqual => AssignOp::MulAssign,
            TokenKind::SlashEqual => AssignOp::DivAssign,
            TokenKind::PercentEqual => AssignOp::ModAssign,
            TokenKind::AmpEqual => AssignOp::BitAndAssign,
            TokenKind::PipeEqual => AssignOp::BitOrAssign,
            TokenKind::CaretEqual => AssignOp::BitXorAssign,
            TokenKind::LessLessEqual => AssignOp::ShlAssign,
            _ => return None,
        };
        self.advance();
        Some(op)
    }

    fn parse_binding_stmt(&mut self, mutable: bool) -> Result<Stmt, String> {
        let span = self.span();
        self.advance(); // consume `let` or `mut`

        if !mutable && self.peek().kind == TokenKind::Mut {
            let t = self.peek();
            return Err(format!(
                "line {}, col {}: use `mut name = ...;` instead of `let mut`",
                t.line, t.col
            ));
        }

        let kw = if mutable { "'mut'" } else { "'let'" };
        let (name, _) = self.expect_ident(&format!("variable name after {kw}"))?;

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
        if self.peek().kind == TokenKind::Let {
            self.advance(); // consume `let`
            let pattern = self.parse_pattern()?;
            self.expect(&TokenKind::Equal, "'=' after pattern in 'if let'")?;
            let expr = self.parse_expr_with_struct(false)?;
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
            return Ok(Stmt::IfLet {
                pattern,
                expr,
                then_block,
                else_block,
                span,
            });
        }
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

    fn parse_for_stmt(&mut self) -> Result<Stmt, String> {
        let span = self.span();
        self.advance(); // consume `for`
        let mutable = if self.peek().kind == TokenKind::Mut {
            self.advance();
            true
        } else {
            false
        };
        let (var_name, _) = self.expect_ident("loop variable name after 'for'")?;
        self.expect(&TokenKind::In, "'in'")?;
        let iter = self.parse_expr_with_struct(false)?;
        let body = self.parse_block()?;
        Ok(Stmt::For {
            mutable,
            var_name,
            iter,
            body,
            span,
        })
    }

    fn parse_with_stmt(&mut self) -> Result<Stmt, String> {
        let span = self.span();
        self.advance(); // consume `with`
        let is_mut = if self.peek().kind == TokenKind::Mut {
            self.advance();
            true
        } else {
            false
        };
        let (var_name, _) = self.expect_ident("binding name after 'with'")?;
        self.expect(&TokenKind::Equal, "'=' after `with` binding name")?;
        let init = self.parse_expr_with_struct(false)?;
        let body = self.parse_block()?;
        Ok(Stmt::With {
            init,
            var_name,
            is_mut,
            body,
            span,
        })
    }

    fn parse_match_stmt(&mut self) -> Result<Stmt, String> {
        let span = self.span();
        self.advance(); // consume `match`
        let expr = self.parse_expr_with_struct(false)?;
        self.expect(&TokenKind::LBrace, "'{'")?;

        let mut arms = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            self.expect(&TokenKind::Case, "'case' in match arm")?;
            let arm_span = self.span();
            let pattern = self.parse_pattern()?;
            let guard = if self.peek().kind == TokenKind::If {
                self.advance();
                Some(self.parse_expr_with_struct(false)?)
            } else {
                None
            };
            let body = self.parse_block()?;
            arms.push(MatchArm {
                pattern,
                guard,
                body,
                span: arm_span,
            });
        }

        self.expect(&TokenKind::RBrace, "'}'")?;
        Ok(Stmt::Match { expr, arms, span })
    }

    pub(super) fn parse_pattern(&mut self) -> Result<Pattern, String> {
        let first = self.parse_pattern_atom()?;
        if self.peek().kind != TokenKind::Pipe {
            return Ok(first);
        }
        let span = first.span;
        let mut alts = vec![first];
        while self.peek().kind == TokenKind::Pipe {
            self.advance();
            alts.push(self.parse_pattern_atom()?);
        }
        Ok(Pattern {
            kind: PatternKind::Or(alts),
            span,
        })
    }

    fn parse_pattern_atom(&mut self) -> Result<Pattern, String> {
        let tok = self.peek().clone();
        let span = Span {
            line: tok.line,
            col: tok.col,
        };
        match tok.kind {
            TokenKind::True => {
                self.advance();
                Ok(Pattern {
                    kind: PatternKind::Bool(true),
                    span,
                })
            }
            TokenKind::False => {
                self.advance();
                Ok(Pattern {
                    kind: PatternKind::Bool(false),
                    span,
                })
            }
            TokenKind::Int(n) => {
                self.advance();
                Ok(Pattern {
                    kind: PatternKind::Int(n),
                    span,
                })
            }
            TokenKind::String(s) => {
                self.advance();
                Ok(Pattern {
                    kind: PatternKind::String(s),
                    span,
                })
            }
            TokenKind::Minus => {
                self.advance();
                match self.peek().kind {
                    TokenKind::Int(n) => {
                        self.advance();
                        Ok(Pattern {
                            kind: PatternKind::Int(-n),
                            span,
                        })
                    }
                    ref other => Err(format!(
                        "line {}, col {}: expected integer literal after '-' in pattern, found {}",
                        self.peek().line,
                        self.peek().col,
                        other
                    )),
                }
            }
            TokenKind::Mut => {
                self.advance();
                let (name, _) = self.expect_ident("variable name after 'mut' in pattern")?;
                Ok(Pattern {
                    kind: PatternKind::Binding {
                        mutable: true,
                        name,
                    },
                    span,
                })
            }
            TokenKind::Ident(name) => {
                self.advance();
                if name == "_" {
                    return Ok(Pattern {
                        kind: PatternKind::Wildcard,
                        span,
                    });
                }

                let mut type_args = if self.peek().kind == TokenKind::Less {
                    self.try_parse_type_args().unwrap_or_default()
                } else {
                    Vec::new()
                };

                if self.peek().kind == TokenKind::Dot {
                    self.advance();
                    let (member1, _) = self.expect_ident("variant or enum name after '.'")?;
                    if type_args.is_empty() {
                        let member_type_args = if self.peek().kind == TokenKind::Less {
                            self.try_parse_type_args().unwrap_or_default()
                        } else {
                            Vec::new()
                        };
                        if self.peek().kind == TokenKind::Dot {
                            self.advance();
                            let (variant, _) = self.expect_ident("variant name after '.'")?;
                            let bindings = self.parse_pattern_bindings()?;
                            return Ok(Pattern {
                                kind: PatternKind::Variant {
                                    enum_name: Some(format!("{name}.{member1}")),
                                    type_args: member_type_args,
                                    variant,
                                    bindings,
                                },
                                span,
                            });
                        }
                        type_args = member_type_args;
                    }
                    let bindings = self.parse_pattern_bindings()?;
                    Ok(Pattern {
                        kind: PatternKind::Variant {
                            enum_name: Some(name),
                            type_args,
                            variant: member1,
                            bindings,
                        },
                        span,
                    })
                } else if self.peek().kind == TokenKind::LParen {
                    let bindings = self.parse_pattern_bindings()?;
                    Ok(Pattern {
                        kind: PatternKind::Variant {
                            enum_name: None,
                            type_args,
                            variant: name,
                            bindings,
                        },
                        span,
                    })
                } else {
                    Ok(Pattern {
                        kind: PatternKind::Binding {
                            mutable: false,
                            name,
                        },
                        span,
                    })
                }
            }
            other => Err(format!(
                "line {}, col {}: expected pattern, found {}",
                tok.line, tok.col, other
            )),
        }
    }

    fn parse_pattern_bindings(&mut self) -> Result<Vec<Pattern>, String> {
        if self.peek().kind != TokenKind::LParen {
            return Ok(Vec::new());
        }
        self.advance(); // '('
        let mut bindings = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RParen | TokenKind::Eof) {
            bindings.push(self.parse_pattern()?);
            if self.peek().kind == TokenKind::Comma {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "')'")?;
        Ok(bindings)
    }

}
