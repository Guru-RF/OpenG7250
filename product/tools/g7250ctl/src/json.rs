// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! A small strict JSON parser (RFC 8259), for checking data files written by any tool. Numbers
//! keep their text, so that "an integer" can be told from "a number with a fraction".

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    /// The number as written.
    Num(String),
    Str(String),
    Arr(Vec<Value>),
    /// Members in order; a repeated key is refused at parse time.
    Obj(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, k: &str) -> Option<&Value> {
        match self {
            Value::Obj(m) => m.iter().find(|(a, _)| a == k).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    /// An integer: a number written without fraction or exponent.
    pub fn int(&self) -> Option<i64> {
        match self {
            Value::Num(n) if !n.contains(['.', 'e', 'E']) => n.parse().ok(),
            _ => None,
        }
    }

    /// The value as JSON text (keys in their order, numbers as written).
    pub fn write(&self) -> String {
        match self {
            Value::Null => "null".into(),
            Value::Bool(b) => b.to_string(),
            Value::Num(n) => n.clone(),
            Value::Str(s) => crate::render::Json::str(s),
            Value::Arr(a) => format!("[{}]", a.iter().map(Value::write).collect::<Vec<_>>().join(",")),
            Value::Obj(m) => format!("{{{}}}", m.iter().map(|(k, v)| format!("{}:{}", crate::render::Json::str(k), v.write())).collect::<Vec<_>>().join(",")),
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Value::Null => "null",
            Value::Bool(_) => "a boolean",
            Value::Num(_) => "a number",
            Value::Str(_) => "a string",
            Value::Arr(_) => "an array",
            Value::Obj(_) => "an object",
        }
    }
}

struct P<'a> {
    b: &'a [u8],
    at: usize,
}

impl P<'_> {
    fn ws(&mut self) {
        while self.at < self.b.len() && matches!(self.b[self.at], b' ' | b'\t' | b'\n' | b'\r') {
            self.at += 1;
        }
    }

    fn err<T>(&self, what: &str) -> Result<T, String> {
        let line = self.b[..self.at.min(self.b.len())].iter().filter(|c| **c == b'\n').count() + 1;
        Err(format!("line {line}: {what}"))
    }

    fn lit(&mut self, s: &str, v: Value) -> Result<Value, String> {
        if self.b[self.at..].starts_with(s.as_bytes()) {
            self.at += s.len();
            Ok(v)
        } else {
            self.err("not JSON")
        }
    }

    fn value(&mut self, depth: u32) -> Result<Value, String> {
        if depth > 32 {
            return self.err("nested too deep");
        }
        self.ws();
        match self.b.get(self.at) {
            None => self.err("unexpected end"),
            Some(b'{') => {
                self.at += 1;
                let mut m: Vec<(String, Value)> = Vec::new();
                self.ws();
                if self.b.get(self.at) == Some(&b'}') {
                    self.at += 1;
                    return Ok(Value::Obj(m));
                }
                loop {
                    self.ws();
                    let k = match self.value(depth + 1)? {
                        Value::Str(s) => s,
                        _ => return self.err("an object key must be a string"),
                    };
                    if m.iter().any(|(a, _)| *a == k) {
                        return self.err(&format!("key \"{k}\" twice"));
                    }
                    self.ws();
                    if self.b.get(self.at) != Some(&b':') {
                        return self.err("expected ':'");
                    }
                    self.at += 1;
                    let v = self.value(depth + 1)?;
                    m.push((k, v));
                    self.ws();
                    match self.b.get(self.at) {
                        Some(b',') => self.at += 1,
                        Some(b'}') => {
                            self.at += 1;
                            return Ok(Value::Obj(m));
                        }
                        _ => return self.err("expected ',' or '}'"),
                    }
                }
            }
            Some(b'[') => {
                self.at += 1;
                let mut v = Vec::new();
                self.ws();
                if self.b.get(self.at) == Some(&b']') {
                    self.at += 1;
                    return Ok(Value::Arr(v));
                }
                loop {
                    v.push(self.value(depth + 1)?);
                    self.ws();
                    match self.b.get(self.at) {
                        Some(b',') => self.at += 1,
                        Some(b']') => {
                            self.at += 1;
                            return Ok(Value::Arr(v));
                        }
                        _ => return self.err("expected ',' or ']'"),
                    }
                }
            }
            Some(b'"') => {
                self.at += 1;
                let mut s = String::new();
                loop {
                    let Some(&c) = self.b.get(self.at) else { return self.err("unterminated string") };
                    self.at += 1;
                    match c {
                        b'"' => return Ok(Value::Str(s)),
                        b'\\' => {
                            let Some(&e) = self.b.get(self.at) else { return self.err("unterminated string") };
                            self.at += 1;
                            match e {
                                b'"' => s.push('"'),
                                b'\\' => s.push('\\'),
                                b'/' => s.push('/'),
                                b'b' => s.push('\u{8}'),
                                b'f' => s.push('\u{c}'),
                                b'n' => s.push('\n'),
                                b'r' => s.push('\r'),
                                b't' => s.push('\t'),
                                b'u' => {
                                    let hex = std::str::from_utf8(self.b.get(self.at..self.at + 4).unwrap_or(b"")).ok().and_then(|h| u32::from_str_radix(h, 16).ok());
                                    let Some(cp) = hex else { return self.err("bad \\u escape") };
                                    self.at += 4;
                                    s.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                                }
                                _ => return self.err("bad escape"),
                            }
                        }
                        c if c < 0x20 => return self.err("a control character in a string"),
                        _ => {
                            // Copy the whole UTF-8 sequence.
                            let start = self.at - 1;
                            let len = match c {
                                0x00..=0x7F => 1,
                                0xC0..=0xDF => 2,
                                0xE0..=0xEF => 3,
                                _ => 4,
                            };
                            let Some(chunk) = self.b.get(start..start + len).and_then(|x| std::str::from_utf8(x).ok()) else { return self.err("not UTF-8") };
                            s.push_str(chunk);
                            self.at = start + len;
                        }
                    }
                }
            }
            Some(b't') => self.lit("true", Value::Bool(true)),
            Some(b'f') => self.lit("false", Value::Bool(false)),
            Some(b'n') => self.lit("null", Value::Null),
            Some(c) if *c == b'-' || c.is_ascii_digit() => {
                let start = self.at;
                self.at += 1;
                while self.at < self.b.len() && matches!(self.b[self.at], b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-') {
                    self.at += 1;
                }
                let t = std::str::from_utf8(&self.b[start..self.at]).unwrap();
                let digits = t.trim_start_matches('-');
                let well = t.parse::<f64>().is_ok_and(f64::is_finite) && !(digits.len() > 1 && digits.starts_with('0') && !digits.starts_with("0.") && !digits.starts_with("0e") && !digits.starts_with("0E")) && !t.ends_with('.') && !t.contains(".e") && !digits.starts_with('.');
                if !well {
                    return self.err(&format!("bad number {t}"));
                }
                Ok(Value::Num(t.to_string()))
            }
            _ => self.err("not JSON"),
        }
    }
}

pub fn parse(text: &str) -> Result<Value, String> {
    let mut p = P { b: text.as_bytes(), at: 0 };
    let v = p.value(0)?;
    p.ws();
    if p.at != p.b.len() {
        return p.err("text after the value");
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        let v = parse(" {\"a\": [1, -2.5, \"x\\n\\u00e9é\", true, null], \"b\": {}} ").unwrap();
        let a = v.get("a").unwrap();
        let Value::Arr(items) = a else { panic!() };
        assert_eq!(items[0].int(), Some(1));
        assert_eq!(items[1].int(), None, "a fraction is not an integer");
        assert_eq!(items[2].str(), Some("x\néé"));
        assert_eq!((items[3].clone(), items[4].clone()), (Value::Bool(true), Value::Null));
        assert_eq!(v.get("b"), Some(&Value::Obj(vec![])));
        assert_eq!(parse("1e3").unwrap().int(), None);
        let t = "{\"a\":[1,-2.5,\"x\\n\",true,null],\"b\":{}}";
        assert_eq!(parse(t).unwrap().write(), t, "written back as read");
    }

    #[test]
    fn refusals() {
        for (bad, why) in [
            ("{\"a\":1,\"a\":2}", "twice"),
            ("{\"a\":1,}", "not JSON"),
            ("[1 2]", "expected"),
            ("01", "bad number"),
            ("1.", "bad number"),
            ("\"a\u{1}\"", "control"),
            ("{} x", "after the value"),
            ("{\"a\":", "unexpected end"),
            ("{1:2}", "key must be a string"),
        ] {
            let e = parse(bad).unwrap_err();
            assert!(e.contains(why), "{bad}: {e}");
        }
    }
}
