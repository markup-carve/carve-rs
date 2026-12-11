//! The HTML table import cases of carve#6812 G1 (carve#6663, #6664, #6623,
//! carve-js#5574): the written source and the complete record, which
//! `import_cases.rs` does not compare.
use crate::common;
use crate::holds;

use common::parse_json;
use holds::{Gate, Holds, expect_held};

/// `(case id, cause)` of `g1_table_render_cases`.
const RENDER_HELD: Holds = &[];

/// `(case id, cause)` of `cc_2251_import_reports_a_derived_scope`.
const CC_2251_HELD: Holds = &[];

/// CC-2237 to CC-2240, CC-2246 and CC-2248 with the final line feed their
/// expected HTML carries (carve#6837) taken off.
#[test]
fn g1_table_render_cases() {
    let path = format!(
        "{}/spec-conformance/clause-cases.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let corpus = parse_json(&std::fs::read_to_string(path).unwrap_or_default());
    let ids = [2237, 2238, 2239, 2240, 2246, 2248].map(|n| format!("CC-{n}"));
    let mut seen = 0;
    let mut gate = Gate::new("g1 render cases", RENDER_HELD);
    for c in corpus["cases"].as_array().into_iter().flatten() {
        let id = c["id"].as_str().unwrap_or("");
        if !ids.iter().any(|i| i == id) {
            continue;
        }
        seen += 1;
        let want = c["expected"]["html"].as_str().unwrap_or("");
        let want = want.strip_suffix('\n').unwrap_or(want);
        let out = carve::render_with_diagnostics(
            c["input"].as_str().unwrap_or(""),
            &carve::options::RenderOptions::default(),
        );
        gate.check(id, out.html == want, || {
            format!("--- expected\n{want}\n--- got\n{}", out.html)
        });
    }
    assert_eq!(seen, ids.len(), "clause cases missing from the corpus");
    gate.finish();
}

/// CC-2251: `carve import` writes the file whose unscoped `<th>` takes `scope` `col`
/// and reports the scope (C2-T-034, carve#7524).
#[test]
fn cc_2251_import_reports_a_derived_scope() {
    expect_held("CC-2251", CC_2251_HELD, cc_2251);
}

fn cc_2251() {
    let dir = std::env::temp_dir().join(format!("carve-rs-g1-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let html =
        "<table><tr><th>A</th><th scope=\"row\">B</th></tr><tr><td>1</td><td>2</td></tr></table>\n";
    std::fs::write(dir.join("t.html"), html).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["import", "--from", "html", "t.html"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "{body-rows=1 body-header-rows=1}\n| A | B |\n| 1 | 2 |\n"
    );
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.starts_with("t.html: warning field-unspellable "),
        "{stderr}"
    );
}
