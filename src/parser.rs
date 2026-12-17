use crate::{
    ast::{
        ArgMode, AssignOp, BinaryOp, Block, CallArg, CallbackParam, CallbackParamSpec, EnumDef,
        Expr, ExprKind, ExternFunc, FieldDef, Function, GenericParam, ImplBlock, ImportBinding,
        ImportDecl, MatchArm, Param, ParamMode, Pattern, PatternKind, Program, Span, Stmt,
        StructDef, StructFieldInit, TraitDef, TraitMethodSig, TypeRef, TypeRefKind, UnaryOp,
        VariantDef,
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
        let mut imports = Vec::new();
        let mut externs = Vec::new();
        let mut traits = Vec::new();
        let mut structs = Vec::new();
        let mut enums = Vec::new();
        let mut impls = Vec::new();
        let mut functions = Vec::new();
        let mut tests = Vec::new();

        while self.peek().kind != TokenKind::Eof {
            match self.peek().kind {
                TokenKind::Import => imports.push(self.parse_import_decl()?),
                TokenKind::Extern => externs.push(self.parse_extern_func()?),
                TokenKind::Trait => traits.push(self.parse_trait_def()?),
                TokenKind::Struct => structs.push(self.parse_struct_def()?),
                TokenKind::Enum => enums.push(self.parse_enum_def()?),
                TokenKind::Impl => impls.push(self.parse_impl_block()?),
                TokenKind::Fun | TokenKind::Task => functions.push(self.parse_function()?),
                TokenKind::Ident(ref s)
                    if s == "test"
                        && self.pos + 1 < self.tokens.len()
                        && matches!(self.tokens[self.pos + 1].kind, TokenKind::String(_)) =>
                {
                    tests.push(self.parse_test_block()?);
                }
                ref other => {
                    let tok = self.peek();
                    return Err(format!(
                        "line {}, col {}: expected top-level 'import', 'extern', 'trait', 'struct', 'enum', 'impl', 'fun', or 'test', found {:?}",
                        tok.line, tok.col, other
                    ));
                }
            }
        }

        Ok(Program {
            imports,
            externs,
            traits,
            structs,
            enums,
            impls,
            functions,
            tests,
        })
    }

    fn parse_test_block(&mut self) -> Result<crate::ast::TestBlock, String> {
        let kw = self.advance(); // consume contextual 'test'
        let span = Span {
            line: kw.line,
            col: kw.col,
        };
        let name = match self.peek().kind.clone() {
            TokenKind::String(s) => {
                self.advance();
                s
            }
            other => {
                let tok = self.peek();
                return Err(format!(
                    "line {}, col {}: expected test name string literal, found {:?}",
                    tok.line, tok.col, other
                ));
            }
        };
        let body = self.parse_block()?;
        Ok(crate::ast::TestBlock { name, body, span })
    }

    fn parse_import_decl(&mut self) -> Result<ImportDecl, String> {
        let kw = self.expect(&TokenKind::Import, "'import'")?;
        let span = Span {
            line: kw.line,
            col: kw.col,
        };
        let path = match self.peek().kind.clone() {
            TokenKind::String(s) => {
                self.advance();
                s
            }
            _ => {
                let tok = self.peek();
                return Err(format!(
                    "line {}, col {}: expected file path string after 'import'",
                    tok.line, tok.col
                ));
            }
        };
        let binding = if self.peek().kind == TokenKind::As {
            self.advance();
            let (alias, _) = self.expect_ident("module alias after 'as'")?;
            ImportBinding::Alias(alias)
        } else if self.peek().kind == TokenKind::LBrace {
            self.advance();
            let mut items = Vec::new();
            while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
                let (item, _) = self.expect_ident("imported symbol name")?;
                items.push(item);
                if self.peek().kind == TokenKind::Comma {
                    self.advance();
                    if self.peek().kind == TokenKind::RBrace {
                        break;
                    }
                } else {
                    break;
                }
            }
            self.expect(&TokenKind::RBrace, "'}' after import list")?;
            if items.is_empty() {
                return Err(format!(
                    "line {}, col {}: empty import list '{{}}'",
                    span.line, span.col
                ));
            }
            ImportBinding::Items(items)
        } else {
            ImportBinding::Default
        };
        self.expect(&TokenKind::Semicolon, "';' after import")?;
        Ok(ImportDecl {
            path,
            binding,
            span,
        })
    }

    fn parse_extern_func(&mut self) -> Result<ExternFunc, String> {
        let kw = self.expect(&TokenKind::Extern, "'extern'")?;
        let span = Span {
            line: kw.line,
            col: kw.col,
        };
        self.expect(&TokenKind::Fun, "'fun' after 'extern'")?;
        let (name, _) = self.expect_ident("extern function name")?;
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
        let return_type = if self.peek().kind == TokenKind::Semicolon {
            None
        } else {
            Some(self.parse_type_ref()?)
        };
        self.expect(&TokenKind::Semicolon, "';' after extern function signature")?;
        Ok(ExternFunc {
            name,
            params,
            return_type,
            span,
        })
    }

    fn parse_generic_params(&mut self) -> Result<Vec<GenericParam>, String> {
        if self.peek().kind != TokenKind::Less {
            return Ok(Vec::new());
        }
        self.advance(); // consume '<'
        let mut params = Vec::new();
        while !matches!(self.peek().kind, TokenKind::Greater | TokenKind::Eof) {
            let (name, span) = self.expect_ident("generic parameter name")?;
            let mut bounds = Vec::new();
            if self.peek().kind == TokenKind::Colon {
                self.advance();
                loop {
                    let (mut bname, _) = self.expect_ident("trait bound name")?;
                    if self.peek().kind == TokenKind::Dot {
                        self.advance();
                        let (member, _) = self.expect_ident("trait name after '.'")?;
                        bname = format!("{bname}.{member}");
                    }
                    bounds.push(bname);
                    if self.peek().kind == TokenKind::Plus {
                        self.advance();
                    } else {
                        break;
                    }
                }
            }
            params.push(GenericParam { name, bounds, span });
            if self.peek().kind == TokenKind::Comma {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(&TokenKind::Greater, "'>'")?;
        Ok(params)
    }

    fn parse_trait_def(&mut self) -> Result<TraitDef, String> {
        let kw = self.expect(&TokenKind::Trait, "'trait'")?;
        let span = Span {
            line: kw.line,
            col: kw.col,
        };
        let (name, _) = self.expect_ident("trait name")?;
        self.expect(&TokenKind::LBrace, "'{'")?;
        let mut methods = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let fn_tok = self.expect(&TokenKind::Fun, "'fun' in trait body")?;
            let m_span = Span {
                line: fn_tok.line,
                col: fn_tok.col,
            };
            let (m_name, _) = self.expect_ident("trait method name")?;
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
            let return_type = if self.peek().kind == TokenKind::Semicolon {
                None
            } else {
                Some(self.parse_type_ref()?)
            };
            self.expect(&TokenKind::Semicolon, "';' after trait method signature")?;
            methods.push(TraitMethodSig {
                name: m_name,
                params,
                return_type,
                span: m_span,
            });
        }
        self.expect(&TokenKind::RBrace, "'}'")?;
        Ok(TraitDef {
            name,
            methods,
            span,
        })
    }

    fn parse_struct_def(&mut self) -> Result<StructDef, String> {
        let kw = self.expect(&TokenKind::Struct, "'struct'")?;
        let span = Span {
            line: kw.line,
            col: kw.col,
        };
        let (name, _) = self.expect_ident("struct name")?;
        let generic_params = self.parse_generic_params()?;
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
        Ok(StructDef {
            name,
            generic_params,
            fields,
            span,
        })
    }

    fn parse_enum_def(&mut self) -> Result<EnumDef, String> {
        let kw = self.expect(&TokenKind::Enum, "'enum'")?;
        let span = Span {
            line: kw.line,
            col: kw.col,
        };
        let (name, _) = self.expect_ident("enum name")?;
        let generic_params = self.parse_generic_params()?;
        self.expect(&TokenKind::LBrace, "'{'")?;

        let mut variants = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            let v_span = self.span();
            let (v_name, _) = self.expect_ident("variant name")?;
            let mut fields = Vec::new();
            if self.peek().kind == TokenKind::LParen {
                self.advance();
                while !matches!(self.peek().kind, TokenKind::RParen | TokenKind::Eof) {
                    fields.push(self.parse_type_ref()?);
                    if self.peek().kind == TokenKind::Comma {
                        self.advance();
                    } else {
                        break;
                    }
                }
                self.expect(&TokenKind::RParen, "')'")?;
            }
            variants.push(VariantDef {
                name: v_name,
                fields,
                span: v_span,
            });

            if self.peek().kind == TokenKind::Comma {
                self.advance();
            } else {
                break;
            }
        }

        self.expect(&TokenKind::RBrace, "'}'")?;
        Ok(EnumDef {
            name,
            generic_params,
            variants,
            span,
        })
    }

    fn parse_impl_block(&mut self) -> Result<ImplBlock, String> {
        let kw = self.expect(&TokenKind::Impl, "'impl'")?;
        let span = Span {
            line: kw.line,
            col: kw.col,
        };
        let generic_params = self.parse_generic_params()?;
        let target = self.parse_type_ref()?;
        let trait_name = if self.peek().kind == TokenKind::Colon {
            self.advance();
            let (tname, _) = self.expect_ident("trait name")?;
            Some(tname)
        } else {
            None
        };
        self.expect(&TokenKind::LBrace, "'{'")?;

        let mut methods = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RBrace | TokenKind::Eof) {
            methods.push(self.parse_function()?);
        }

        self.expect(&TokenKind::RBrace, "'}'")?;
        Ok(ImplBlock {
            generic_params,
            trait_name,
            target,
            methods,
            span,
        })
    }

    fn parse_function(&mut self) -> Result<Function, String> {
        let is_async = if self.peek().kind == TokenKind::Task {
            self.advance();
            true
        } else {
            false
        };
        let fn_tok = self.expect(&TokenKind::Fun, "'fun'")?;
        let span = Span {
            line: fn_tok.line,
            col: fn_tok.col,
        };
        let (name, _) = self.expect_ident("function name")?;
        let generic_params = self.parse_generic_params()?;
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
            is_async,
            generic_params,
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
            TokenKind::Move => {
                self.advance();
                ParamMode::Move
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
        let mut ty = self.parse_base_type_ref()?;
        loop {
            let span = ty.span;
            match self.peek().kind {
                TokenKind::Question => {
                    self.advance();
                    ty = TypeRef {
                        kind: TypeRefKind::Named {
                            name: "Option".to_string(),
                            args: vec![ty],
                        },
                        span,
                    };
                }
                TokenKind::QuestionQuestion => {
                    self.advance();
                    for _ in 0..2 {
                        ty = TypeRef {
                            kind: TypeRefKind::Named {
                                name: "Option".to_string(),
                                args: vec![ty],
                            },
                            span,
                        };
                    }
                }
                _ => break,
            }
        }
        Ok(ty)
    }

    fn parse_base_type_ref(&mut self) -> Result<TypeRef, String> {
        let span = self.span();
        if self.peek().kind == TokenKind::Fun {
            self.advance(); // consume 'fun'
            self.expect(&TokenKind::LParen, "'(' after 'fun' in callback type")?;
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
                let ty = self.parse_type_ref()?;
                params.push(CallbackParamSpec {
                    mode,
                    ty,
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
            let return_type = if matches!(self.peek().kind, TokenKind::Ident(_) | TokenKind::Fun) {
                Some(Box::new(self.parse_type_ref()?))
            } else {
                None
            };
            return Ok(TypeRef {
                kind: TypeRefKind::Callback {
                    params,
                    return_type,
                },
                span,
            });
        }

        let (mut name, span) = self.expect_ident("type name")?;
        if self.peek().kind == TokenKind::Dot {
            self.advance();
            let (member, _) = self.expect_ident("type name after '.'")?;
            name = format!("{name}.{member}");
        }
        let mut args = Vec::new();
        if self.peek().kind == TokenKind::Less {
            self.advance();
            while !matches!(self.peek().kind, TokenKind::Greater | TokenKind::Eof) {
                args.push(self.parse_type_ref()?);
                if self.peek().kind == TokenKind::Comma {
                    self.advance();
                } else {
                    break;
                }
            }
            self.expect(&TokenKind::Greater, "'>'")?;
        }
        Ok(TypeRef {
            kind: TypeRefKind::Named { name, args },
            span,
        })
    }

    fn try_parse_type_args(&mut self) -> Option<Vec<TypeRef>> {
        if self.peek().kind != TokenKind::Less {
            return None;
        }
        let saved = self.pos;
        self.advance(); // '<'
        let mut args = Vec::new();
        if self.peek().kind == TokenKind::Greater {
            self.pos = saved;
            return None;
        }
        while !matches!(self.peek().kind, TokenKind::Greater | TokenKind::Eof) {
            match self.parse_type_ref() {
                Ok(t) => args.push(t),
                Err(_) => {
                    self.pos = saved;
                    return None;
                }
            }
            if self.peek().kind == TokenKind::Comma {
                self.advance();
            } else {
                break;
            }
        }
        if self.peek().kind != TokenKind::Greater {
            self.pos = saved;
            return None;
        }
        self.advance(); // '>'
        Some(args)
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
        if self.peek().kind == TokenKind::Mut {
            let t = self.peek();
            return Err(format!(
                "line {}, col {}: `with` binding does not use `mut`; write `with <name> = ...`",
                t.line, t.col
            ));
        }
        let (var_name, _) = self.expect_ident("binding name after 'with'")?;
        self.expect(&TokenKind::Equal, "'=' after `with` binding name")?;
        let init = self.parse_expr_with_struct(false)?;
        let body = self.parse_block()?;
        Ok(Stmt::With {
            init,
            var_name,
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

    fn parse_pattern(&mut self) -> Result<Pattern, String> {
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
                        "line {}, col {}: expected integer literal after '-' in pattern, found {:?}",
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
                "line {}, col {}: expected pattern, found {:?}",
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

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_expr_with_struct(true)
    }

    fn parse_expr_with_struct(&mut self, allow_struct_lit: bool) -> Result<Expr, String> {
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
        if self.peek().kind == TokenKind::Move {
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
            TokenKind::Fun => {
                self.advance(); // consume 'fun'
                self.expect(&TokenKind::LParen, "'(' after 'fun' in callback expression")?;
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
                    let (p_name, _) = self.expect_ident("callback parameter name")?;
                    params.push(CallbackParam {
                        mode,
                        name: p_name,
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
                let body = self.parse_block()?;
                Ok((
                    Expr {
                        kind: ExprKind::Callback { params, body },
                        span,
                    },
                    Vec::new(),
                ))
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
                let mode = match self.peek().kind {
                    TokenKind::Mut => {
                        self.advance();
                        ArgMode::Mut
                    }
                    TokenKind::Move => {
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
        assert_eq!(f.return_type.as_ref().unwrap().as_named().unwrap().0, "Int");
        assert_eq!(f.body.statements.len(), 2);
    }

    #[test]
    fn parses_generic_enum_match_and_impl() {
        let program = parse_str(
            r#"
            struct Box<T> { value: T, }

            enum Status {
                Active,
                Code(Int),
            }

            impl<T> Box<T> {
                fun new(value: T) Box<T> {
                    return Box<T> { value: value };
                }
            }

            fun main() {
                let b = Box<Int>.new(42);
                let s = Status.Code(200);
                match s {
                    case Status.Active { println(1); }
                    case Status.Code(c) {
                        println(c);
                    }
                }
            }
            "#,
        );
        assert_eq!(program.structs.len(), 1);
        assert_eq!(program.structs[0].generic_params.len(), 1);
        assert_eq!(program.enums.len(), 1);
        assert_eq!(program.enums[0].variants.len(), 2);
        assert_eq!(program.impls.len(), 1);
        assert_eq!(program.impls[0].generic_params.len(), 1);
        assert!(matches!(
            program.functions[0].body.statements[2],
            Stmt::Match { .. }
        ));
    }

    #[test]
    fn disambiguates_less_than_from_generic_type_args() {
        let program = parse_str(
            "fun main() { let a = 1; let b = 2; if a < b { println(a); } }",
        );
        assert!(matches!(
            program.functions[0].body.statements[2],
            Stmt::If { .. }
        ));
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
    fn parses_scoped_callback_types_and_literals() {
        let program = parse_str(
            r#"
            fun apply(mut x: Int, cb: fun(mut Int)) {
                cb(mut x);
            }
            fun main() {
                mut v = 10;
                apply(mut v, fun(mut n) { n += 1; });
                mut xs = [1, 2];
                xs.with_pair_mut(0, 1, fun(mut a, mut b) { let t = a; a = b; b = t; });
            }
            "#,
        );
        assert_eq!(program.functions.len(), 2);
        assert!(matches!(
            program.functions[0].params[1].ty.as_ref().unwrap().kind,
            TypeRefKind::Callback { .. }
        ));
    }

    #[test]
    fn reports_missing_semicolon() {
        let tokens = tokenize("fun main() { let x = 1 }").unwrap();
        let err = parse(tokens).unwrap_err();
        assert!(err.contains("expected ';'"));

        let mut_tokens = tokenize("fun main() { let mut x = 1; }").unwrap();
        let mut_err = parse(mut_tokens).unwrap_err();
        assert!(mut_err.contains("use `mut name = ...;` instead of `let mut`"));
    }
}
