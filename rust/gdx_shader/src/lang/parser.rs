use super::ast::*;
use super::lexer::{Lexer, ShaderError, TokKind, Token};
use super::types::DataType;

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

pub fn parse(source: &str) -> Result<ShaderAst, ShaderError> {
    let tokens = Lexer::new(source).tokenize()?;
    let mut parser = Parser { tokens, pos: 0 };
    parser.parse_shader()
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn peek_at(&self, offset: usize) -> &Token {
        let idx = (self.pos + offset).min(self.tokens.len() - 1);
        &self.tokens[idx]
    }

    fn bump(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        tok
    }

    fn eat_punct(&mut self, p: &str) -> bool {
        if self.peek().is_punct(p) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect_punct(&mut self, p: &str) -> Result<Token, ShaderError> {
        if self.peek().is_punct(p) {
            Ok(self.bump())
        } else {
            let tok = self.peek().clone();
            Err(ShaderError::new(
                tok.line,
                tok.col,
                format!("expected '{p}', found '{}'", tok.text),
            ))
        }
    }

    fn expect_ident(&mut self) -> Result<Token, ShaderError> {
        let tok = self.peek().clone();
        if tok.kind == TokKind::Ident {
            Ok(self.bump())
        } else {
            Err(ShaderError::new(
                tok.line,
                tok.col,
                format!("expected identifier, found '{}'", tok.text),
            ))
        }
    }

    fn parse_shader(&mut self) -> Result<ShaderAst, ShaderError> {
        let mut mode: Option<ShaderMode> = None;
        let mut render_modes = Vec::new();
        let mut uniforms = Vec::new();
        let mut varyings = Vec::new();
        let mut consts = Vec::new();
        let mut functions = Vec::new();

        loop {
            let tok = self.peek().clone();
            if tok.kind == TokKind::Eof {
                break;
            }
            if tok.is_ident("shader_type") {
                self.bump();
                let name = self.expect_ident()?;
                let mode_value = ShaderMode::from_name(&name.text).ok_or_else(|| {
                    ShaderError::new(
                        name.line,
                        name.col,
                        format!("unknown shader type '{}'", name.text),
                    )
                })?;
                if mode.is_some() {
                    return Err(ShaderError::new(
                        name.line,
                        name.col,
                        "duplicate shader_type declaration",
                    ));
                }
                mode = Some(mode_value);
                self.expect_punct(";")?;
                continue;
            }
            if tok.is_ident("render_mode") {
                self.bump();
                loop {
                    let name = self.expect_ident()?;
                    render_modes.push((name.text.clone(), name.line));
                    if !self.eat_punct(",") {
                        break;
                    }
                }
                self.expect_punct(";")?;
                continue;
            }
            if tok.is_ident("uniform") {
                self.bump();
                uniforms.push(self.parse_uniform()?);
                continue;
            }
            if tok.is_ident("varying") {
                self.bump();
                let ty = self.parse_type()?;
                let name = self.expect_ident()?;
                let array_size = self.parse_array_size()?;
                self.expect_punct(";")?;
                varyings.push(VaryingDecl {
                    name: name.text,
                    ty,
                    line: name.line,
                });
                let _ = array_size;
                continue;
            }
            if tok.is_ident("const") {
                self.bump();
                let ty = self.parse_type()?;
                let name = self.expect_ident()?;
                let _ = self.parse_array_size()?;
                self.expect_punct("=")?;
                let value = self.parse_expression()?;
                self.expect_punct(";")?;
                consts.push(ConstDecl {
                    name: name.text,
                    ty,
                    value,
                    line: name.line,
                });
                continue;
            }
            if tok.kind == TokKind::Ident {
                let func = self.parse_function()?;
                functions.push(func);
                continue;
            }
            return Err(ShaderError::new(
                tok.line,
                tok.col,
                format!("unexpected token '{}' at top level", tok.text),
            ));
        }

        let mode = mode.ok_or_else(|| ShaderError::new(1, 1, "missing shader_type declaration"))?;

        Ok(ShaderAst {
            mode,
            render_modes,
            uniforms,
            varyings,
            consts,
            functions,
        })
    }

    fn parse_type(&mut self) -> Result<DataType, ShaderError> {
        let tok = self.expect_ident()?;
        DataType::from_name(&tok.text).ok_or_else(|| {
            ShaderError::new(tok.line, tok.col, format!("unknown type '{}'", tok.text))
        })
    }

    fn parse_array_size(&mut self) -> Result<Option<usize>, ShaderError> {
        if !self.peek().is_punct("[") {
            return Ok(None);
        }
        self.bump();
        let tok = self.peek().clone();
        let size = match tok.kind {
            TokKind::Int => {
                self.bump();
                tok.text.parse::<i64>().unwrap_or(0).max(0) as usize
            }
            _ => {
                return Err(ShaderError::new(
                    tok.line,
                    tok.col,
                    "array size must be a constant integer",
                ))
            }
        };
        self.expect_punct("]")?;
        Ok(Some(size))
    }

    fn parse_uniform(&mut self) -> Result<UniformDecl, ShaderError> {
        let ty = self.parse_type()?;
        let name = self.expect_ident()?;
        let array_size = self.parse_array_size()?;
        let mut hints = Vec::new();
        if self.eat_punct(":") {
            loop {
                let hint_tok = self.expect_ident()?;
                let hint = match hint_tok.text.as_str() {
                    "source_color" => Hint::SourceColor,
                    "hint_albedo" => Hint::SourceColor,
                    "hint_alpha" => Hint::Alpha,
                    "hint_alpha_scissor_threshold" => Hint::AlphaScissorThreshold,
                    "hint_portability" => Hint::Portability,
                    "hint_default_black" => Hint::DefaultBlack,
                    "hint_default_white" => Hint::DefaultWhite,
                    "hint_default_transparent" => Hint::DefaultTransparent,
                    "hint_normal" => Hint::Normal,
                    "hint_tangent" => Hint::Tangent,
                    "hint_anisotropy" => Hint::Anisotropy,
                    "hint_roughness" => Hint::Roughness,
                    "hint_metallic" => Hint::Metallic,
                    "hint_specular" => Hint::Specular,
                    "hint_color" => Hint::Color,
                    "hint_instance_color" => Hint::InstanceColor,
                    "hint_instance_custom" => Hint::InstanceCustom,
                    "hint_screen_texture" => Hint::ScreenTexture,
                    "hint_normal_roughness_texture" => Hint::NormalRoughnessTexture,
                    "hint_depth_texture" => Hint::DepthTexture,
                    "hint_transmission_texture" => Hint::TransmissionTexture,
                    "hint_refraction_texture" => Hint::RefractionTexture,
                    "hint_refraction_texture_amount" => Hint::RefractionTextureAmount,
                    "hint_screen_coords" => Hint::ScreenCoords,
                    "filter_nearest" => Hint::FilterNearest,
                    "filter_linear" => Hint::FilterLinear,
                    "filter_mipmap" => Hint::FilterMipmap,
                    "filter_linear_mipmap" => Hint::FilterLinearMipmap,
                    "filter_anisotropic" => Hint::FilterAnisotropic,
                    "repeat_enable" => Hint::RepeatEnable,
                    "repeat_disable" => Hint::RepeatDisable,
                    "hint_range" => {
                        self.expect_punct("(")?;
                        let min = self.parse_float_literal()?;
                        self.expect_punct(",")?;
                        let max = self.parse_float_literal()?;
                        let step = if self.eat_punct(",") {
                            Some(self.parse_float_literal()?)
                        } else {
                            None
                        };
                        self.expect_punct(")")?;
                        Hint::Range { min, max, step }
                    }
                    other => Hint::Unknown(other.to_string()),
                };
                hints.push(hint);
                if !self.eat_punct(",") {
                    break;
                }
            }
        }
        let default = if self.eat_punct("=") {
            Some(self.parse_expression()?)
        } else {
            None
        };
        self.expect_punct(";")?;
        Ok(UniformDecl {
            name: name.text,
            ty,
            array_size,
            hints,
            default,
            line: name.line,
        })
    }

    fn parse_float_literal(&mut self) -> Result<f64, ShaderError> {
        let tok = self.peek().clone();
        match tok.kind {
            TokKind::Float => {
                self.bump();
                tok.text
                    .parse::<f64>()
                    .map_err(|_| ShaderError::new(tok.line, tok.col, "malformed float literal"))
            }
            TokKind::Int => {
                self.bump();
                tok.text
                    .parse::<f64>()
                    .map_err(|_| ShaderError::new(tok.line, tok.col, "malformed integer literal"))
            }
            _ => Err(ShaderError::new(
                tok.line,
                tok.col,
                "expected numeric literal",
            )),
        }
    }

    fn parse_function(&mut self) -> Result<FuncDecl, ShaderError> {
        let ret = self.parse_type()?;
        let name = self.expect_ident()?;
        self.expect_punct("(")?;
        let mut params = Vec::new();
        if !self.peek().is_punct(")") {
            loop {
                let ty = self.parse_type()?;
                let pname = self.expect_ident()?;
                params.push(Param {
                    name: pname.text,
                    ty,
                });
                if !self.eat_punct(",") {
                    break;
                }
            }
        }
        self.expect_punct(")")?;
        let body = self.parse_block()?;
        Ok(FuncDecl {
            name: name.text,
            ret: if ret == DataType::Void {
                None
            } else {
                Some(ret)
            },
            params,
            body,
            line: name.line,
        })
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, ShaderError> {
        self.expect_punct("{")?;
        let mut stmts = Vec::new();
        loop {
            if self.eat_punct("}") {
                return Ok(stmts);
            }
            let tok = self.peek().clone();
            if tok.kind == TokKind::Eof {
                return Err(ShaderError::new(
                    tok.line,
                    tok.col,
                    "unexpected end of file",
                ));
            }
            stmts.push(self.parse_statement()?);
        }
    }

    fn parse_statement(&mut self) -> Result<Stmt, ShaderError> {
        let tok = self.peek().clone();
        if tok.is_ident("if") {
            return self.parse_if();
        }
        if tok.is_ident("for") {
            return self.parse_for();
        }
        if tok.is_ident("while") {
            return self.parse_while();
        }
        if tok.is_ident("return") {
            self.bump();
            if self.eat_punct(";") {
                return Ok(Stmt::Return(None, tok.line));
            }
            let value = self.parse_expression()?;
            self.expect_punct(";")?;
            return Ok(Stmt::Return(Some(value), tok.line));
        }
        if tok.is_ident("break") {
            self.bump();
            self.expect_punct(";")?;
            return Ok(Stmt::Break(tok.line));
        }
        if tok.is_ident("continue") {
            self.bump();
            self.expect_punct(";")?;
            return Ok(Stmt::Continue(tok.line));
        }
        if tok.is_ident("discard") {
            self.bump();
            self.expect_punct(";")?;
            return Ok(Stmt::Discard(tok.line));
        }
        if tok.kind == TokKind::Ident {
            if let Some(ty) = DataType::from_name(&tok.text) {
                if !self.peek_at(1).is_punct("(") {
                    return self.parse_local_decl(ty);
                }
            }
        }
        let expr = self.parse_expression()?;
        let op = match self.peek().text.as_str() {
            "=" if self.peek().kind == TokKind::Punct => Some(AssignOp::Set),
            "+=" => Some(AssignOp::Add),
            "-=" => Some(AssignOp::Sub),
            "*=" => Some(AssignOp::Mul),
            "/=" => Some(AssignOp::Div),
            "%=" => Some(AssignOp::Mod),
            "&=" => Some(AssignOp::BitAnd),
            "|=" => Some(AssignOp::BitOr),
            "^=" => Some(AssignOp::BitXor),
            "<<=" => Some(AssignOp::ShiftLeft),
            ">>=" => Some(AssignOp::ShiftRight),
            _ => None,
        };
        if let Some(op) = op {
            self.bump();
            let value = self.parse_expression()?;
            self.expect_punct(";")?;
            return Ok(Stmt::Assign {
                target: expr,
                op,
                value,
                line: tok.line,
            });
        }
        self.expect_punct(";")?;
        Ok(Stmt::Expr(expr, tok.line))
    }

    fn parse_local_decl(&mut self, ty: DataType) -> Result<Stmt, ShaderError> {
        let tok = self.bump();
        let name = self.expect_ident()?;
        let array_size = if self.peek().is_punct("[") {
            self.bump();
            let size_tok = self.peek().clone();
            let size = match size_tok.kind {
                TokKind::Int => {
                    self.bump();
                    size_tok.text.parse::<i64>().unwrap_or(0).max(0) as usize
                }
                _ => {
                    return Err(ShaderError::new(
                        size_tok.line,
                        size_tok.col,
                        "array size must be a constant integer",
                    ))
                }
            };
            self.expect_punct("]")?;
            Some(Expr::Int(size as i64, size_tok.line))
        } else {
            None
        };
        let init = if self.eat_punct("=") {
            Some(self.parse_expression()?)
        } else {
            None
        };
        self.expect_punct(";")?;
        Ok(Stmt::Decl {
            ty,
            name: name.text,
            array_size,
            init,
            line: tok.line,
        })
    }

    fn parse_if(&mut self) -> Result<Stmt, ShaderError> {
        let tok = self.bump();
        self.expect_punct("(")?;
        let cond = self.parse_expression()?;
        self.expect_punct(")")?;
        let then_body = self.parse_block()?;
        let else_body = if self.peek().is_ident("else") {
            self.bump();
            if self.peek().is_ident("if") {
                Some(vec![self.parse_if()?])
            } else {
                Some(self.parse_block()?)
            }
        } else {
            None
        };
        Ok(Stmt::If {
            cond,
            then_body,
            else_body,
            line: tok.line,
        })
    }

    fn parse_for(&mut self) -> Result<Stmt, ShaderError> {
        let tok = self.bump();
        self.expect_punct("(")?;
        let init = if self.peek().is_punct(";") {
            self.bump();
            None
        } else if self.peek().kind == TokKind::Ident {
            if let Some(ty) = DataType::from_name(&self.peek().text) {
                if !self.peek_at(1).is_punct("(") {
                    let decl = self.parse_local_decl_no_semi(ty)?;
                    self.expect_punct(";")?;
                    Some(Box::new(decl))
                } else {
                    let expr = self.parse_expression()?;
                    self.expect_punct(";")?;
                    Some(Box::new(Stmt::Expr(expr, tok.line)))
                }
            } else {
                let expr = self.parse_expression()?;
                self.expect_punct(";")?;
                Some(Box::new(Stmt::Expr(expr, tok.line)))
            }
        } else {
            let expr = self.parse_expression()?;
            self.expect_punct(";")?;
            Some(Box::new(Stmt::Expr(expr, tok.line)))
        };
        let cond = if self.peek().is_punct(";") {
            None
        } else {
            Some(self.parse_expression()?)
        };
        self.expect_punct(";")?;
        let step = if self.peek().is_punct(")") {
            None
        } else {
            let expr = self.parse_expression()?;
            Some(Box::new(Stmt::Expr(expr, tok.line)))
        };
        self.expect_punct(")")?;
        let body = self.parse_block()?;
        Ok(Stmt::For {
            init,
            cond,
            step,
            body,
            line: tok.line,
        })
    }

    fn parse_local_decl_no_semi(&mut self, ty: DataType) -> Result<Stmt, ShaderError> {
        let tok = self.bump();
        let name = self.expect_ident()?;
        let array_size = if self.peek().is_punct("[") {
            self.bump();
            let size_tok = self.peek().clone();
            let size = match size_tok.kind {
                TokKind::Int => {
                    self.bump();
                    size_tok.text.parse::<i64>().unwrap_or(0).max(0) as usize
                }
                _ => {
                    return Err(ShaderError::new(
                        size_tok.line,
                        size_tok.col,
                        "array size must be a constant integer",
                    ))
                }
            };
            self.expect_punct("]")?;
            Some(Expr::Int(size as i64, size_tok.line))
        } else {
            None
        };
        let init = if self.eat_punct("=") {
            Some(self.parse_expression()?)
        } else {
            None
        };
        Ok(Stmt::Decl {
            ty,
            name: name.text,
            array_size,
            init,
            line: tok.line,
        })
    }

    fn parse_while(&mut self) -> Result<Stmt, ShaderError> {
        let tok = self.bump();
        self.expect_punct("(")?;
        let cond = self.parse_expression()?;
        self.expect_punct(")")?;
        let body = self.parse_block()?;
        Ok(Stmt::While {
            cond,
            body,
            line: tok.line,
        })
    }

    fn parse_expression(&mut self) -> Result<Expr, ShaderError> {
        self.parse_ternary()
    }

    fn parse_ternary(&mut self) -> Result<Expr, ShaderError> {
        let cond = self.parse_binary(0)?;
        if self.peek().is_punct("?") {
            let tok = self.bump();
            let then_value = self.parse_expression()?;
            self.expect_punct(":")?;
            let else_value = self.parse_ternary()?;
            return Ok(Expr::Ternary {
                cond: Box::new(cond),
                then_value: Box::new(then_value),
                else_value: Box::new(else_value),
                line: tok.line,
            });
        }
        Ok(cond)
    }

    fn binary_op(&self) -> Option<(BinOp, u8)> {
        let tok = self.peek();
        if tok.kind != TokKind::Punct {
            return None;
        }
        let op = match tok.text.as_str() {
            "||" => (BinOp::LogicalOr, 1),
            "&&" => (BinOp::LogicalAnd, 2),
            "|" => (BinOp::BitOr, 3),
            "^" => (BinOp::BitXor, 4),
            "&" => (BinOp::BitAnd, 5),
            "==" => (BinOp::Equal, 6),
            "!=" => (BinOp::NotEqual, 6),
            "<" => (BinOp::Less, 7),
            "<=" => (BinOp::LessEqual, 7),
            ">" => (BinOp::Greater, 7),
            ">=" => (BinOp::GreaterEqual, 7),
            "<<" => (BinOp::ShiftLeft, 8),
            ">>" => (BinOp::ShiftRight, 8),
            "+" => (BinOp::Add, 9),
            "-" => (BinOp::Sub, 9),
            "*" => (BinOp::Mul, 10),
            "/" => (BinOp::Div, 10),
            "%" => (BinOp::Mod, 10),
            _ => return None,
        };
        Some(op)
    }

    fn parse_binary(&mut self, min_prec: u8) -> Result<Expr, ShaderError> {
        let mut lhs = self.parse_unary()?;
        while let Some((op, prec)) = self.binary_op() {
            if prec < min_prec {
                break;
            }
            let tok = self.bump();
            let rhs = self.parse_binary(prec + 1)?;
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                line: tok.line,
            };
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, ShaderError> {
        let tok = self.peek().clone();
        if tok.kind == TokKind::Punct {
            let op = match tok.text.as_str() {
                "-" => Some(UnOp::Neg),
                "!" => Some(UnOp::Not),
                "~" => Some(UnOp::BitNot),
                "++" => Some(UnOp::PreInc),
                "--" => Some(UnOp::PreDec),
                _ => None,
            };
            if let Some(op) = op {
                self.bump();
                let expr = self.parse_unary()?;
                return Ok(Expr::Unary {
                    op,
                    expr: Box::new(expr),
                    line: tok.line,
                });
            }
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, ShaderError> {
        let mut expr = self.parse_primary()?;
        loop {
            let tok = self.peek().clone();
            if tok.is_punct("[") {
                self.bump();
                let index = self.parse_expression()?;
                self.expect_punct("]")?;
                expr = Expr::Index {
                    base: Box::new(expr),
                    index: Box::new(index),
                    line: tok.line,
                };
                continue;
            }
            if tok.is_punct(".") {
                self.bump();
                let member = self.expect_ident()?;
                expr = Expr::Member {
                    base: Box::new(expr),
                    member: member.text,
                    line: tok.line,
                };
                continue;
            }
            if tok.is_punct("++") {
                self.bump();
                expr = Expr::Unary {
                    op: UnOp::PostInc,
                    expr: Box::new(expr),
                    line: tok.line,
                };
                continue;
            }
            if tok.is_punct("--") {
                self.bump();
                expr = Expr::Unary {
                    op: UnOp::PostDec,
                    expr: Box::new(expr),
                    line: tok.line,
                };
                continue;
            }
            break;
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, ShaderError> {
        let tok = self.peek().clone();
        match tok.kind {
            TokKind::Int => {
                self.bump();
                let value = if let Some(hex) = tok.text.strip_prefix("0x") {
                    i64::from_str_radix(hex, 16).unwrap_or(0)
                } else {
                    tok.text.parse::<i64>().unwrap_or(0)
                };
                Ok(Expr::Int(value, tok.line))
            }
            TokKind::Float => {
                self.bump();
                let value = tok.text.parse::<f64>().unwrap_or(0.0);
                Ok(Expr::Float(value, tok.line))
            }
            TokKind::Ident => {
                if tok.text == "true" {
                    self.bump();
                    return Ok(Expr::Bool(true, tok.line));
                }
                if tok.text == "false" {
                    self.bump();
                    return Ok(Expr::Bool(false, tok.line));
                }
                if self.peek_at(1).is_punct("(") {
                    self.bump();
                    self.expect_punct("(")?;
                    let mut args = Vec::new();
                    if !self.peek().is_punct(")") {
                        loop {
                            args.push(self.parse_expression()?);
                            if !self.eat_punct(",") {
                                break;
                            }
                        }
                    }
                    self.expect_punct(")")?;
                    return Ok(Expr::Call {
                        name: tok.text,
                        args,
                        line: tok.line,
                    });
                }
                if self.peek_at(1).is_punct("[") && DataType::from_name(&tok.text).is_some() {
                    self.bump();
                    self.bump();
                    self.expect_punct("]")?;
                    self.expect_punct("(")?;
                    let mut args = Vec::new();
                    if !self.peek().is_punct(")") {
                        loop {
                            args.push(self.parse_expression()?);
                            if !self.eat_punct(",") {
                                break;
                            }
                        }
                    }
                    self.expect_punct(")")?;
                    return Ok(Expr::Call {
                        name: format!("{}[]", tok.text),
                        args,
                        line: tok.line,
                    });
                }
                self.bump();
                Ok(Expr::Ident(tok.text, tok.line))
            }
            TokKind::Punct => {
                if tok.text == "(" {
                    self.bump();
                    let expr = self.parse_expression()?;
                    self.expect_punct(")")?;
                    return Ok(expr);
                }
                if tok.text == "[" {
                    self.bump();
                    let mut items = Vec::new();
                    if !self.peek().is_punct("]") {
                        loop {
                            items.push(self.parse_expression()?);
                            if !self.eat_punct(",") {
                                break;
                            }
                        }
                    }
                    self.expect_punct("]")?;
                    return Ok(Expr::Array(items, tok.line));
                }
                Err(ShaderError::new(
                    tok.line,
                    tok.col,
                    format!("unexpected token '{}' in expression", tok.text),
                ))
            }
            TokKind::Eof => Err(ShaderError::new(
                tok.line,
                tok.col,
                "unexpected end of file",
            )),
        }
    }
}
