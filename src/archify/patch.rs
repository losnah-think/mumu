//! Walk a serde_json-validated document against the edited value. Only copy
//! changed string tokens and added/removed labels. In particular, never write a
//! parsed JSON number back out: serde_json::Number may have lost precision.
use super::{Result, Value, string};
use serde::de::{DeserializeOwned, IgnoredAny};
use std::collections::HashSet;

const INVALID: &str = "JSON 원본에서 수정 위치를 확인할 수 없습니다.";

struct Cursor<'a> {
    raw: &'a str,
    at: usize,
    copied: usize,
    output: String,
}

impl Cursor<'_> {
    fn peek(&mut self) -> Option<u8> {
        while self
            .raw
            .as_bytes()
            .get(self.at)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.at += 1;
        }
        self.raw.as_bytes().get(self.at).copied()
    }
    fn take(&mut self, token: u8) -> Result<()> {
        if self.peek() != Some(token) {
            return Err(INVALID.into());
        }
        self.at += 1;
        Ok(())
    }
    fn read<T: DeserializeOwned>(&mut self) -> Result<T> {
        let mut stream = serde_json::Deserializer::from_str(&self.raw[self.at..]).into_iter::<T>();
        let token = stream.next().ok_or(INVALID)?.map_err(|e| e.to_string())?;
        self.at += stream.byte_offset();
        Ok(token)
    }
    fn replace(&mut self, start: usize, end: usize, new: &str) {
        self.output.push_str(&self.raw[self.copied..start]);
        self.output.push_str(new);
        self.copied = end;
    }
    fn visit(&mut self, target: &Value) -> Result<()> {
        match self.peek() {
            Some(b'{') if target.is_object() => self.object(target)?,
            Some(b'[') if target.is_array() => {
                self.at += 1;
                for (i, child) in target.as_array().unwrap().iter().enumerate() {
                    if i > 0 {
                        self.take(b',')?;
                    }
                    self.visit(child)?;
                }
                self.take(b']')?;
            }
            Some(b'"') => {
                let start = self.at;
                let old = self.read::<String>()?;
                let new = target.as_str().ok_or(INVALID)?;
                if old != new {
                    self.replace(start, self.at, &string(new));
                }
            }
            Some(_) if target.is_number() || target.is_boolean() || target.is_null() => {
                self.read::<IgnoredAny>()?;
            }
            _ => return Err(INVALID.into()),
        }
        Ok(())
    }
    fn object(&mut self, target: &Value) -> Result<()> {
        self.at += 1;
        let mut seen = HashSet::new();
        let mut end = self.at;
        while self.peek() != Some(b'}') {
            let first = seen.is_empty();
            let separator = self.at;
            if !first {
                self.take(b',')?;
            }
            self.peek();
            let key_start = self.at;
            let key = self.read::<String>()?;
            let value = target.get(&key);
            let label = key == "label";
            if !seen.insert(key) {
                return Err("JSON 객체에 중복된 키가 있어 안전하게 수정할 수 없습니다.".into());
            }
            self.take(b':')?;
            if let Some(value) = value {
                self.visit(value)?;
            } else if label {
                self.read::<String>()?;
                // Drop exactly one comma. For the first member the loop still
                // consumes the following comma on its next iteration.
                let mut until = self.at;
                if first && self.peek() == Some(b',') {
                    until = self.at + 1;
                }
                self.replace(if first { key_start } else { separator }, until, "");
            } else {
                return Err(INVALID.into());
            }
            end = self.at;
        }
        if !seen.contains("label")
            && let Some(new) = target.get("label")
        {
            let comma = if seen.is_empty() { "" } else { "," };
            self.replace(
                end,
                end,
                &format!(r#"{comma}"label":{}"#, string(new.as_str().ok_or(INVALID)?)),
            );
        }
        self.take(b'}')
    }
}

fn walk<'a>(raw: &'a str, doc: &Value) -> Result<Cursor<'a>> {
    let mut cursor = Cursor {
        raw,
        at: raw.len() - raw.trim_start_matches('\u{feff}').len(),
        copied: 0,
        output: String::new(),
    };
    cursor.visit(doc)?;
    Ok(cursor)
}

pub(super) fn check(raw: &str, doc: &Value) -> Result<()> {
    walk(raw, doc).map(|_| ())
}

pub(super) fn apply(raw: &str, doc: &Value) -> Result<String> {
    let mut cursor = walk(raw, doc)?;
    cursor.output.push_str(&raw[cursor.copied..]);
    Ok(cursor.output)
}
