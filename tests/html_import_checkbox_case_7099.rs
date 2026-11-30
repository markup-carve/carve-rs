//! HTML import compares the `checkbox` type keyword without ASCII case (C2-M-032, carve#7099).
//! Port of carve-php 0.1.18 `tests/TestCase/Converter/AConsumedCheckboxIsNotReportedAsDroppedTest.php`.

use carve::api::json::call;
use serde_json::{Value, json};

fn imported(source: &str) -> (String, Vec<String>) {
    let result: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "html", "source": source}).to_string(),
    ))
    .unwrap();
    let ok = result
        .get("ok")
        .unwrap_or_else(|| panic!("{source:?}: {result}"));
    let codes = ok["diagnostics"]
        .as_array()
        .map(|all| {
            all.iter()
                .map(|d| format!("{}@{}", d["code"], d["range"]["startOffset"]))
                .collect()
        })
        .unwrap_or_default();
    (ok["source"].as_str().unwrap_or("").to_string(), codes)
}

fn spellings() -> Vec<String> {
    (0..256u32)
        .map(|mask| {
            "checkbox"
                .chars()
                .enumerate()
                .map(|(at, ch)| {
                    if (mask >> at) & 1 == 1 {
                        ch.to_ascii_uppercase()
                    } else {
                        ch
                    }
                })
                .collect()
        })
        .collect()
}

// testAConsumedCheckboxReportsNothing and testACheckedConsumedCheckboxReportsNothing.
#[test]
fn every_spelling_is_the_task_box_with_no_loss() {
    for spelling in ["checkbox", "CHECKBOX", "Checkbox", "chEckBox", "cHECKBOx"] {
        let html = format!("<ul><li><input type=\"{spelling}\"> a</li></ul>");
        assert_eq!(imported(&html), ("- [ ] a\n".into(), vec![]), "{html}");
        let html = format!("<ul><li><input type=\"{spelling}\" checked> a</li></ul>");
        assert_eq!(imported(&html), ("- [x] a\n".into(), vec![]), "{html}");
    }
}

// testTheSecondCheckboxInAnItemIsTheOneReported: the uppercase first box is the marker.
#[test]
fn the_first_box_is_consumed_and_the_second_reported() {
    let html = "<ul><li><input type=\"CHECKBOX\"><input type=\"checkbox\"> a</li></ul>";
    let (source, codes) = imported(html);
    assert_eq!(source, "- [ ] a\n");
    let codes: Vec<String> = codes
        .into_iter()
        .filter(|c| c.starts_with("\"import-element-dropped\""))
        .collect();
    let at = html.find("<input type=\"checkbox\">").unwrap();
    assert_eq!(codes, vec![format!("\"import-element-dropped\"@{at}")]);
}

#[test]
fn every_spelling_imports_like_the_lowercase_one() {
    let shapes: [fn(&str) -> String; 2] = [
        |t| format!("<ul><li><input type=\"{t}\"> a</li></ul>"),
        |t| format!("<ol><li><input type=\"{t}\" checked><p>a</p><p>b</p></li></ol>"),
    ];
    let mut checked = 0;
    for shape in shapes {
        let expected = imported(&shape("checkbox"));
        for spelling in spellings() {
            assert_eq!(imported(&shape(&spelling)), expected, "{spelling}");
            checked += 1;
        }
    }
    assert_eq!(checked, 512);
}
