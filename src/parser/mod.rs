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

mod expr;
mod stmt;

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
                "line {}, col {}: expected {description}, found {}",
                tok.line, tok.col, tok.kind.display_name()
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
                "line {}, col {}: expected {description}, found {}",
                tok.line, tok.col, other
            )),
        }
    }

    fn parse_program(&mut self) -> Result<Program, String> {
        let mut imports = Vec::new();
        let mut externs = Vec::new();
        let mut consts = Vec::new();
        let mut traits = Vec::new();
        let mut structs = Vec::new();
        let mut enums = Vec::new();
        let mut impls = Vec::new();
        let mut functions = Vec::new();
        let mut tests = Vec::new();

        while self.peek().kind != TokenKind::Eof {
            let mut derives = Vec::new();
            while self.peek().kind == TokenKind::At {
                derives.extend(self.parse_derive_attr()?);
            }
            if !derives.is_empty() {
                match self.peek().kind {
                    TokenKind::Struct => {
                        let mut s = self.parse_struct_def()?;
                        s.derives = derives;
                        structs.push(s);
                    }
                    TokenKind::Enum => {
                        let mut e = self.parse_enum_def()?;
                        e.derives = derives;
                        enums.push(e);
                    }
                    ref other => {
                        let tok = self.peek();
                        return Err(format!(
                            "line {}, col {}: '@derive' can only be applied to 'struct' or 'enum', found {}",
                            tok.line, tok.col, other
                        ));
                    }
                }
                continue;
            }
            match self.peek().kind {
                TokenKind::Import => imports.push(self.parse_import_decl()?),
                TokenKind::Extern => externs.push(self.parse_extern_func()?),
                TokenKind::Const => consts.push(self.parse_const_def()?),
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
                        "line {}, col {}: expected top-level 'import', 'extern', 'trait', 'struct', 'enum', 'impl', 'fun', or 'test', found {}",
                        tok.line, tok.col, other
                    ));
                }
            }
        }

        Ok(Program {
            imports,
            externs,
            consts,
            traits,
            structs,
            enums,
            impls,
            functions,
            tests,
            module_files: Vec::new(),
        })
    }

    fn parse_const_def(&mut self) -> Result<crate::ast::ConstDef, String> {
        let kw = self.expect(&TokenKind::Const, "'const'")?;
        let span = Span {
            line: kw.line,
            col: kw.col,
        };
        let (name, _) = self.expect_ident("constant name after 'const'")?;
        let ty = if self.peek().kind == TokenKind::Colon {
            self.advance();
            Some(self.parse_type_ref()?)
        } else {
            None
        };
        self.expect(&TokenKind::Equal, "'=' in const declaration")?;
        let value = self.parse_expr()?;
        self.expect(&TokenKind::Semicolon, "';' after const declaration")?;
        Ok(crate::ast::ConstDef {
            name,
            ty,
            value,
            span,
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
                    "line {}, col {}: expected test name string literal, found {}",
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
            derives: Vec::new(),
            span,
        })
    }

    fn parse_derive_attr(&mut self) -> Result<Vec<String>, String> {
        self.expect(&TokenKind::At, "'@'")?;
        let (attr_name, span) = self.expect_ident("attribute name after '@'")?;
        if attr_name != "derive" {
            return Err(format!(
                "line {}, col {}: unknown attribute '@{attr_name}' (expected '@derive')",
                span.line, span.col
            ));
        }
        self.expect(&TokenKind::LParen, "'(' after '@derive'")?;
        let mut names = Vec::new();
        while !matches!(self.peek().kind, TokenKind::RParen | TokenKind::Eof) {
            let (name, _) = self.expect_ident("derive trait name (Eq, Clone, Debug, Json)")?;
            names.push(name);
            if self.peek().kind == TokenKind::Comma {
                self.advance();
            } else {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "')' after '@derive(...)'")?;
        Ok(names)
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
            derives: Vec::new(),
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
            let return_type = if matches!(self.peek().kind, TokenKind::Ident(_) | TokenKind::Fun | TokenKind::Dyn) {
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

        if self.peek().kind == TokenKind::Dyn {
            self.advance(); // consume 'dyn'
            let (mut name, _) = self.expect_ident("trait name after 'dyn'")?;
            if self.peek().kind == TokenKind::Dot {
                self.advance();
                let (member, _) = self.expect_ident("trait name after '.'")?;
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
            return Ok(TypeRef {
                kind: TypeRefKind::DynTrait { name, args },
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

}

#[cfg(test)]
#[path = "../parser_tests.rs"]
mod tests;
