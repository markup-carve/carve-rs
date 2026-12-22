//! C2-W-117: a loss early in a block does not hide a later repair or field loss.
use carve::api::{self, Carve, WriteOptions};
use serde_json::{Value, json};

fn write(children: &[Value]) -> (String, Vec<String>) {
    let input = json!({"type":"document", "astVersion":"3.0", "extensions":[{"name":"carve.source","version":"1","required":false,"slots":[]}], "children":[
        {"type":"paragraph", "children":children}
    ]});
    let tree = api::decode_tree(&input.to_string(), &api::TreeReadOptions::default()).unwrap();
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let losses = result
        .diagnostics
        .iter()
        .map(|e| format!("{} {}", e.code, e.path.as_deref().unwrap_or("")))
        .collect();
    (result.source, losses)
}

#[test]
fn escape_after_lost_indentation() {
    let (output, losses) = write(&[
        json!({"type":"text", "value":" w"}),
        json!({"type":"text", "value":"a *b*"}),
    ]);
    assert_eq!(output, " wa \\*b*\n");
    assert_eq!(losses, ["field-unspellable /children/0/children/0/value"]);
}

#[test]
fn field_after_lost_indentation() {
    let (output, losses) = write(&[
        json!({"type":"text", "value":" \t"}),
        json!({"type":"text", "value":" w", "dir":"rtl"}),
    ]);
    assert_eq!(output, " \t w\n");
    assert!(
        losses
            .iter()
            .any(|x| x == "field-unspellable /children/0/children/0/value")
    );
    assert!(
        losses
            .iter()
            .any(|x| x == "field-unspellable /children/0/children/1/dir")
    );
}

#[test]
fn pair_after_lost_indentation() {
    let (output, losses) = write(&[
        json!({"type":"text", "value":" w"}),
        json!({"type":"emphasis", "children":[{"type":"text", "value":"b "}]}),
    ]);
    assert_eq!(output, " w{/b /}\n");
    assert_eq!(losses, ["field-unspellable /children/0/children/0/value"]);
}

#[test]
fn standard_data_after_loss_is_not_a_field_loss() {
    let (output, losses) = write(&[
        json!({"type":"text", "value":" w"}),
        json!({"type":"text", "value":"a", "data":{"carve.source":{"format":"html", "locator":{"part":"input"}, "importer":{"name":"x", "version":"1"}}}}),
    ]);
    assert_eq!(output, " wa\n");
    assert_eq!(losses, ["field-unspellable /children/0/children/0/value"]);
}

#[test]
fn a_break_field_is_checked_before_resuming_on_the_next_line() {
    let (_, losses) = write(&[
        json!({"type":"text", "value":"a\r"}),
        json!({"type":"soft_break", "dir":"rtl"}),
        json!({"type":"text", "value":"x"}),
    ]);
    assert!(
        losses
            .iter()
            .any(|entry| entry == "field-unspellable /children/0/children/1/dir"),
        "{losses:?}"
    );
}

#[test]
fn leading_space_loss_keeps_its_value_path_with_other_fields() {
    let (_, losses) = write(&[
        json!({"type":"text", "value":" w", "dir":"rtl"}),
        json!({"type":"text", "value":"tail"}),
    ]);
    assert!(
        losses
            .iter()
            .any(|entry| entry == "field-unspellable /children/0/children/0/value"),
        "{losses:?}"
    );
}

#[test]
fn a_surviving_text_before_the_anchor_break_is_not_lost() {
    let (_, losses) = write(&[
        json!({"type":"soft_break"}),
        json!({"type":"text", "value":"x"}),
        json!({"type":"soft_break"}),
        json!({"type":"text", "value":"y"}),
    ]);
    assert!(
        !losses
            .iter()
            .any(|entry| entry.contains("/children/0/children/1")),
        "{losses:?}"
    );
}

#[test]
fn embedded_newline_break_precedes_the_explicit_break_anchor() {
    let (output, losses) = write(&[
        json!({"type":"text", "value":" a\nb"}),
        json!({"type":"soft_break", "dir":"rtl"}),
        json!({"type":"text", "value":"z"}),
    ]);
    assert_eq!(output, " a\nb\nz\n");
    assert!(
        !losses
            .iter()
            .any(|entry| entry.contains("/children/0/children/2")),
        "{losses:?}"
    );
    assert!(
        losses
            .iter()
            .any(|entry| entry == "field-unspellable /children/0/children/1/dir"),
        "{losses:?}"
    );
}

#[test]
fn standard_data_on_surviving_text_before_a_break_is_not_a_loss() {
    let (_, losses) = write(&[
        json!({"type":"soft_break"}),
        json!({"type":"text", "value":"x", "data":{"carve.source":{"format":"html", "locator":{"part":"input"}, "importer":{"name":"x", "version":"1"}}}}),
        json!({"type":"soft_break"}),
        json!({"type":"text", "value":"y"}),
    ]);
    assert!(
        !losses
            .iter()
            .any(|entry| entry.contains("/children/0/children/1")),
        "{losses:?}"
    );
}
