use crate::ast::LiteralValue;
use crate::errors::{empty_expression_error, lexer_error};
use crate::json::{parse_json_literal, parse_json_string_only};
use crate::simd::{
    find_quote_or_escape, scan_digits_len, scan_identifier_len, skip_whitespace_len,
};
use pyo3::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Dot,
    Star,
    Rbracket,
    Comma,
    Colon,
    Current,
    Lparen,
    Rparen,
    Lbrace,
    Rbrace,
    UnquotedIdentifier,
    QuotedIdentifier,
    Flatten,
    Filter,
    Lbracket,
    Literal,
    Or,
    Pipe,
    And,
    Expref,
    Number,
    Lte,
    Lt,
    Gte,
    Gt,
    Ne,
    Not,
    Eq,
    Eof,
}

impl TokenKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TokenKind::Dot => "dot",
            TokenKind::Star => "star",
            TokenKind::Rbracket => "rbracket",
            TokenKind::Comma => "comma",
            TokenKind::Colon => "colon",
            TokenKind::Current => "current",
            TokenKind::Lparen => "lparen",
            TokenKind::Rparen => "rparen",
            TokenKind::Lbrace => "lbrace",
            TokenKind::Rbrace => "rbrace",
            TokenKind::UnquotedIdentifier => "unquoted_identifier",
            TokenKind::QuotedIdentifier => "quoted_identifier",
            TokenKind::Flatten => "flatten",
            TokenKind::Filter => "filter",
            TokenKind::Lbracket => "lbracket",
            TokenKind::Literal => "literal",
            TokenKind::Or => "or",
            TokenKind::Pipe => "pipe",
            TokenKind::And => "and",
            TokenKind::Expref => "expref",
            TokenKind::Number => "number",
            TokenKind::Lte => "lte",
            TokenKind::Lt => "lt",
            TokenKind::Gte => "gte",
            TokenKind::Gt => "gt",
            TokenKind::Ne => "ne",
            TokenKind::Not => "not",
            TokenKind::Eq => "eq",
            TokenKind::Eof => "eof",
        }
    }

    pub fn binding_power(self) -> u8 {
        match self {
            TokenKind::Eof
            | TokenKind::UnquotedIdentifier
            | TokenKind::QuotedIdentifier
            | TokenKind::Literal
            | TokenKind::Rbracket
            | TokenKind::Rparen
            | TokenKind::Comma
            | TokenKind::Rbrace
            | TokenKind::Number
            | TokenKind::Current
            | TokenKind::Expref
            | TokenKind::Colon => 0,
            TokenKind::Pipe => 1,
            TokenKind::Or => 2,
            TokenKind::And => 3,
            TokenKind::Eq
            | TokenKind::Gt
            | TokenKind::Lt
            | TokenKind::Gte
            | TokenKind::Lte
            | TokenKind::Ne => 5,
            TokenKind::Flatten => 9,
            TokenKind::Star => 20,
            TokenKind::Filter => 21,
            TokenKind::Dot => 40,
            TokenKind::Not => 45,
            TokenKind::Lbrace => 50,
            TokenKind::Lbracket => 55,
            TokenKind::Lparen => 60,
        }
    }
}

#[derive(Debug, Clone)]
pub enum TokenValue {
    Str(String),
    Int(isize),
    Literal(LiteralValue),
    None,
}

impl TokenValue {
    pub fn to_py<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        match self {
            TokenValue::Str(s) => Ok(s.into_pyobject(py)?.into_any()),
            TokenValue::Int(i) => Ok((*i).into_pyobject(py)?.into_any()),
            TokenValue::Literal(lit) => lit.to_py(py),
            TokenValue::None => Ok("".into_pyobject(py)?.into_any()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub value: TokenValue,
    pub start_byte: usize,
}

#[inline]
pub fn char_offset(expr: &str, byte_pos: usize) -> usize {
    expr[..byte_pos.min(expr.len())].chars().count()
}

pub fn tokenize(py: Python<'_>, expr: &str) -> PyResult<Vec<Token>> {
    if expr.is_empty() {
        return Err(empty_expression_error(py));
    }
    let bytes = expr.as_bytes();
    let len = bytes.len();
    let mut pos = 0;
    let mut tokens = Vec::with_capacity((len / 3).max(8));

    while pos < len {
        let b = bytes[pos];
        match b {
            b' ' | b'\t' | b'\n' | b'\r' => {
                pos += skip_whitespace_len(&bytes[pos..]);
            }
            b'.' => {
                tokens.push(Token {
                    kind: TokenKind::Dot,
                    value: TokenValue::Str(".".to_string()),
                    start_byte: pos,
                });
                pos += 1;
            }
            b'*' => {
                tokens.push(Token {
                    kind: TokenKind::Star,
                    value: TokenValue::Str("*".to_string()),
                    start_byte: pos,
                });
                pos += 1;
            }
            b']' => {
                tokens.push(Token {
                    kind: TokenKind::Rbracket,
                    value: TokenValue::Str("]".to_string()),
                    start_byte: pos,
                });
                pos += 1;
            }
            b',' => {
                tokens.push(Token {
                    kind: TokenKind::Comma,
                    value: TokenValue::Str(",".to_string()),
                    start_byte: pos,
                });
                pos += 1;
            }
            b':' => {
                tokens.push(Token {
                    kind: TokenKind::Colon,
                    value: TokenValue::Str(":".to_string()),
                    start_byte: pos,
                });
                pos += 1;
            }
            b'@' => {
                tokens.push(Token {
                    kind: TokenKind::Current,
                    value: TokenValue::Str("@".to_string()),
                    start_byte: pos,
                });
                pos += 1;
            }
            b'(' => {
                tokens.push(Token {
                    kind: TokenKind::Lparen,
                    value: TokenValue::Str("(".to_string()),
                    start_byte: pos,
                });
                pos += 1;
            }
            b')' => {
                tokens.push(Token {
                    kind: TokenKind::Rparen,
                    value: TokenValue::Str(")".to_string()),
                    start_byte: pos,
                });
                pos += 1;
            }
            b'{' => {
                tokens.push(Token {
                    kind: TokenKind::Lbrace,
                    value: TokenValue::Str("{".to_string()),
                    start_byte: pos,
                });
                pos += 1;
            }
            b'}' => {
                tokens.push(Token {
                    kind: TokenKind::Rbrace,
                    value: TokenValue::Str("}".to_string()),
                    start_byte: pos,
                });
                pos += 1;
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let start = pos;
                let id_len = scan_identifier_len(&bytes[pos..]);
                pos += id_len;
                tokens.push(Token {
                    kind: TokenKind::UnquotedIdentifier,
                    value: TokenValue::Str(expr[start..pos].to_string()),
                    start_byte: start,
                });
            }
            b'[' => {
                let start = pos;
                if pos + 1 < len && bytes[pos + 1] == b']' {
                    tokens.push(Token {
                        kind: TokenKind::Flatten,
                        value: TokenValue::Str("[]".to_string()),
                        start_byte: start,
                    });
                    pos += 2;
                } else if pos + 1 < len && bytes[pos + 1] == b'?' {
                    tokens.push(Token {
                        kind: TokenKind::Filter,
                        value: TokenValue::Str("[?".to_string()),
                        start_byte: start,
                    });
                    pos += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Lbracket,
                        value: TokenValue::Str("[".to_string()),
                        start_byte: start,
                    });
                    pos += 1;
                }
            }
            b'\'' => {
                let start = pos;
                let (raw, next_pos) = consume_until(py, expr, bytes, pos, b'\'')?;
                let unescaped = raw.replace("\\'", "'");
                tokens.push(Token {
                    kind: TokenKind::Literal,
                    value: TokenValue::Literal(LiteralValue::String(unescaped)),
                    start_byte: start,
                });
                pos = next_pos;
            }
            b'`' => {
                let start = pos;
                let (raw, next_pos) = consume_until(py, expr, bytes, pos, b'`')?;
                let lexeme = raw.replace("\\`", "`");
                let lit = match parse_json_literal(&lexeme) {
                    Ok(v) => v,
                    Err(_) => {
                        let trimmed = lexeme.trim_start();
                        let quoted = format!("\"{}\"", trimmed);
                        match parse_json_literal(&quoted) {
                            Ok(v) => v,
                            Err(_) => {
                                return Err(lexer_error(
                                    py,
                                    char_offset(expr, start),
                                    &expr[start..],
                                    &format!("Bad token {}", lexeme),
                                    expr,
                                ));
                            }
                        }
                    }
                };
                tokens.push(Token {
                    kind: TokenKind::Literal,
                    value: TokenValue::Literal(lit),
                    start_byte: start,
                });
                pos = next_pos;
            }
            b'"' => {
                let start = pos;
                let (raw, next_pos) = consume_until(py, expr, bytes, pos, b'"')?;
                let quoted = format!("\"{}\"", raw);
                let parsed = parse_json_string_only(&quoted).map_err(|msg| {
                    lexer_error(py, char_offset(expr, start), &quoted, &msg, expr)
                })?;
                tokens.push(Token {
                    kind: TokenKind::QuotedIdentifier,
                    value: TokenValue::Str(parsed),
                    start_byte: start,
                });
                pos = next_pos;
            }
            b'|' => {
                let start = pos;
                if pos + 1 < len && bytes[pos + 1] == b'|' {
                    tokens.push(Token {
                        kind: TokenKind::Or,
                        value: TokenValue::Str("||".to_string()),
                        start_byte: start,
                    });
                    pos += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Pipe,
                        value: TokenValue::Str("|".to_string()),
                        start_byte: start,
                    });
                    pos += 1;
                }
            }
            b'&' => {
                let start = pos;
                if pos + 1 < len && bytes[pos + 1] == b'&' {
                    tokens.push(Token {
                        kind: TokenKind::And,
                        value: TokenValue::Str("&&".to_string()),
                        start_byte: start,
                    });
                    pos += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Expref,
                        value: TokenValue::Str("&".to_string()),
                        start_byte: start,
                    });
                    pos += 1;
                }
            }
            b'0'..=b'9' => {
                let start = pos;
                let dlen = scan_digits_len(&bytes[pos..]);
                pos += dlen;
                let num: isize = expr[start..pos].parse().map_err(|_| {
                    lexer_error(
                        py,
                        char_offset(expr, start),
                        &expr[start..pos],
                        "Invalid number",
                        expr,
                    )
                })?;
                tokens.push(Token {
                    kind: TokenKind::Number,
                    value: TokenValue::Int(num),
                    start_byte: start,
                });
            }
            b'-' => {
                let start = pos;
                let dlen = scan_digits_len(&bytes[pos + 1..]);
                if dlen > 0 {
                    pos += 1 + dlen;
                    let num: isize = expr[start..pos].parse().map_err(|_| {
                        lexer_error(
                            py,
                            char_offset(expr, start),
                            &expr[start..pos],
                            "Invalid number",
                            expr,
                        )
                    })?;
                    tokens.push(Token {
                        kind: TokenKind::Number,
                        value: TokenValue::Int(num),
                        start_byte: start,
                    });
                } else {
                    return Err(lexer_error(
                        py,
                        char_offset(expr, start),
                        "-",
                        "Unknown token '-'",
                        expr,
                    ));
                }
            }
            b'<' => {
                let start = pos;
                if pos + 1 < len && bytes[pos + 1] == b'=' {
                    tokens.push(Token {
                        kind: TokenKind::Lte,
                        value: TokenValue::Str("<=".to_string()),
                        start_byte: start,
                    });
                    pos += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Lt,
                        value: TokenValue::Str("<".to_string()),
                        start_byte: start,
                    });
                    pos += 1;
                }
            }
            b'>' => {
                let start = pos;
                if pos + 1 < len && bytes[pos + 1] == b'=' {
                    tokens.push(Token {
                        kind: TokenKind::Gte,
                        value: TokenValue::Str(">=".to_string()),
                        start_byte: start,
                    });
                    pos += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Gt,
                        value: TokenValue::Str(">".to_string()),
                        start_byte: start,
                    });
                    pos += 1;
                }
            }
            b'!' => {
                let start = pos;
                if pos + 1 < len && bytes[pos + 1] == b'=' {
                    tokens.push(Token {
                        kind: TokenKind::Ne,
                        value: TokenValue::Str("!=".to_string()),
                        start_byte: start,
                    });
                    pos += 2;
                } else {
                    tokens.push(Token {
                        kind: TokenKind::Not,
                        value: TokenValue::Str("!".to_string()),
                        start_byte: start,
                    });
                    pos += 1;
                }
            }
            b'=' => {
                let start = pos;
                if pos + 1 < len && bytes[pos + 1] == b'=' {
                    tokens.push(Token {
                        kind: TokenKind::Eq,
                        value: TokenValue::Str("==".to_string()),
                        start_byte: start,
                    });
                    pos += 2;
                } else {
                    let err_pos = if pos + 1 >= len {
                        char_offset(expr, pos + 1)
                    } else {
                        char_offset(expr, start)
                    };
                    return Err(lexer_error(py, err_pos, "=", "Unknown token '='", expr));
                }
            }
            _ => {
                let ch = expr[pos..].chars().next().unwrap_or('\0');
                let ch_str = ch.to_string();
                return Err(lexer_error(
                    py,
                    char_offset(expr, pos),
                    &ch_str,
                    &format!("Unknown token {}", ch_str),
                    expr,
                ));
            }
        }
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        value: TokenValue::None,
        start_byte: len,
    });
    Ok(tokens)
}

fn consume_until(
    py: Python<'_>,
    expr: &str,
    bytes: &[u8],
    start_quote_pos: usize,
    delimiter: u8,
) -> PyResult<(String, usize)> {
    let mut pos = start_quote_pos + 1;
    let mut out = String::new();
    while pos < bytes.len() {
        let rest = &bytes[pos..];
        let hit = find_quote_or_escape(rest, delimiter);
        if hit >= rest.len() {
            return Err(lexer_error(
                py,
                char_offset(expr, start_quote_pos),
                &expr[start_quote_pos..],
                &format!("Unclosed {} delimiter", delimiter as char),
                expr,
            ));
        }
        out.push_str(&expr[pos..pos + hit]);
        let found = rest[hit];
        pos += hit + 1;
        if found == delimiter {
            return Ok((out, pos));
        }
        // Backslash escape: keep backslash and next char (if any)
        out.push('\\');
        if pos >= bytes.len() {
            return Err(lexer_error(
                py,
                char_offset(expr, start_quote_pos),
                &expr[start_quote_pos..],
                &format!("Unclosed {} delimiter", delimiter as char),
                expr,
            ));
        }
        let next_ch = expr[pos..].chars().next().ok_or_else(|| {
            lexer_error(
                py,
                char_offset(expr, start_quote_pos),
                &expr[start_quote_pos..],
                &format!("Unclosed {} delimiter", delimiter as char),
                expr,
            )
        })?;
        out.push(next_ch);
        pos += next_ch.len_utf8();
    }
    Err(lexer_error(
        py,
        char_offset(expr, start_quote_pos),
        &expr[start_quote_pos..],
        &format!("Unclosed {} delimiter", delimiter as char),
        expr,
    ))
}
