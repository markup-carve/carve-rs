//! C2-B-104: the finding for an unclosed quote in an included CSV or TSV file stands at that quote (carve#8873).

use crate::titles_8925::{Files, includes};
use carve::api::{ParseOptions, parse_with_diagnostics};
use serde_json::{Value, json};

/// Line, column and path of each finding for malformed quoting.
fn found(source: &str, files: Files) -> Vec<(usize, usize, Value)> {
    let mut options = ParseOptions::default();
    options.includes = Some(includes(files));
    let parsed = parse_with_diagnostics(source, &options).unwrap();
    parsed
        .diagnostics
        .iter()
        .map(|entry| serde_json::to_value(entry).unwrap())
        .filter(|entry| entry["code"] == "delimited-table-malformed")
        .map(|entry| {
            let text = files[0].1;
            let start = entry["range"]["startOffset"].as_u64().unwrap();
            let start = usize::try_from(start).unwrap();
            assert_eq!(entry["file"], files[0].0);
            assert_eq!(text[start..].chars().next(), Some('"'), "{entry}");
            let line = text[..start].rfind('\n').map_or(0, |at| at + 1);
            (
                text[..start].matches('\n').count() + 1,
                text[line..start]
                    .trim_start_matches('\u{feff}')
                    .chars()
                    .count()
                    + 1,
                entry["path"].clone(),
            )
        })
        .collect()
}

#[test]
fn the_finding_names_the_quote() {
    let cases: [(&str, Files, usize, usize); 7] = [
        ("csv", &[("f", "a,b\nc,d\"e\nf,\"g\n")], 3, 3),
        ("csv", &[("f", "\u{feff}a,b\r\nc,d\"e\r\nf,\"g\r\n")], 3, 3),
        ("csv", &[("f", "a,b\n\"c\nd\",\"é\n")], 3, 4),
        ("csv", &[("f", "\"a")], 1, 1),
        ("tsv", &[("f", "a\tb\nc, \"d\t\"e\n")], 2, 7),
        ("csv", &[("f", "ä,\"ö\"\nx,y,\"z\n")], 2, 5),
        ("csv", &[("f", "a,b\n\nc,\"\"\"d\n")], 3, 3),
    ];
    for (format, files, line, column) in cases {
        let source = format!("{{table}}\n{{{{ f @code:{format} }}}}\n");
        assert_eq!(
            found(&source, files),
            [(line, column, json!("/children/0/children/0"))],
            "{files:?}"
        );
    }
}

#[test]
fn a_closed_quote_has_no_finding() {
    let files: Files = &[("f", "a,\"b\n\"\"c\"\n")];
    assert_eq!(found("{table}\n{{ f @code:csv }}\n", files), []);
}
