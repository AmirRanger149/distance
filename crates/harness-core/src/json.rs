use crate::{HarnessError, Result};
use std::collections::BTreeMap;
use std::fmt;

/// Small JSON value used by the dependency-free core and persisted sessions.
/// The provider feature converts to `serde_json::Value` at its boundary.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    pub fn object() -> Self {
        Self::Object(BTreeMap::new())
    }

    pub fn get(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Object(map) => map.get(key),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Self> {
        match self {
            Self::Object(map) => map.get_mut(key),
            _ => None,
        }
    }

    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<Json>) {
        if let Self::Object(map) = self {
            map.insert(key.into(), value.into());
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Number(value) => value.parse().ok(),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Self::Array(value) => Some(value),
            _ => None,
        }
    }

    pub fn parse(input: &str) -> Result<Self> {
        let mut parser = Parser { input, pos: 0 };
        let value = parser.value(0)?;
        parser.whitespace();
        if parser.pos != input.len() {
            return Err(parser.error("trailing data"));
        }
        Ok(value)
    }

    pub fn pretty(&self) -> String {
        let mut output = String::new();
        self.write(&mut output, 0, true);
        output
    }

    fn write(&self, output: &mut String, depth: usize, pretty: bool) {
        match self {
            Self::Null => output.push_str("null"),
            Self::Bool(value) => output.push_str(if *value { "true" } else { "false" }),
            Self::Number(value) => output.push_str(value),
            Self::String(value) => quote(output, value),
            Self::Array(values) => {
                output.push('[');
                for (index, value) in values.iter().enumerate() {
                    if index > 0 {
                        output.push(',');
                    }
                    if pretty {
                        output.push('\n');
                        output.push_str(&"  ".repeat(depth + 1));
                    }
                    value.write(output, depth + 1, pretty);
                }
                if pretty && !values.is_empty() {
                    output.push('\n');
                    output.push_str(&"  ".repeat(depth));
                }
                output.push(']');
            }
            Self::Object(values) => {
                output.push('{');
                for (index, (key, value)) in values.iter().enumerate() {
                    if index > 0 {
                        output.push(',');
                    }
                    if pretty {
                        output.push('\n');
                        output.push_str(&"  ".repeat(depth + 1));
                    }
                    quote(output, key);
                    output.push(':');
                    if pretty {
                        output.push(' ');
                    }
                    value.write(output, depth + 1, pretty);
                }
                if pretty && !values.is_empty() {
                    output.push('\n');
                    output.push_str(&"  ".repeat(depth));
                }
                output.push('}');
            }
        }
    }
}

impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut output = String::new();
        self.write(&mut output, 0, false);
        f.write_str(&output)
    }
}

impl From<&str> for Json {
    fn from(value: &str) -> Self {
        Self::String(value.to_string())
    }
}

impl From<String> for Json {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<bool> for Json {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<i64> for Json {
    fn from(value: i64) -> Self {
        Self::Number(value.to_string())
    }
}

impl From<usize> for Json {
    fn from(value: usize) -> Self {
        Self::Number(value.to_string())
    }
}

impl From<Vec<Json>> for Json {
    fn from(value: Vec<Json>) -> Self {
        Self::Array(value)
    }
}

fn quote(output: &mut String, value: &str) {
    output.push('"');
    for ch in value.chars() {
        match ch {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\u{08}' => output.push_str("\\b"),
            '\u{0c}' => output.push_str("\\f"),
            ch if ch <= '\u{1f}' => output.push_str(&format!("\\u{:04x}", ch as u32)),
            _ => output.push(ch),
        }
    }
    output.push('"');
}

struct Parser<'a> {
    input: &'a str,
    pos: usize,
}

impl Parser<'_> {
    fn error(&self, message: &str) -> HarnessError {
        HarnessError::InvalidInput(format!("JSON at byte {}: {message}", self.pos))
    }

    fn peek(&self) -> Option<char> {
        self.input[self.pos..].chars().next()
    }

    fn take(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn whitespace(&mut self) {
        while matches!(self.peek(), Some(' ' | '\n' | '\r' | '\t')) {
            self.take();
        }
    }

    fn expect(&mut self, expected: char) -> Result<()> {
        self.whitespace();
        if self.take() == Some(expected) {
            Ok(())
        } else {
            Err(self.error(&format!("expected {expected:?}")))
        }
    }

    fn value(&mut self, depth: usize) -> Result<Json> {
        if depth > 64 {
            return Err(self.error("nesting limit exceeded"));
        }
        self.whitespace();
        match self.peek() {
            Some('"') => self.string().map(Json::String),
            Some('{') => self.object(depth + 1),
            Some('[') => self.array(depth + 1),
            Some('t') => self.literal("true", Json::Bool(true)),
            Some('f') => self.literal("false", Json::Bool(false)),
            Some('n') => self.literal("null", Json::Null),
            Some('-' | '0'..='9') => self.number(),
            _ => Err(self.error("expected a value")),
        }
    }

    fn literal(&mut self, literal: &str, value: Json) -> Result<Json> {
        if self.input[self.pos..].starts_with(literal) {
            self.pos += literal.len();
            Ok(value)
        } else {
            Err(self.error("invalid literal"))
        }
    }

    fn string(&mut self) -> Result<String> {
        self.expect('"')?;
        let mut output = String::new();
        loop {
            match self.take() {
                Some('"') => return Ok(output),
                Some('\\') => match self.take() {
                    Some('"') => output.push('"'),
                    Some('\\') => output.push('\\'),
                    Some('/') => output.push('/'),
                    Some('b') => output.push('\u{08}'),
                    Some('f') => output.push('\u{0c}'),
                    Some('n') => output.push('\n'),
                    Some('r') => output.push('\r'),
                    Some('t') => output.push('\t'),
                    Some('u') => {
                        let first = self.hex4()?;
                        let code = if (0xd800..=0xdbff).contains(&first) {
                            if self.take() != Some('\\') || self.take() != Some('u') {
                                return Err(self.error("missing low surrogate"));
                            }
                            let second = self.hex4()?;
                            if !(0xdc00..=0xdfff).contains(&second) {
                                return Err(self.error("invalid low surrogate"));
                            }
                            0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00)
                        } else {
                            first
                        };
                        output.push(
                            char::from_u32(code).ok_or_else(|| self.error("invalid Unicode"))?,
                        );
                    }
                    _ => return Err(self.error("invalid escape")),
                },
                Some(ch) if ch >= '\u{20}' => output.push(ch),
                _ => return Err(self.error("invalid string")),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32> {
        let mut value = 0;
        for _ in 0..4 {
            let digit = self
                .take()
                .and_then(|ch| ch.to_digit(16))
                .ok_or_else(|| self.error("invalid Unicode escape"))?;
            value = value * 16 + digit;
        }
        Ok(value)
    }

    fn number(&mut self) -> Result<Json> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.take();
        }
        match self.take() {
            Some('0') => {}
            Some('1'..='9') => {
                while matches!(self.peek(), Some('0'..='9')) {
                    self.take();
                }
            }
            _ => return Err(self.error("invalid number")),
        }
        if self.peek() == Some('.') {
            self.take();
            if !matches!(self.peek(), Some('0'..='9')) {
                return Err(self.error("invalid fraction"));
            }
            while matches!(self.peek(), Some('0'..='9')) {
                self.take();
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.take();
            if matches!(self.peek(), Some('+' | '-')) {
                self.take();
            }
            if !matches!(self.peek(), Some('0'..='9')) {
                return Err(self.error("invalid exponent"));
            }
            while matches!(self.peek(), Some('0'..='9')) {
                self.take();
            }
        }
        Ok(Json::Number(self.input[start..self.pos].to_string()))
    }

    fn array(&mut self, depth: usize) -> Result<Json> {
        self.expect('[')?;
        let mut values = Vec::new();
        self.whitespace();
        if self.peek() == Some(']') {
            self.take();
            return Ok(Json::Array(values));
        }
        loop {
            values.push(self.value(depth)?);
            self.whitespace();
            match self.take() {
                Some(',') => {}
                Some(']') => return Ok(Json::Array(values)),
                _ => return Err(self.error("expected comma or closing bracket")),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Json> {
        self.expect('{')?;
        let mut values = BTreeMap::new();
        self.whitespace();
        if self.peek() == Some('}') {
            self.take();
            return Ok(Json::Object(values));
        }
        loop {
            self.whitespace();
            let key = self.string()?;
            self.expect(':')?;
            values.insert(key, self.value(depth)?);
            self.whitespace();
            match self.take() {
                Some(',') => {}
                Some('}') => return Ok(Json::Object(values)),
                _ => return Err(self.error("expected comma or closing brace")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Json;

    #[test]
    fn round_trips_nested_json() {
        let value =
            Json::parse(r#"{"name":"distance","items":[true,null,-2.5e3],"emoji":"\ud83d\ude80"}"#)
                .expect("valid JSON");
        assert_eq!(value.get("emoji").and_then(Json::as_str), Some("🚀"));
        assert_eq!(Json::parse(&value.to_string()).expect("round trip"), value);
    }

    #[test]
    fn rejects_invalid_json() {
        assert!(Json::parse("{\"a\":1,}").is_err());
        assert!(Json::parse("01").is_err());
        assert!(Json::parse("[1 2]").is_err());
    }
}
