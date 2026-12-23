//! The clause cases of `spec-conformance/` as the one text the tests read. A specification that splits them holds
//! one file per lead clause in `clause-cases/`; an older pin holds `clause-cases.json`.

use serde_json::value::RawValue;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

type Object<'a> = BTreeMap<String, &'a RawValue>;

/// The path the cases stand at, or `None` in a package that ships no corpus.
pub(super) fn source(conformance: &Path) -> Option<PathBuf> {
    ["clause-cases", "clause-cases.json"]
        .map(|name| conformance.join(name))
        .into_iter()
        .find(|path| path.exists())
}

/// The single file as it stands, or the split files as one `{"cases": [...]}` by the number of the case id.
pub(super) fn merged(source: &Path) -> String {
    if source.is_file() {
        return read(source);
    }
    let mut files: Vec<PathBuf> = fs::read_dir(source)
        .unwrap_or_else(|e| panic!("{}: {e}", source.display()))
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    files.sort();
    let mut cases: Vec<(u32, String)> = files
        .iter()
        .flat_map(|path| numbered(&read(path), path))
        .collect();
    cases.sort_by_key(|(number, _)| *number);
    let texts: Vec<String> = cases.into_iter().map(|(_, text)| text).collect();
    format!("{{\"cases\":[{}]}}\n", texts.join(",\n"))
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Each case text of one file with its number. `RawValue` skips over the trees, so their nesting meets no depth limit.
fn numbered(text: &str, path: &Path) -> Vec<(u32, String)> {
    let parsed = || -> Result<Vec<(u32, String)>, Box<dyn std::error::Error>> {
        let file: Object = serde_json::from_str(text)?;
        let cases: Vec<&RawValue> =
            serde_json::from_str(file.get("cases").ok_or("no cases")?.get())?;
        cases
            .into_iter()
            .map(|case| {
                let fields: Object = serde_json::from_str(case.get())?;
                let id: String =
                    serde_json::from_str(fields.get("id").ok_or("a case without id")?.get())?;
                let number = id.strip_prefix("CC-").ok_or("an id without CC-")?.parse()?;
                Ok((number, case.get().to_owned()))
            })
            .collect()
    };
    parsed().unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}
