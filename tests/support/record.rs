//! The record a case expects against the record of a call, as the corpus README ("Diagnostics")
//! says. A runner that misses a stated field passes whatever the engine reports, so an unknown
//! field panics.
#![allow(dead_code)]

use crate::written_source::{reports_each, reports_exactly};
use serde_json::Value;

/// The texts that the places of a record are counted in.
pub struct Sources<'a> {
    pub input: &'a str,
    /// The `files` of the case, where it has some.
    pub files: Option<&'a Value>,
}

/// The record of a call, its entries as the JSON boundary writes them.
pub struct Record {
    pub entries: Vec<Value>,
    /// The suppressed count, `None` where the reply has none.
    pub suppressed: Option<u64>,
}

/// The fields of `expected` that [`check_record`] reads.
pub const RECORD_FIELDS: [&str; 5] = [
    "diagnostics",
    "diagnosticsComplete",
    "diagnosticsOrdered",
    "notReported",
    "suppressed",
];

/// C2-T-019: LINE counts line feeds from 1, COLUMN the code points of the line.
fn line_column(text: &str, offset: usize) -> Option<[u64; 2]> {
    let before = text.get(..offset)?;
    let line = before.matches('\n').count() + 1;
    let start = before.rfind('\n').map_or(0, |at| at + 1);
    let column = before[start..].chars().count() + 1;
    Some([line, column].map(|n| n as u64))
}

impl Sources<'_> {
    fn text(&self, file: Option<&str>) -> Option<&str> {
        match file {
            None => Some(self.input),
            Some(name) => self.files?.get(name)?["text"].as_str(),
        }
    }

    /// The line and column of one end of the range of `got`, in the file it names.
    fn place(&self, got: &Value, end: &str) -> Option<[u64; 2]> {
        let offset = got["range"][end].as_u64()?;
        line_column(
            self.text(got["file"].as_str())?,
            usize::try_from(offset).ok()?,
        )
    }

    /// Whether the entry `got` has every field that `want` states.
    pub fn agrees(&self, want: &Value, got: &Value) -> bool {
        let Some(stated) = want.as_object() else {
            return *want == got["code"];
        };
        let at = |end, part: usize| self.place(got, end).map(|place| place[part]);
        stated.iter().all(|(field, value)| match field.as_str() {
            "code" | "channel" | "severity" | "path" | "file" | "foreignType" | "range" => {
                got.get(field) == Some(value)
            }
            "line" => at("startOffset", 0) == value.as_u64(),
            "column" => at("startOffset", 1) == value.as_u64(),
            "endLine" => at("endOffset", 0) == value.as_u64(),
            "endColumn" => at("endOffset", 1) == value.as_u64(),
            "includedBy" => self.same_chain(value, &got[field]),
            _ => panic!("the runner does not compare the field {field} of {want}"),
        })
    }

    /// C2-T-020: the include chain as a whole; a site without `file` is in the input.
    fn same_chain(&self, want: &Value, got: &Value) -> bool {
        let sites = |chain: &Value| chain.as_array().cloned().unwrap_or_default();
        let (want, got) = (sites(want), sites(got));
        want.len() == got.len()
            && want.iter().zip(&got).all(|(want, got)| {
                let place = [&want["line"], &want["column"]].map(Value::as_u64);
                want.get("file") == got.get("file")
                    && self.place(got, "startOffset").map(|at| at.map(Some)) == Some(place)
            })
    }
}

/// Gives `check` each record check of `expected`: its name, whether it holds, and the detail.
pub fn check_record(
    expected: &Value,
    got: &Record,
    sources: &Sources<'_>,
    check: &mut dyn FnMut(&str, bool, String),
) {
    let entries = &got.entries;
    let list = |field: &str| expected[field].as_array().map_or(&[][..], Vec::as_slice);
    let stated = list("diagnostics");
    let agrees = |want: &Value, entry: &Value| sources.agrees(want, entry);
    for want in stated {
        let code = want.as_str().or_else(|| want["code"].as_str());
        check(
            &format!("diagnostic:{}", code.unwrap_or_default()),
            entries.iter().any(|entry| agrees(want, entry)),
            format!("expected {want}; got {entries:?}"),
        );
    }
    let ordered = expected["diagnosticsOrdered"] == true;
    if expected["diagnosticsComplete"] == true {
        let complete = if ordered {
            stated.len() == entries.len() && stated.iter().zip(entries).all(|(w, e)| agrees(w, e))
        } else {
            reports_exactly(entries, stated, agrees)
        };
        let order = if ordered { " in this order" } else { "" };
        check(
            "diagnosticsComplete",
            complete,
            format!("expected exactly {stated:?}{order}; got {entries:?}"),
        );
    } else {
        assert!(!ordered, "diagnosticsOrdered without diagnosticsComplete");
        // Two stated entries that agree with one report need two reports.
        check(
            "diagnostics",
            reports_each(entries, stated, agrees),
            format!("expected an entry for each of {stated:?}; got {entries:?}"),
        );
    }
    for code in list("notReported") {
        check(
            &format!("notReported:{}", code.as_str().unwrap_or_default()),
            !entries.iter().any(|entry| entry["code"] == *code),
            format!("unexpected {code}; got {entries:?}"),
        );
    }
    if let Some(want) = expected.get("suppressed") {
        check(
            "suppressed",
            want.is_u64() && want.as_u64() == got.suppressed,
            format!("expected {want} suppressed; got {:?}", got.suppressed),
        );
    }
}

/// A case whose `expected` holds a field that its runner does not read would pass unread.
pub fn assert_known_fields(id: &str, expected: &Value, others: &[&str]) {
    for field in expected.as_object().into_iter().flatten().map(|(f, _)| f) {
        let field = field.as_str();
        assert!(
            RECORD_FIELDS.contains(&field) || others.contains(&field),
            "{id}: the runner does not compare expected.{field}"
        );
    }
}
