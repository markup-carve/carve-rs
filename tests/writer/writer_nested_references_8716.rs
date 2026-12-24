//! Repeated nested collapsed references past the inline cap (carve#8716).
use serde_json::{Value, json};

type Checked<T> = Result<T, Box<dyn std::error::Error>>;

const COPY: &str = "^[[^[^[]][]^[\\][\\^a](u)\\^[a]";

fn call(request: &Value) -> Checked<Value> {
    let mut reply: Value = serde_json::from_str(&carve::api::json::call(&request.to_string()))?;
    let ok = reply.get_mut("ok").map(Value::take);
    ok.ok_or_else(|| format!("{request}\n{reply}").into())
}

/// The blocks of `source` without their places, so nothing but the tree is written.
fn blocks(source: &str) -> Checked<Value> {
    let mut ok = call(&json!({"call": "parse", "source": source, "options": {}}))?;
    let mut blocks = ok.pointer_mut("/tree/children").ok_or("no tree")?.take();
    strip(&mut blocks);
    Ok(blocks)
}

fn strip(value: &mut Value) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(strip),
        Value::Object(fields) => {
            fields.remove("pos");
            fields.values_mut().for_each(strip);
        }
        _ => {}
    }
}

/// The source written from the tree of `copies` copies, which has to read back as that tree without a loss.
fn written(copies: usize) -> Checked<String> {
    let blocks_of = blocks(&(COPY.repeat(copies) + "\n"))?;
    let tree = json!({"type": "document", "astVersion": "3.0", "children": blocks_of});
    let ok = call(&json!({"call": "writeWithDiagnostics", "tree": tree, "options": {}}))?;
    assert_eq!(ok.get("diagnostics"), Some(&json!([])), "{copies}");
    let source = ok.get("source").or_else(|| ok.get("output"));
    let source = source.and_then(Value::as_str).ok_or("no source")?;
    assert!(blocks(source)? == blocks_of, "{copies}: {source}");
    Ok(source.to_owned())
}

#[test]
fn one_copy_takes_the_repairs_of_its_tree() -> Checked<()> {
    assert_eq!(written(1)?, "^[[^[^[]][]^[\\][\\^a](u)^\\[a\\]\n");
    Ok(())
}

/// C2-I-118: from 69 copies on, the openers of the text alone fill the cap.
#[test]
fn the_openers_of_a_text_leave_the_cap_to_the_references() -> Checked<()> {
    for copies in [68, 69, 70, 77, 85] {
        written(copies)?;
    }
    Ok(())
}
