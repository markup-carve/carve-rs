//! C2-W-088: a `{m` that opens nothing in the failed parse does not end the closer chain of a rescue round
//! (carve#8023).

use carve::api::json::call;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

fn chain(text: &str) -> Value {
    json!({"astVersion": "3.0", "type": "document", "children": [{"type": "paragraph", "children": [
        {"type": "superscript", "children": [
            {"type": "superscript", "children": [{"type": "text", "value": "^}"}]},
            {"type": "text", "value": text}
        ]}
    ]}]})
}

fn written(text: &str) -> String {
    let reply: Value = serde_json::from_str(&call(
        &json!({"call": "write", "tree": chain(text)}).to_string(),
    ))
    .expect("JSON reply");
    assert_eq!(reply["ok"]["diagnostics"], json!([]), "{reply}");
    reply["ok"]["output"].as_str().expect("output").to_string()
}

const UNITS: [(&str, &str); 3] = [
    ("^}x{^^}", "\\^}x{^^}"),
    ("^}{^x^}", "\\^}\\{^x\\^}"),
    ("^}x{__}", "\\^}x{__}"),
];

#[test]
fn the_chain_keeps_its_bytes() {
    for (unit, spelled) in UNITS {
        for n in [8, 256] {
            assert_eq!(
                written(&unit.repeat(n)),
                format!("{{^{{^\\^}}^}}{}^}}\n", spelled.repeat(n)),
                "{unit} x {n}"
            );
        }
    }
}

#[test]
fn a_chain_that_reaches_an_opening_brace_keeps_its_bytes() {
    assert_eq!(
        written("^}^}{^a^}^}"),
        "{^{^\\^}^}\\^}\\^}\\{^a\\^}\\^}^}\n"
    );
}

fn time_of(text: &str) -> Duration {
    (0..3)
        .map(|_| {
            let t = Instant::now();
            std::hint::black_box(written(text));
            t.elapsed()
        })
        .min()
        .unwrap_or_default()
}

#[test]
fn the_chain_is_linear() {
    // One round per repetition made each doubling about four times as slow.
    for (unit, _) in UNITS {
        let ratios = || -> Vec<f64> {
            let times: Vec<f64> = [128, 256, 512]
                .iter()
                .map(|&n| time_of(&unit.repeat(n)).as_secs_f64())
                .collect();
            times.windows(2).map(|w| w[1] / w[0]).collect()
        };
        let first = ratios();
        if first.iter().all(|&r| r < 3.0) {
            continue;
        }
        let second = ratios();
        assert!(
            second.iter().all(|&r| r < 3.0),
            "{unit}: time ratios per doubling {first:.2?} and {second:.2?}, limit 3.0"
        );
    }
}
