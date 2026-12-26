//! C2-W-117, C2-W-066: a cell of a delimited table that reads back unchanged is not reported beside another loss.
use carve::api::{self, Carve, TreeReadOptions, WriteOptions};
use serde_json::{Value, json};

type Failure = Box<dyn std::error::Error>;

const TABLE: &str = "{table}\n```csv\nA,B\n1,\"b\nc\"\n```\n";
const MATH: &str = "structure-unspellable /children/0/children/0";
const CELL: &str = "/children/1/children/1/children/0/children/1/children/0/children/0/value";

fn text(value: &str) -> Value {
    json!({"type": "text", "value": value})
}

fn paragraph(children: &Value) -> Value {
    json!({"type": "paragraph", "children": children})
}

fn table() -> Result<Value, Failure> {
    let request = json!({"call": "parse", "source": TABLE});
    let reply: Value = serde_json::from_str(&api::json::call(&request.to_string()))?;
    Ok(reply["ok"]["tree"]["children"][0].clone())
}

/// A paragraph whose math span has a value that no source spells.
fn broken() -> Value {
    paragraph(&json!([{"type": "math", "display": false, "value": "a\n\nb"}, text(" x")]))
}

fn write(blocks: &Value) -> Result<(String, Vec<String>), Failure> {
    let document = json!({"type": "document", "astVersion": "3.0", "children": blocks});
    let tree = api::decode_tree(&document.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let losses = written.diagnostics.iter();
    let losses = losses.map(|l| format!("{} {}", l.code, l.path.as_deref().unwrap_or("-")));
    Ok((written.source, losses.collect()))
}

#[test]
fn a_quoted_cell_is_not_reported_beside_another_loss() -> Result<(), Failure> {
    let (source, losses) = write(&json!([broken(), table()?]))?;
    assert_eq!(source, format!("$`a\n\nb` x\n\n{TABLE}"));
    assert_eq!(losses, [MATH]);

    let (_, losses) = write(&json!([table()?, broken()]))?;
    assert_eq!(losses, ["structure-unspellable /children/1/children/0"]);

    let small = json!({"type": "small_caps", "children": [text("s")]});
    let (_, losses) = write(&json!([paragraph(&json!([small])), table()?, table()?]))?;
    assert_eq!(losses, [MATH]);
    Ok(())
}

#[test]
fn a_quoted_cell_in_a_container_or_with_a_blank_line_is_not_reported() -> Result<(), Failure> {
    let mut blank = table()?;
    blank["children"][1]["children"][0]["children"][1]["children"][0]["children"][0]["value"] =
        json!("b\n\nc");
    let quote = json!({"type": "block_quote", "children": [table()?]});
    for block in [blank, quote] {
        let (source, losses) = write(&json!([broken(), block]))?;
        assert_eq!(losses, [MATH], "{source}");
    }
    Ok(())
}

#[test]
fn an_equal_text_outside_a_delimited_table_is_still_reported() -> Result<(), Failure> {
    let small = json!({"type": "small_caps", "children": [text("b\nc")]});
    let (_, losses) = write(&json!([broken(), paragraph(&json!([small])), table()?]))?;
    let lost = [
        MATH,
        "structure-unspellable /children/1/children/0",
        "field-unspellable /children/1/children/0/children/0/value",
    ];
    assert_eq!(losses, lost);

    // A row with attributes needs the pipe form.
    let mut pipe = table()?;
    pipe["children"][1]["children"][0]["attrs"] = json!({"id": "i"});
    let (source, losses) = write(&json!([broken(), pipe, table()?]))?;
    let cell = format!("field-unspellable {CELL}");
    assert!(losses.contains(&cell), "{source}\n{losses:?}");
    assert!(
        !losses.iter().any(|loss| loss.contains("/children/2/")),
        "{losses:?}"
    );
    Ok(())
}

#[test]
fn a_text_that_a_line_comment_takes_is_reported_beside_an_equal_one() -> Result<(), Failure> {
    let comment = json!({"type": "comment", "form": "line", "value": "n"});
    let taken = paragraph(&json!([text("a "), comment, text("x")]));
    let (_, losses) = write(&json!([
        broken(),
        taken,
        table()?,
        paragraph(&json!([text("x")]))
    ]))?;
    let lost = "field-unspellable /children/1/children/2/value";
    assert!(losses.iter().any(|loss| loss == lost), "{losses:?}");
    Ok(())
}

#[test]
fn a_caption_break_and_a_cell_beside_a_flattened_one_are_not_reported() -> Result<(), Failure> {
    let mut captioned = table()?;
    let content = json!([text("a"), {"type": "soft_break"}, text("b")]);
    captioned["caption"] = json!({"type": "caption", "children": [paragraph(&content)]});
    let (source, losses) = write(&json!([broken(), captioned]))?;
    assert_eq!(losses, [MATH], "{source}");

    let mut flattened = table()?;
    flattened["children"][1]["children"][0]["children"][0]["children"] =
        json!([paragraph(&json!([text("1")]))]);
    let (source, losses) = write(&json!([broken(), flattened]))?;
    assert_eq!(source, format!("$`a\n\nb` x\n\n{TABLE}"));
    let block = "structure-unspellable /children/1/children/1/children/0/children/0";
    assert_eq!(losses, [MATH, block]);
    Ok(())
}

#[test]
fn a_cell_that_reads_back_changed_does_not_hide_the_loss_of_another() -> Result<(), Failure> {
    let mut changed = table()?;
    changed["children"][1]["children"][0]["children"][1]["children"][0]["children"][0]["value"] =
        json!("b\r\nc");
    // The fence in the math span takes the second table in.
    let fence = paragraph(&json!([{"type": "math", "display": false, "value": "a\n\n```\n\nb"}]));
    let (source, losses) = write(&json!([changed, fence, table()?]))?;
    let lost = [
        format!("field-unspellable {}", CELL.replacen('1', "0", 1)),
        "structure-unspellable /children/1/children/0".to_string(),
        "structure-unspellable /children/2".to_string(),
        format!("field-unspellable {}", CELL.replacen('1', "2", 1)),
    ];
    assert_eq!(losses, lost, "{source}");
    Ok(())
}
