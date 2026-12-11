//! The closed version-2 layout record reader (C2-L-007 to C2-L-058).
// Four-byte base64 groups are checked before indexing.
#![allow(clippy::indexing_slicing)]

use super::super::{Error, LayoutErrorReason as Why};
use crate::ast::NodeKind;
use serde_json::{Map, Value};

/// A value of the wrong shape (`invalid-record`).
fn fail(path: impl Into<String>, message: impl Into<String>) -> Error {
    Error::layout(path, Why::InvalidRecord, message)
}

fn refuse(path: impl Into<String>, reason: Why, message: impl Into<String>) -> Error {
    Error::layout(path, reason, message)
}

fn object<'a>(value: &'a Value, path: &str) -> Result<&'a Map<String, Value>, Error> {
    value
        .as_object()
        .ok_or_else(|| fail(path, "is not an object"))
}

fn count(value: Option<&Value>, path: &str, min: u64) -> Result<u64, Error> {
    value
        .and_then(Value::as_u64)
        .filter(|n| *n >= min)
        .ok_or_else(|| fail(path, format!("is not an integer of at least {min}")))
}

fn string<'a>(value: Option<&'a Value>, path: &str) -> Result<&'a str, Error> {
    value
        .and_then(Value::as_str)
        .ok_or_else(|| fail(path, "is not a string"))
}

fn pointer(value: Option<&Value>, path: &str) -> Result<String, Error> {
    let text = string(value, path)?;
    if (!text.is_empty() && !text.starts_with('/'))
        || text
            .as_bytes()
            .iter()
            .enumerate()
            .any(|(at, b)| *b == b'~' && !matches!(text.as_bytes().get(at + 1), Some(b'0' | b'1')))
    {
        return Err(fail(path, "is not a JSON Pointer"));
    }
    Ok(text.to_string())
}

fn one_of(value: Option<&Value>, path: &str, allowed: &[&str]) -> Result<(), Error> {
    if value
        .and_then(Value::as_str)
        .is_some_and(|v| allowed.contains(&v))
    {
        Ok(())
    } else {
        Err(fail(path, format!("is not one of {}", allowed.join(", "))))
    }
}

fn base64_len(text: &str) -> Result<usize, Error> {
    let bytes = text.as_bytes();
    if bytes.len() % 4 != 0 {
        return Err(refuse(
            "/source",
            Why::InvalidEncoding,
            "is not base64: its length is not a multiple of 4",
        ));
    }
    let mut decoded = Vec::with_capacity(bytes.len() / 4 * 3);
    for (index, group) in bytes.chunks_exact(4).enumerate() {
        let last = index + 1 == bytes.len() / 4;
        decode_group(group, last, &mut decoded)?;
    }
    if std::str::from_utf8(&decoded).is_ok() {
        return Err(refuse(
            "/encoding",
            Why::InvalidEncoding,
            "is base64 for bytes that are well-formed UTF-8",
        ));
    }
    Ok(decoded.len())
}

fn base64_digit(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn decode_group(group: &[u8], last: bool, decoded: &mut Vec<u8>) -> Result<(), Error> {
    let a = base64_digit(group[0])
        .ok_or_else(|| refuse("/source", Why::InvalidEncoding, "is not base64"))?;
    let b = base64_digit(group[1])
        .ok_or_else(|| refuse("/source", Why::InvalidEncoding, "is not base64"))?;
    let pad2 = group[2] == b'=';
    let pad3 = group[3] == b'=';
    if pad2 && !pad3 || pad3 && !last {
        return Err(refuse("/source", Why::InvalidEncoding, "is not base64"));
    }
    let c = if pad2 {
        0
    } else {
        base64_digit(group[2])
            .ok_or_else(|| refuse("/source", Why::InvalidEncoding, "is not base64"))?
    };
    let d = if pad3 {
        0
    } else {
        base64_digit(group[3])
            .ok_or_else(|| refuse("/source", Why::InvalidEncoding, "is not base64"))?
    };
    decoded.push(a << 2 | b >> 4);
    if !pad2 {
        decoded.push(b << 4 | c >> 2);
    }
    if !pad3 {
        decoded.push(c << 6 | d);
    }
    Ok(())
}

const SLOTS: &[&str] = &["title", "children", "caption", "columns"];

fn segment_order(a: &str, b: &str) -> std::cmp::Ordering {
    if let (Ok(a), Ok(b)) = (a.parse::<usize>(), b.parse::<usize>()) {
        return a.cmp(&b);
    }
    let rank = |v: &str| SLOTS.iter().position(|x| *x == v).unwrap_or(SLOTS.len());
    rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
}

/// The order of two entry paths in the record (C2-L-011).
pub(crate) fn document_order(a: &str, b: &str) -> std::cmp::Ordering {
    let mut left = a.split('/');
    let mut right = b.split('/');
    loop {
        match (left.next(), right.next()) {
            (Some(a), Some(b)) => {
                let order = segment_order(a, b);
                if !order.is_eq() {
                    return order;
                }
            }
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (None, None) => return std::cmp::Ordering::Equal,
        }
    }
}

/// The clause checks an entry gets beyond the schema, C2-L-011 and C2-L-012:
/// those of the facts its node type defines (C2-L-058).
#[derive(Clone, Copy)]
struct Defines {
    /// C2-L-020: `wraps` sorted and inside the cell.
    wraps: bool,
    /// C2-L-027: `openerRaw` and `closerRaw` paired, `openerRaw` not empty.
    raw: bool,
}

impl Defines {
    const ALL: Self = Self {
        wraps: true,
        raw: true,
    };

    /// An entry whose path names no node of the tree.
    const NONE: Self = Self {
        wraps: false,
        raw: false,
    };

    fn of(kind: NodeKind) -> Self {
        Self {
            wraps: kind == NodeKind::TableCell,
            raw: matches!(
                kind,
                NodeKind::CodeBlock
                    | NodeKind::Div
                    | NodeKind::Admonition
                    | NodeKind::Directive
                    | NodeKind::LineBlock
                    | NodeKind::BlockQuote
                    | NodeKind::Comment
                    | NodeKind::RawBlock
                    | NodeKind::Frontmatter
            ),
        }
    }
}

fn wraps(value: &Value, path: &str, span: Option<u64>) -> Result<(), Error> {
    let items = value
        .as_array()
        .ok_or_else(|| fail(path, "is not a list"))?;
    let mut previous = (0, 0, 0);
    for (index, item) in items.iter().enumerate() {
        let at = format!("{path}/{index}");
        let (line, row, col) = wrap(item, &at, span)?;
        if span.is_none() {
            continue;
        }
        if line < previous.0 {
            return Err(refuse(
                format!("{at}/line"),
                Why::InvalidWraps,
                "is not sorted by line",
            ));
        }
        // C2-L-048: those of one line by row, and those of one row by col.
        if line == previous.0 && row < previous.1 {
            return Err(refuse(
                format!("{at}/row"),
                Why::InvalidWraps,
                "is not sorted by row",
            ));
        }
        if line == previous.0 && row == previous.1 && col < previous.2 {
            return Err(refuse(
                format!("{at}/col"),
                Why::InvalidWraps,
                "is not sorted by col",
            ));
        }
        previous = (line, row, col);
    }
    Ok(())
}

/// One wrap's fields; returns its line, row and col (row and col 0 when absent).
/// `span` is the cell's source span when C2-L-020 applies to the entry.
fn wrap(item: &Value, at: &str, span: Option<u64>) -> Result<(u64, u64, u64), Error> {
    let wrap = object(item, at)?;
    for key in wrap.keys() {
        if !["line", "path", "offset", "row", "col"].contains(&key.as_str()) {
            return Err(fail(format!("{at}/{key}"), "is not a field of a wrap"));
        }
    }
    let line = count(wrap.get("line"), &format!("{at}/line"), 1)?;
    pointer(wrap.get("path"), &format!("{at}/path"))?;
    let offset = count(wrap.get("offset"), &format!("{at}/offset"), 0)?;
    if span.is_some_and(|span| span > 0 && offset > span) {
        return Err(refuse(
            format!("{at}/offset"),
            Why::InvalidRange,
            "is past the source span of its cell",
        ));
    }
    let row = match wrap.get("row") {
        Some(_) => count(wrap.get("row"), &format!("{at}/row"), 0)?,
        None => 0,
    };
    let col = match wrap.get("col") {
        Some(_) => count(wrap.get("col"), &format!("{at}/col"), 0)?,
        None => 0,
    };
    Ok((line, row, col))
}

fn entry(
    value: &Value,
    path: &str,
    length: usize,
    defines: &impl Fn(&str) -> Defines,
) -> Result<String, Error> {
    let entry = object(value, path)?;
    let name = pointer(entry.get("path"), &format!("{path}/path"))?;
    let defines = defines(&name);
    let start = count(entry.get("startOffset"), &format!("{path}/startOffset"), 0)?;
    let end = count(entry.get("endOffset"), &format!("{path}/endOffset"), 0)?;
    if start > end {
        return Err(refuse(
            format!("{path}/startOffset"),
            Why::InvalidRange,
            "is behind endOffset",
        ));
    }
    if end > length as u64 {
        return Err(refuse(
            format!("{path}/endOffset"),
            Why::InvalidRange,
            "is past the end of the source",
        ));
    }
    let span = defines.wraps.then_some(end - start);
    for (key, value) in entry {
        validate_fact(key, value, &format!("{path}/{key}"), span)?;
    }
    if !defines.raw {
        return Ok(name);
    }
    if entry.contains_key("openerRaw") != entry.contains_key("closerRaw") {
        return Err(refuse(
            path,
            Why::UnpairedRaw,
            "openerRaw and closerRaw come as a pair",
        ));
    }
    if entry.get("openerRaw").and_then(Value::as_str) == Some("") {
        return Err(refuse(
            format!("{path}/openerRaw"),
            Why::UnpairedRaw,
            "is empty",
        ));
    }
    Ok(name)
}

/// Whether the reader takes `value` as the fact `key` of an entry with an empty span.
pub(crate) fn accepts_fact(key: &str, value: &Value) -> bool {
    !matches!(key, "path" | "startOffset" | "endOffset")
        && validate_fact(key, value, "", Some(0)).is_ok()
}

/// Drops an opener or closer spelling that has no valid partner (C2-L-009).
pub(crate) fn pair_raw_spelling(entry: &mut Map<String, Value>) {
    let opener = entry.get("openerRaw").and_then(Value::as_str);
    if opener == Some("") || opener.is_some() != entry.contains_key("closerRaw") {
        entry.remove("openerRaw");
        entry.remove("closerRaw");
    }
}

fn validate_fact(key: &str, value: &Value, path: &str, span: Option<u64>) -> Result<(), Error> {
    match key {
        "wraps" => wraps(value, path, span),
        "optionSpelling" => validate_spelling(value, path),
        _ => validate_scalar(key, value, path),
    }
}

fn validate_spelling(value: &Value, path: &str) -> Result<(), Error> {
    for (name, written) in object(value, path)? {
        if !["lines", "region", "rows", "cols", "shift", "code"].contains(&name.as_str()) {
            return Err(fail(format!("{path}/{name}"), "is not an include option"));
        }
        string(Some(written), &format!("{path}/{name}"))?;
    }
    Ok(())
}

fn validate_scalar(key: &str, value: &Value, path: &str) -> Result<(), Error> {
    match key {
        "path" | "startOffset" | "endOffset" => Ok(()),
        "bare" | "fenced" | "hardBreakOpener" if value.is_boolean() => Ok(()),
        "bare" | "fenced" | "hardBreakOpener" => Err(fail(path, "is not a boolean")),
        "continuationLines" | "headerRows" | "markerColumn" | "contentColumn"
        | "blankLinesBefore" | "blankLinesAfter" => {
            count(Some(value), path, 0)?;
            Ok(())
        }
        "rawRef" | "markerRaw" | "openerRaw" | "closerRaw" | "metadataSeparatorRaw" => {
            string(Some(value), path)?;
            Ok(())
        }
        "sourceFormat" => one_of(Some(value), path, &["pipe", "csv", "tsv"]),
        "continuationStyle" => one_of(
            Some(value),
            path,
            &["lazy", "indent", "marker-line", "none"],
        ),
        "attachment" => one_of(Some(value), path, &["preceding", "none"]),
        _ => Err(fail(path, "is not a field of a node entry")),
    }
}

/// Reads a record without a tree, judging every fact on every entry.
pub(crate) fn validate(value: &Value) -> Result<(), Error> {
    read(value, &|_| Defines::ALL)
}

/// Reads a record supplied with a tree (C2-L-058): `kind_at` gives the type of
/// the node at an entry path, `None` where the path names no node.
pub(crate) fn validate_for_tree(
    value: &Value,
    kind_at: impl Fn(&str) -> Option<NodeKind>,
) -> Result<(), Error> {
    read(value, &|path| {
        kind_at(path).map_or(Defines::NONE, Defines::of)
    })
}

fn read(value: &Value, defines: &impl Fn(&str) -> Defines) -> Result<(), Error> {
    let root = object(value, "")?;
    let length = validate_header(root)?;
    let nodes = root
        .get("nodes")
        .and_then(Value::as_array)
        .ok_or_else(|| fail("/nodes", "is not a list"))?;
    let mut previous = None::<String>;
    for (index, node) in nodes.iter().enumerate() {
        let path = format!("/nodes/{index}");
        let name = entry(node, &path, length, defines)?;
        if let Some(previous) = previous.as_deref()
            && !document_order(previous, &name).is_lt()
        {
            return Err(refuse(
                format!("{path}/path"),
                Why::EntryOrder,
                if previous == name {
                    "is a duplicate path"
                } else {
                    "is not in document order"
                },
            ));
        }
        previous = Some(name);
    }
    Ok(())
}

fn validate_header(root: &Map<String, Value>) -> Result<usize, Error> {
    for key in [
        "version",
        "encoding",
        "source",
        "lineEndings",
        "bom",
        "nodes",
    ] {
        if !root.contains_key(key) {
            return Err(fail(format!("/{key}"), "is missing"));
        }
    }
    for key in root.keys() {
        if ![
            "version",
            "encoding",
            "source",
            "lineEndings",
            "bom",
            "nodes",
        ]
        .contains(&key.as_str())
        {
            return Err(fail(format!("/{key}"), "is not a field of the record"));
        }
    }
    if root.get("version") != Some(&Value::from(2)) {
        return Err(refuse(
            "/version",
            Why::UnsupportedVersion,
            "version is not implemented",
        ));
    }
    one_of(root.get("encoding"), "/encoding", &["utf-8", "base64"])?;
    let source = string(root.get("source"), "/source")?;
    one_of(
        root.get("lineEndings"),
        "/lineEndings",
        &["none", "lf", "crlf", "cr", "mixed"],
    )?;
    if !root.get("bom").is_some_and(Value::is_boolean) {
        return Err(fail("/bom", "is not a boolean"));
    }
    Ok(if root.get("encoding") == Some(&Value::from("base64")) {
        base64_len(source)?
    } else {
        source.len()
    })
}
