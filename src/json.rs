use crate::ast::LiteralValue;
use crate::simd::find_quote_or_escape;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyString};

pub fn parse_json_literal(input: &str) -> Result<LiteralValue, String> {
    let mut p = JsonParser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    p.skip_ws();
    let val = p.parse_value(0)?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err(format!("Extra data at byte {}", p.pos));
    }
    Ok(val)
}

pub fn parse_json_string_only(input: &str) -> Result<String, String> {
    let mut p = JsonParser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    let s = p.parse_string()?;
    if p.pos != p.bytes.len() {
        return Err("Extra data".to_string());
    }
    Ok(s)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    #[inline]
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<LiteralValue, String> {
        if depth > 256 {
            return Err("JSON literal nesting too deep".to_string());
        }
        self.skip_ws();
        if self.pos >= self.bytes.len() {
            return Err("Unexpected end of JSON input".to_string());
        }
        match self.bytes[self.pos] {
            b'n' => {
                if self.bytes[self.pos..].starts_with(b"null") {
                    self.pos += 4;
                    Ok(LiteralValue::Null)
                } else {
                    Err("Invalid literal".to_string())
                }
            }
            b't' => {
                if self.bytes[self.pos..].starts_with(b"true") {
                    self.pos += 4;
                    Ok(LiteralValue::Bool(true))
                } else {
                    Err("Invalid literal".to_string())
                }
            }
            b'f' => {
                if self.bytes[self.pos..].starts_with(b"false") {
                    self.pos += 5;
                    Ok(LiteralValue::Bool(false))
                } else {
                    Err("Invalid literal".to_string())
                }
            }
            b'"' => Ok(LiteralValue::String(self.parse_string()?)),
            b'[' => self.parse_array(depth + 1),
            b'{' => self.parse_object(depth + 1),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err("Expecting value".to_string()),
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<LiteralValue, String> {
        self.pos += 1; // '['
        self.skip_ws();
        let mut items = Vec::new();
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b']' {
            self.pos += 1;
            return Ok(LiteralValue::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                return Err("Unterminated array".to_string());
            }
            match self.bytes[self.pos] {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Ok(LiteralValue::Array(items));
                }
                _ => return Err("Expected ',' or ']'".to_string()),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<LiteralValue, String> {
        self.pos += 1; // '{'
        self.skip_ws();
        let mut pairs = Vec::new();
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'}' {
            self.pos += 1;
            return Ok(LiteralValue::Object(pairs));
        }
        loop {
            self.skip_ws();
            if self.pos >= self.bytes.len() || self.bytes[self.pos] != b'"' {
                return Err("Expecting property name enclosed in double quotes".to_string());
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.pos >= self.bytes.len() || self.bytes[self.pos] != b':' {
                return Err("Expecting ':' delimiter".to_string());
            }
            self.pos += 1;
            let val = self.parse_value(depth)?;
            pairs.push((key, val));
            self.skip_ws();
            if self.pos >= self.bytes.len() {
                return Err("Unterminated object".to_string());
            }
            match self.bytes[self.pos] {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Ok(LiteralValue::Object(pairs));
                }
                _ => return Err("Expecting ',' or '}'".to_string()),
            }
        }
    }

    fn parse_number(&mut self) -> Result<LiteralValue, String> {
        let start = self.pos;
        if self.bytes[self.pos] == b'-' {
            self.pos += 1;
        }
        if self.pos >= self.bytes.len() {
            return Err("Invalid number".to_string());
        }
        if self.bytes[self.pos] == b'0' {
            self.pos += 1;
        } else if self.bytes[self.pos].is_ascii_digit() {
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
        } else {
            return Err("Invalid number".to_string());
        }

        let mut is_float = false;
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'.' {
            is_float = true;
            self.pos += 1;
            if self.pos >= self.bytes.len() || !self.bytes[self.pos].is_ascii_digit() {
                return Err("Invalid number".to_string());
            }
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
        }
        if self.pos < self.bytes.len()
            && (self.bytes[self.pos] == b'e' || self.bytes[self.pos] == b'E')
        {
            is_float = true;
            self.pos += 1;
            if self.pos < self.bytes.len()
                && (self.bytes[self.pos] == b'+' || self.bytes[self.pos] == b'-')
            {
                self.pos += 1;
            }
            if self.pos >= self.bytes.len() || !self.bytes[self.pos].is_ascii_digit() {
                return Err("Invalid number".to_string());
            }
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
        }

        // SAFETY: start..self.pos only contains ASCII bytes validated above.
        let s = unsafe { std::str::from_utf8_unchecked(&self.bytes[start..self.pos]) };
        if is_float {
            let f: f64 = s.parse().map_err(|_| "Invalid float".to_string())?;
            Ok(LiteralValue::Float(f))
        } else if let Ok(i) = s.parse::<i64>() {
            Ok(LiteralValue::Int(i))
        } else {
            let f: f64 = s.parse().map_err(|_| "Invalid number".to_string())?;
            Ok(LiteralValue::Float(f))
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.pos >= self.bytes.len() || self.bytes[self.pos] != b'"' {
            return Err("Expected '\"'".to_string());
        }
        self.pos += 1;
        let mut out = String::new();
        loop {
            let rest = &self.bytes[self.pos..];
            let hit = find_quote_or_escape(rest, b'"');
            if hit >= rest.len() {
                return Err("Unterminated string starting at".to_string());
            }
            let chunk = &rest[..hit];
            if chunk.iter().any(|&b| b < 0x20) {
                return Err("Invalid control character at".to_string());
            }
            // SAFETY: input was &str so valid UTF-8, and hit/0x22/0x5C are ASCII boundaries.
            let chunk_str = unsafe { std::str::from_utf8_unchecked(chunk) };
            let next_byte = rest[hit];
            self.pos += hit + 1;
            if next_byte == b'"' {
                if out.is_empty() {
                    return Ok(chunk_str.to_string());
                }
                out.push_str(chunk_str);
                return Ok(out);
            }
            out.push_str(chunk_str);
            // Escaped character
            if self.pos >= self.bytes.len() {
                return Err("Unterminated string starting at".to_string());
            }
            let esc = self.bytes[self.pos];
            self.pos += 1;
            match esc {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'b' => out.push('\x08'),
                b'f' => out.push('\x0C'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'u' => {
                    let cp = self.parse_hex4()?;
                    if (0xD800..=0xDBFF).contains(&cp) {
                        if self.pos + 2 <= self.bytes.len()
                            && self.bytes[self.pos] == b'\\'
                            && self.bytes[self.pos + 1] == b'u'
                        {
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            if (0xDC00..=0xDFFF).contains(&low) {
                                let combined = 0x10000
                                    + (((cp as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                if let Some(ch) = char::from_u32(combined) {
                                    out.push(ch);
                                    continue;
                                }
                            }
                            return Err("Invalid \\uXXXX escape".to_string());
                        }
                        return Err("Invalid \\uXXXX escape".to_string());
                    }
                    if (0xDC00..=0xDFFF).contains(&cp) {
                        return Err("Invalid \\uXXXX escape".to_string());
                    }
                    let ch = char::from_u32(cp as u32)
                        .ok_or_else(|| "Invalid \\uXXXX escape".to_string())?;
                    out.push(ch);
                }
                _ => return Err("Invalid \\escape".to_string()),
            }
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("Invalid \\uXXXX escape".to_string());
        }
        let mut val: u16 = 0;
        for i in 0..4 {
            let b = self.bytes[self.pos + i];
            let d = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => return Err("Invalid \\uXXXX escape".to_string()),
            };
            val = (val << 4) | (d as u16);
        }
        self.pos += 4;
        Ok(val)
    }
}

pub fn py_to_json_compact(val: &Bound<'_, PyAny>) -> PyResult<String> {
    let mut out = String::new();
    write_py_json(val, &mut out, 0)?;
    Ok(out)
}

fn write_py_json(val: &Bound<'_, PyAny>, out: &mut String, depth: usize) -> PyResult<()> {
    if depth > 256 {
        return Err(PyValueError::new_err(
            "Circular reference or max depth exceeded",
        ));
    }
    if val.is_none() {
        out.push_str("null");
    } else if val.is_instance_of::<PyBool>() {
        if val.extract::<bool>()? {
            out.push_str("true");
        } else {
            out.push_str("false");
        }
    } else if val.is_instance_of::<PyInt>() {
        let s = val.str()?;
        out.push_str(&s.to_cow()?);
    } else if val.is_instance_of::<PyFloat>() {
        let f: f64 = val.extract()?;
        if f.is_nan() {
            out.push_str("NaN");
        } else if f.is_infinite() {
            if f.is_sign_positive() {
                out.push_str("Infinity");
            } else {
                out.push_str("-Infinity");
            }
        } else {
            let s = val.repr()?;
            out.push_str(&s.to_cow()?);
        }
    } else if let Ok(s) = val.cast::<PyString>() {
        let cow = s.to_cow()?;
        write_json_escaped_str(&cow, out);
    } else if let Ok(list) = val.cast::<PyList>() {
        out.push('[');
        for (idx, item) in list.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            write_py_json(&item, out, depth + 1)?;
        }
        out.push(']');
    } else if let Ok(dict) = val.cast::<PyDict>() {
        out.push('{');
        for (idx, (k, v)) in dict.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            let ks = k.str()?;
            write_json_escaped_str(&ks.to_cow()?, out);
            out.push(':');
            write_py_json(&v, out, depth + 1)?;
        }
        out.push('}');
    } else {
        // Match json.dumps(..., default=str)
        let s = val.str()?;
        write_json_escaped_str(&s.to_cow()?, out);
    }
    Ok(())
}

fn write_json_escaped_str(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0C' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
