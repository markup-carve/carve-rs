//! Distinct GFM labels can decode to the same Carve reference key.

use carve::api::json::call;
use serde_json::{Value, json};

fn imported(input: &str) -> String {
    let result: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": input}).to_string(),
    ))
    .expect("JSON response");
    result["ok"]["source"]
        .as_str()
        .expect("Carve source")
        .to_owned()
}

#[test]
fn a_later_authored_label_with_the_same_carve_key_stays_inline() {
    assert_eq!(
        imported("[a\\|b]: /e\n[a&#124;b]: /f\n\nsee [a&#124;b] and [a\\|b]\n"),
        "see [a|b](/f) and [a|b]\n\n[a|b]: /e\n"
    );
}
