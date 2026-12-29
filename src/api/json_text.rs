//! JSON text of a tree to a value and back. `serde_json` recurses once per level, and the tree of a chain of includes
//! nests past the depth of one file.

use crate::tree_number::write_leaf;
use serde_json::{Map, Value};

/// The nesting from which WASM builds, where the host sizes the stack, read without recursion.
const RECURSION: usize = 512;

/// A tree's JSON text as a value; trees nest past `serde_json`'s default recursion limit of 128.
pub(crate) fn read(text: &str) -> serde_json::Result<Value> {
    if cfg!(target_family = "wasm")
        && super::json::json_depth(text.as_bytes(), RECURSION) > RECURSION
        && let Some(value) = (Reader { text, at: 0 }).document()
    {
        return Ok(value);
    }
    let mut de = serde_json::Deserializer::from_str(text);
    de.disable_recursion_limit();
    let value = <Value as serde::Deserialize>::deserialize(&mut de)?;
    de.end()?;
    Ok(value)
}

/// An array or object that is still being read, an object with the key of its next member.
enum Open {
    Array(Vec<Value>),
    Object(Map<String, Value>, String),
}

/// Reads JSON with a list of the open arrays and objects; every method gives `None` for text that is not JSON.
struct Reader<'t> {
    text: &'t str,
    at: usize,
}

impl Reader<'_> {
    fn document(mut self) -> Option<Value> {
        let mut open: Vec<Open> = Vec::new();
        loop {
            let Some(mut value) = self.start(&mut open)? else {
                continue;
            };
            loop {
                match open.last_mut() {
                    None => return self.peek().is_none().then_some(value),
                    Some(Open::Array(items)) => items.push(value),
                    Some(Open::Object(fields, key)) => {
                        fields.insert(std::mem::take(key), value);
                    }
                }
                let byte = self.peek()?;
                self.at += 1;
                if byte == b',' {
                    if let Some(Open::Object(_, key)) = open.last_mut() {
                        *key = self.key()?;
                    }
                    break;
                }
                value = match (byte, open.pop()?) {
                    (b']', Open::Array(items)) => Value::Array(items),
                    (b'}', Open::Object(fields, _)) => Value::Object(fields),
                    _ => return None,
                };
            }
        }
    }

    /// Reads a value without members, or opens an array or object that has some and gives none.
    fn start(&mut self, open: &mut Vec<Open>) -> Option<Option<Value>> {
        let (end, empty) = match self.peek()? {
            b'[' => (b']', Value::Array(Vec::new())),
            b'{' => (b'}', Value::Object(Map::new())),
            _ => return self.scalar().map(Some),
        };
        self.at += 1;
        if self.peek()? == end {
            self.at += 1;
            return Some(Some(empty));
        }
        open.push(if end == b']' {
            Open::Array(Vec::new())
        } else {
            Open::Object(Map::new(), self.key()?)
        });
        Some(None)
    }

    /// The next byte that is not white space.
    fn peek(&mut self) -> Option<u8> {
        loop {
            let byte = *self.text.as_bytes().get(self.at)?;
            if !matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                return Some(byte);
            }
            self.at += 1;
        }
    }

    /// The key of a member and the colon behind it.
    fn key(&mut self) -> Option<String> {
        let Value::String(key) = self.scalar()? else {
            return None;
        };
        let colon = self.peek()? == b':';
        self.at += 1;
        colon.then_some(key)
    }

    /// A string, a number or a word, as `serde_json` reads it.
    fn scalar(&mut self) -> Option<Value> {
        let first = self.peek()?;
        let start = self.at;
        let bytes = self.text.as_bytes();
        self.at = if first == b'"' {
            super::json::string_end(bytes, start + 1)
        } else {
            let ends =
                |b: &u8| matches!(b, b',' | b':' | b']' | b'}' | b' ' | b'\t' | b'\n' | b'\r');
            let rest = bytes.get(start..)?;
            start + rest.iter().position(ends).unwrap_or(rest.len())
        };
        serde_json::from_str(self.text.get(start..self.at)?).ok()
    }
}

/// [`crate::tree_number::to_string`] of a JSON value. The open arrays and objects stand in a list: the tree of a chain of includes nests
/// past the depth of one file, and the host sizes the stack on WASM.
pub(crate) fn write(v: &Value) -> String {
    let mut out = Vec::new();
    let mut open: Vec<Members<'_>> = Vec::new();
    let mut next = Some(v);
    loop {
        match next {
            Some(Value::Array(items)) if !items.is_empty() => {
                out.push(b'[');
                open.push(Members::Array(items.iter(), true));
            }
            Some(Value::Object(fields)) if !fields.is_empty() => {
                out.push(b'{');
                open.push(Members::Object(fields.iter(), true));
            }
            Some(leaf) => write_leaf(leaf, &mut out),
            None => {}
        }
        next = match open.last_mut() {
            None => return String::from_utf8(out).unwrap_or_default(),
            Some(Members::Array(items, first)) => items.next().inspect(|_| {
                if !std::mem::take(first) {
                    out.push(b',');
                }
            }),
            Some(Members::Object(fields, first)) => fields.next().map(|(key, value)| {
                if !std::mem::take(first) {
                    out.push(b',');
                }
                write_leaf(key, &mut out);
                out.push(b':');
                value
            }),
        };
        if next.is_none() {
            out.push(match open.pop() {
                Some(Members::Object(..)) => b'}',
                _ => b']',
            });
        }
    }
}

/// What is left to write of an array or object, and whether nothing of it is written yet.
enum Members<'v> {
    Array(std::slice::Iter<'v, Value>, bool),
    Object(serde_json::map::Iter<'v>, bool),
}

#[cfg(test)]
mod tests {
    use super::{Reader, Value};

    #[test]
    fn reads_what_serde_json_reads() {
        for text in [
            "null",
            " [ ] ",
            "{}",
            r#"{"a":[1,-2.5e3,{"b":"x\"]}\\"},true,[[]],{}],"\u00e9,":null, "a" : false}"#,
            "[1.0,18446744073709551615,1e400,\"ü\"]",
            "",
            "[",
            "[1",
            "[1,]",
            "[,1]",
            "[1 2]",
            "[1}",
            "{\"a\"}",
            "{\"a\":}",
            "{\"a\" 1}",
            "{\"a\":1,}",
            "{a:1}",
            "{1:1}",
            "{\"a\":1]",
            "[]]",
            "\"a",
            "\"\\",
            "nul",
            "[\"a\"b]",
            "[tru:e]",
            "[\u{a0}1]",
        ] {
            let read = Reader { text, at: 0 }.document();
            assert_eq!(read, serde_json::from_str::<Value>(text).ok(), "{text}");
        }
    }

    #[test]
    fn a_value_is_written_as_serde_json_writes_it() {
        let nested = (0..300).fold(serde_json::json!([]), |v, i| match i % 3 {
            0 => serde_json::json!([v, i]),
            1 => serde_json::json!({ "a\"": 1, "b": v, "\u{1}": {} }),
            _ => serde_json::json!([[], {}, v]),
        });
        for v in [
            serde_json::json!(null),
            serde_json::json!("a\"\\\n\u{e9}"),
            serde_json::json!([]),
            serde_json::json!({}),
            serde_json::json!([1.0, -2.5e300, 1e21, 0.1, true, null, u64::MAX, [], {}]),
            nested,
        ] {
            assert_eq!(super::write(&v), crate::tree_number::to_string(&v));
        }
    }

    #[test]
    fn nesting_takes_none_of_the_stack() {
        let levels = 20_000;
        let text = format!("{}1{}", r#"{"a":["#.repeat(levels), "]}".repeat(levels));
        let thread = std::thread::Builder::new().stack_size(1 << 18);
        let read = thread.spawn(move || {
            let mut value = Reader { text: &text, at: 0 }.document();
            // `serde_json` drops a value recursively, so it is taken apart here.
            let mut depth = 0;
            while let Some(Value::Object(mut fields)) = value {
                depth += 1;
                value = fields.remove("a").and_then(|mut v| v.as_array_mut()?.pop());
            }
            (depth, value)
        });
        assert_eq!(
            read.ok().and_then(|t| t.join().ok()),
            Some((levels, Some(Value::from(1))))
        );
    }
}
