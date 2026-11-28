use crate::ast::{CompOp, Expr};
use crate::errors::{incomplete_expression_error, parse_error};
use crate::lexer::{char_offset, tokenize, Token, TokenKind, TokenValue};
use pyo3::prelude::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

const PROJECTION_STOP: u8 = 10;
const MAX_PARSE_DEPTH: usize = 512;
const MAX_CACHE_SIZE: usize = 512;

struct ExprCache {
    map: HashMap<String, Arc<Expr>>,
    order: Vec<String>,
}

fn global_cache() -> &'static Mutex<ExprCache> {
    static CACHE: OnceLock<Mutex<ExprCache>> = OnceLock::new();
    CACHE.get_or_init(|| {
        Mutex::new(ExprCache {
            map: HashMap::with_capacity(MAX_CACHE_SIZE),
            order: Vec::with_capacity(MAX_CACHE_SIZE),
        })
    })
}

pub fn purge_cache() {
    if let Ok(mut guard) = global_cache().lock() {
        guard.map.clear();
        guard.order.clear();
    }
}

pub fn parse_cached(py: Python<'_>, expr: &str) -> PyResult<Arc<Expr>> {
    if let Ok(guard) = global_cache().lock() {
        if let Some(hit) = guard.map.get(expr) {
            return Ok(Arc::clone(hit));
        }
    }
    let parsed = Arc::new(parse_uncached(py, expr)?);
    if let Ok(mut guard) = global_cache().lock() {
        if !guard.map.contains_key(expr) {
            if guard.map.len() >= MAX_CACHE_SIZE && !guard.order.is_empty() {
                let oldest = guard.order.remove(0);
                guard.map.remove(&oldest);
            }
            let key = expr.to_string();
            guard.order.push(key.clone());
            guard.map.insert(key, Arc::clone(&parsed));
        }
    }
    Ok(parsed)
}

pub fn parse_uncached(py: Python<'_>, expr: &str) -> PyResult<Expr> {
    let tokens = tokenize(py, expr)?;
    let mut parser = Parser {
        py,
        expr,
        tokens,
        index: 0,
    };
    let parsed = parser.expression(0, 0)?;
    if parser.current_kind() != TokenKind::Eof {
        let tok = parser.lookahead_token(0);
        let val = tok.value.to_py(py)?;
        let msg = format!("Unexpected token: {}", val.str()?);
        return Err(parse_error(
            py,
            char_offset(expr, tok.start_byte),
            &val,
            tok.kind.as_str(),
            &msg,
            expr,
        ));
    }
    Ok(parsed)
}

struct Parser<'py, 'a> {
    py: Python<'py>,
    expr: &'a str,
    tokens: Vec<Token>,
    index: usize,
}

impl<'py, 'a> Parser<'py, 'a> {
    #[inline]
    fn current_kind(&self) -> TokenKind {
        self.tokens[self.index].kind
    }

    #[inline]
    fn lookahead_kind(&self, offset: usize) -> TokenKind {
        let idx = (self.index + offset).min(self.tokens.len() - 1);
        self.tokens[idx].kind
    }

    #[inline]
    fn lookahead_token(&self, offset: usize) -> &Token {
        let idx = (self.index + offset).min(self.tokens.len() - 1);
        &self.tokens[idx]
    }

    #[inline]
    fn advance(&mut self) {
        if self.index + 1 < self.tokens.len() {
            self.index += 1;
        }
    }

    fn raise_parse_error_for_token(&self, tok: &Token, reason: &str) -> PyErr {
        let val = match tok.value.to_py(self.py) {
            Ok(v) => v,
            Err(e) => return e,
        };
        parse_error(
            self.py,
            char_offset(self.expr, tok.start_byte),
            &val,
            tok.kind.as_str(),
            reason,
            self.expr,
        )
    }

    fn raise_parse_error_maybe_eof(&self, expected: &str, tok: &Token) -> PyErr {
        if tok.kind == TokenKind::Eof {
            return incomplete_expression_error(self.py, self.expr);
        }
        let msg = format!("Expecting: {}, got: {}", expected, tok.kind.as_str());
        self.raise_parse_error_for_token(tok, &msg)
    }

    fn match_token(&mut self, expected: TokenKind) -> PyResult<()> {
        if self.current_kind() == expected {
            self.advance();
            Ok(())
        } else {
            let tok = self.lookahead_token(0).clone();
            Err(self.raise_parse_error_maybe_eof(expected.as_str(), &tok))
        }
    }

    fn expression(&mut self, binding_power: u8, depth: usize) -> PyResult<Expr> {
        if depth > MAX_PARSE_DEPTH {
            let tok = self.lookahead_token(0).clone();
            return Err(self.raise_parse_error_for_token(&tok, "Maximum expression depth exceeded"));
        }
        let left_tok = self.lookahead_token(0).clone();
        self.advance();
        let mut left = self.nud(&left_tok, depth + 1)?;
        let mut cur = self.current_kind();
        while binding_power < cur.binding_power() {
            self.advance();
            left = self.led(cur, left, depth + 1)?;
            cur = self.current_kind();
        }
        Ok(left)
    }

    fn nud(&mut self, tok: &Token, depth: usize) -> PyResult<Expr> {
        match tok.kind {
            TokenKind::Literal => match &tok.value {
                TokenValue::Literal(v) => Ok(Expr::Literal(v.clone())),
                _ => unreachable!(),
            },
            TokenKind::UnquotedIdentifier => match &tok.value {
                TokenValue::Str(s) => Ok(Expr::Field(s.clone())),
                _ => unreachable!(),
            },
            TokenKind::QuotedIdentifier => {
                let name = match &tok.value {
                    TokenValue::Str(s) => s.clone(),
                    _ => unreachable!(),
                };
                if self.current_kind() == TokenKind::Lparen {
                    let t = self.lookahead_token(0);
                    let val = t.value.to_py(self.py)?;
                    return Err(parse_error(
                        self.py,
                        0,
                        &val,
                        t.kind.as_str(),
                        "Quoted identifier not allowed for function names.",
                        self.expr,
                    ));
                }
                Ok(Expr::Field(name))
            }
            TokenKind::Star => {
                let right = if self.current_kind() == TokenKind::Rbracket {
                    Expr::Identity
                } else {
                    self.parse_projection_rhs(TokenKind::Star.binding_power(), depth)?
                };
                Ok(Expr::ValueProjection {
                    left: Box::new(Expr::Identity),
                    right: Box::new(right),
                })
            }
            TokenKind::Filter => self.led(TokenKind::Filter, Expr::Identity, depth),
            TokenKind::Lbrace => self.parse_multi_select_hash(depth),
            TokenKind::Lparen => {
                let e = self.expression(0, depth)?;
                self.match_token(TokenKind::Rparen)?;
                Ok(e)
            }
            TokenKind::Flatten => {
                let left = Expr::Flatten(Box::new(Expr::Identity));
                let right = self.parse_projection_rhs(TokenKind::Flatten.binding_power(), depth)?;
                Ok(Expr::Projection {
                    left: Box::new(left),
                    right: Box::new(right),
                })
            }
            TokenKind::Not => {
                let e = self.expression(TokenKind::Not.binding_power(), depth)?;
                Ok(Expr::Not(Box::new(e)))
            }
            TokenKind::Lbracket => {
                let cur = self.current_kind();
                if cur == TokenKind::Number || cur == TokenKind::Colon {
                    let right = self.parse_index_expression()?;
                    self.project_if_slice(Expr::Identity, right, depth)
                } else if cur == TokenKind::Star && self.lookahead_kind(1) == TokenKind::Rbracket {
                    self.advance();
                    self.advance();
                    let right =
                        self.parse_projection_rhs(TokenKind::Star.binding_power(), depth)?;
                    Ok(Expr::Projection {
                        left: Box::new(Expr::Identity),
                        right: Box::new(right),
                    })
                } else {
                    self.parse_multi_select_list(depth)
                }
            }
            TokenKind::Current => Ok(Expr::Current),
            TokenKind::Expref => {
                let e = self.expression(TokenKind::Expref.binding_power(), depth)?;
                Ok(Expr::Expref(Box::new(e)))
            }
            TokenKind::Eof => Err(incomplete_expression_error(self.py, self.expr)),
            _ => Err(self.raise_parse_error_for_token(tok, "invalid token")),
        }
    }

    fn led(&mut self, kind: TokenKind, left: Expr, depth: usize) -> PyResult<Expr> {
        match kind {
            TokenKind::Dot => {
                if self.current_kind() != TokenKind::Star {
                    let right = self.parse_dot_rhs(TokenKind::Dot.binding_power(), depth)?;
                    match left {
                        Expr::Subexpression(mut children) => {
                            children.push(right);
                            Ok(Expr::Subexpression(children))
                        }
                        other => Ok(Expr::Subexpression(vec![other, right])),
                    }
                } else {
                    self.advance();
                    let right = self.parse_projection_rhs(TokenKind::Dot.binding_power(), depth)?;
                    Ok(Expr::ValueProjection {
                        left: Box::new(left),
                        right: Box::new(right),
                    })
                }
            }
            TokenKind::Pipe => {
                let right = self.expression(TokenKind::Pipe.binding_power(), depth)?;
                Ok(Expr::Pipe(Box::new(left), Box::new(right)))
            }
            TokenKind::Or => {
                let right = self.expression(TokenKind::Or.binding_power(), depth)?;
                Ok(Expr::Or(Box::new(left), Box::new(right)))
            }
            TokenKind::And => {
                let right = self.expression(TokenKind::And.binding_power(), depth)?;
                Ok(Expr::And(Box::new(left), Box::new(right)))
            }
            TokenKind::Lparen => {
                let name = match left {
                    Expr::Field(n) => n,
                    _ => {
                        let prev_idx = self.index.saturating_sub(2);
                        let prev_t = &self.tokens[prev_idx];
                        let val = prev_t.value.to_py(self.py)?;
                        let msg = format!("Invalid function name '{}'", val.str()?);
                        return Err(parse_error(
                            self.py,
                            char_offset(self.expr, prev_t.start_byte),
                            &val,
                            prev_t.kind.as_str(),
                            &msg,
                            self.expr,
                        ));
                    }
                };
                let mut args = Vec::new();
                while self.current_kind() != TokenKind::Rparen {
                    let e = self.expression(0, depth)?;
                    if self.current_kind() == TokenKind::Comma {
                        self.match_token(TokenKind::Comma)?;
                    }
                    args.push(e);
                }
                self.match_token(TokenKind::Rparen)?;
                Ok(Expr::Function { name, args })
            }
            TokenKind::Filter => {
                let condition = self.expression(0, depth)?;
                self.match_token(TokenKind::Rbracket)?;
                let right = if self.current_kind() == TokenKind::Flatten {
                    Expr::Identity
                } else {
                    self.parse_projection_rhs(TokenKind::Filter.binding_power(), depth)?
                };
                Ok(Expr::FilterProjection {
                    left: Box::new(left),
                    right: Box::new(right),
                    condition: Box::new(condition),
                })
            }
            TokenKind::Eq => self.parse_comparator(left, CompOp::Eq, TokenKind::Eq, depth),
            TokenKind::Ne => self.parse_comparator(left, CompOp::Ne, TokenKind::Ne, depth),
            TokenKind::Gt => self.parse_comparator(left, CompOp::Gt, TokenKind::Gt, depth),
            TokenKind::Gte => self.parse_comparator(left, CompOp::Gte, TokenKind::Gte, depth),
            TokenKind::Lt => self.parse_comparator(left, CompOp::Lt, TokenKind::Lt, depth),
            TokenKind::Lte => self.parse_comparator(left, CompOp::Lte, TokenKind::Lte, depth),
            TokenKind::Flatten => {
                let flat = Expr::Flatten(Box::new(left));
                let right = self.parse_projection_rhs(TokenKind::Flatten.binding_power(), depth)?;
                Ok(Expr::Projection {
                    left: Box::new(flat),
                    right: Box::new(right),
                })
            }
            TokenKind::Lbracket => {
                let cur = self.current_kind();
                if cur == TokenKind::Number || cur == TokenKind::Colon {
                    let right = self.parse_index_expression()?;
                    match left {
                        Expr::IndexExpression(mut children) => {
                            children.push(right);
                            Ok(Expr::IndexExpression(children))
                        }
                        other => self.project_if_slice(other, right, depth),
                    }
                } else {
                    self.match_token(TokenKind::Star)?;
                    self.match_token(TokenKind::Rbracket)?;
                    let right =
                        self.parse_projection_rhs(TokenKind::Star.binding_power(), depth)?;
                    Ok(Expr::Projection {
                        left: Box::new(left),
                        right: Box::new(right),
                    })
                }
            }
            _ => {
                let prev_idx = self.index.saturating_sub(1);
                let tok = &self.tokens[prev_idx];
                Err(self.raise_parse_error_for_token(tok, "invalid token"))
            }
        }
    }

    fn parse_comparator(
        &mut self,
        left: Expr,
        op: CompOp,
        kind: TokenKind,
        depth: usize,
    ) -> PyResult<Expr> {
        let right = self.expression(kind.binding_power(), depth)?;
        Ok(Expr::Comparator {
            op,
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    fn parse_index_expression(&mut self) -> PyResult<Expr> {
        if self.lookahead_kind(0) == TokenKind::Colon || self.lookahead_kind(1) == TokenKind::Colon
        {
            self.parse_slice_expression()
        } else {
            let num = match self.lookahead_token(0).value {
                TokenValue::Int(i) => i,
                _ => unreachable!(),
            };
            self.advance();
            self.match_token(TokenKind::Rbracket)?;
            Ok(Expr::Index(num))
        }
    }

    fn parse_slice_expression(&mut self) -> PyResult<Expr> {
        let mut parts: [Option<isize>; 3] = [None, None, None];
        let mut idx = 0usize;
        while self.current_kind() != TokenKind::Rbracket && idx < 3 {
            match self.current_kind() {
                TokenKind::Colon => {
                    idx += 1;
                    if idx == 3 {
                        let tok = self.lookahead_token(0).clone();
                        return Err(self.raise_parse_error_for_token(&tok, "syntax error"));
                    }
                    self.advance();
                }
                TokenKind::Number => {
                    let num = match self.lookahead_token(0).value {
                        TokenValue::Int(i) => i,
                        _ => unreachable!(),
                    };
                    parts[idx] = Some(num);
                    self.advance();
                }
                _ => {
                    let tok = self.lookahead_token(0).clone();
                    return Err(self.raise_parse_error_for_token(&tok, "syntax error"));
                }
            }
        }
        self.match_token(TokenKind::Rbracket)?;
        Ok(Expr::Slice {
            start: parts[0],
            stop: parts[1],
            step: parts[2],
        })
    }

    fn project_if_slice(&mut self, left: Expr, right: Expr, depth: usize) -> PyResult<Expr> {
        let is_slice = matches!(right, Expr::Slice { .. });
        let index_expr = Expr::IndexExpression(vec![left, right]);
        if is_slice {
            let rhs = self.parse_projection_rhs(TokenKind::Star.binding_power(), depth)?;
            Ok(Expr::Projection {
                left: Box::new(index_expr),
                right: Box::new(rhs),
            })
        } else {
            Ok(index_expr)
        }
    }

    fn parse_multi_select_list(&mut self, depth: usize) -> PyResult<Expr> {
        let mut exprs = Vec::new();
        loop {
            let e = self.expression(0, depth)?;
            exprs.push(e);
            if self.current_kind() == TokenKind::Rbracket {
                break;
            }
            self.match_token(TokenKind::Comma)?;
        }
        self.match_token(TokenKind::Rbracket)?;
        Ok(Expr::MultiSelectList(exprs))
    }

    fn parse_multi_select_hash(&mut self, depth: usize) -> PyResult<Expr> {
        let mut pairs = Vec::new();
        loop {
            let key_tok = self.lookahead_token(0).clone();
            if key_tok.kind != TokenKind::QuotedIdentifier
                && key_tok.kind != TokenKind::UnquotedIdentifier
            {
                return Err(self.raise_parse_error_maybe_eof(
                    "['quoted_identifier', 'unquoted_identifier']",
                    &key_tok,
                ));
            }
            self.advance();
            let key_name = match key_tok.value {
                TokenValue::Str(s) => s,
                _ => unreachable!(),
            };
            self.match_token(TokenKind::Colon)?;
            let val = self.expression(0, depth)?;
            pairs.push((key_name, val));
            if self.current_kind() == TokenKind::Comma {
                self.match_token(TokenKind::Comma)?;
            } else if self.current_kind() == TokenKind::Rbrace {
                self.match_token(TokenKind::Rbrace)?;
                break;
            } else {
                let tok = self.lookahead_token(0).clone();
                return Err(self.raise_parse_error_maybe_eof("rbrace", &tok));
            }
        }
        Ok(Expr::MultiSelectDict(pairs))
    }

    fn parse_projection_rhs(&mut self, binding_power: u8, depth: usize) -> PyResult<Expr> {
        let cur = self.current_kind();
        if cur.binding_power() < PROJECTION_STOP {
            Ok(Expr::Identity)
        } else if cur == TokenKind::Lbracket || cur == TokenKind::Filter {
            self.expression(binding_power, depth)
        } else if cur == TokenKind::Dot {
            self.match_token(TokenKind::Dot)?;
            self.parse_dot_rhs(binding_power, depth)
        } else {
            let tok = self.lookahead_token(0).clone();
            Err(self.raise_parse_error_for_token(&tok, "syntax error"))
        }
    }

    fn parse_dot_rhs(&mut self, binding_power: u8, depth: usize) -> PyResult<Expr> {
        let cur = self.current_kind();
        if matches!(
            cur,
            TokenKind::QuotedIdentifier | TokenKind::UnquotedIdentifier | TokenKind::Star
        ) {
            self.expression(binding_power, depth)
        } else if cur == TokenKind::Lbracket {
            self.match_token(TokenKind::Lbracket)?;
            self.parse_multi_select_list(depth)
        } else if cur == TokenKind::Lbrace {
            self.match_token(TokenKind::Lbrace)?;
            self.parse_multi_select_hash(depth)
        } else {
            let tok = self.lookahead_token(0).clone();
            let msg = format!(
                "Expecting: ['quoted_identifier', 'unquoted_identifier', 'lbracket', 'lbrace'], got: {}",
                tok.kind.as_str()
            );
            Err(self.raise_parse_error_for_token(&tok, &msg))
        }
    }
}
