//! Keep escaped closing brackets inside GFM note labels through Comrak's read.

use comrak::nodes::AstNode;

const KEYS: [char; 4] = ['§', '¶', '¤', '¿'];

pub(super) fn rewrite(input: &str) -> Option<(String, char)> {
    if !input.contains("[^") || !input.contains("\\]") {
        return None;
    }
    let key = KEYS.into_iter().find(|&key| !input.contains(key))?;
    let bytes = input.as_bytes();
    let mut ranges = Vec::new();
    let mut at = 0;
    while at + 2 < bytes.len() {
        if bytes.get(at..at + 2) != Some(b"[^".as_slice()) {
            at += 1;
            continue;
        }
        let mut label = at + 2;
        let mut escaped = false;
        while let Some(&byte) = bytes.get(label) {
            if byte == b'\n' {
                break;
            }
            if escaped {
                if byte == b']' {
                    ranges.push((label - 1, label + 1));
                }
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b']' {
                at = label;
                break;
            }
            label += 1;
        }
        at += 1;
    }
    if ranges.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(input.len());
    let mut from = 0;
    for (start, end) in ranges {
        out.push_str(input.get(from..start)?);
        out.push(key);
        from = end;
    }
    out.push_str(input.get(from..)?);
    Some((out, key))
}

pub(super) fn settle<'a>(root: &'a AstNode<'a>, key: char) {
    let mut back = |text: &mut String| {
        if text.contains(key) {
            *text = text.replace(key, "\\]");
        }
    };
    for node in root.descendants() {
        super::reread::pipes::restore(&mut node.data.borrow_mut().value, key, &mut back);
    }
}
