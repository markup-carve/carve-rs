//! C2-W-117, C2-W-124: the fields of the document node and of a text behind another text are lost at their own paths
//! (carve#8565). C2-W-022: the output ends with one line ending (carve#8566).
use carve::api::{self, Carve, TreeReadOptions, WriteOptions};
use serde_json::{Value, json};

type Failure = Box<dyn std::error::Error>;

fn text(value: &str) -> Value {
    json!({"type": "text", "value": value})
}

fn paragraph(children: &Value) -> Value {
    json!({"type": "paragraph", "children": children})
}

/// Writes a document of `blocks` with the root fields `fields`.
fn write(blocks: &Value, fields: &Value) -> Result<(String, Vec<String>), Failure> {
    let declared = ["x.y", "ex.e", "carve.style"];
    let declared =
        declared.map(|name| json!({"name": name, "version": "1", "required": false, "slots": []}));
    let mut document = json!({"type": "document", "astVersion": "3.0", "extensions": declared, "children": blocks});
    for (name, value) in fields.as_object().into_iter().flatten() {
        document[name] = value.clone();
    }
    let tree = api::decode_tree(&document.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let losses = written
        .diagnostics
        .iter()
        .map(|loss| format!("{} {}", loss.code, loss.path.as_deref().unwrap_or("")));
    Ok((written.source, losses.collect()))
}

#[test]
fn a_root_field_is_lost_at_its_path() -> Result<(), Failure> {
    let blocks = json!([paragraph(&json!([text("a")]))]);
    for (fields, paths) in [
        (json!({"data": {"x.y": 1}}), vec!["/data/x.y"]),
        (
            json!({"metadata": {"date": "2026-01-01"}}),
            vec!["/metadata/date"],
        ),
        (
            json!({"metadata": {"authors": ["A"], "keywords": ["k"]}, "lang": "de", "data": {"x.y": 1}}),
            vec![
                "/metadata/authors",
                "/metadata/keywords",
                "/lang",
                "/data/x.y",
            ],
        ),
        (
            json!({"attrs": {"id": "book", "classes": ["a b"], "keyValues": [["title", "a\nb"]]}, "lang": "de",
                "resources": [{"id": "map", "mediaType": "image/png", "digest": format!("sha256:{}", "0".repeat(64))}]}),
            vec!["/attrs", "/lang", "/resources"],
        ),
        // C2-A-193: the standard namespaces are no content.
        (
            json!({"data": {"carve.style": {}, "x.y": 1}}),
            vec!["/data/x.y"],
        ),
        (json!({"data": {"carve.style": {}}}), vec![]),
    ] {
        let (source, losses) = write(&blocks, &fields)?;
        let paths: Vec<_> = ["/extensions"]
            .iter()
            .chain(&paths)
            .map(|path| format!("field-unspellable {path}"))
            .collect();
        assert_eq!((source.as_str(), losses), ("a\n", paths), "{fields}");
    }
    Ok(())
}

#[test]
fn a_field_of_a_joined_text_is_lost_at_the_field() -> Result<(), Failure> {
    let metadata = json!({"date": "2026-01-01"});
    for (field, value, losses) in [
        (
            "data",
            json!({"x.y": 1}),
            vec!["field-unspellable /children/0/children/1/data"],
        ),
        (
            "metadata",
            metadata,
            vec!["field-unspellable /children/0/children/1/metadata"],
        ),
        ("data", json!({"carve.style": {}}), vec![]),
    ] {
        let mut second = text("b");
        second[field] = value;
        let blocks = json!([paragraph(&json!([text("a"), second]))]);
        let found = write(&blocks, &json!({}))?;
        let losses = ["field-unspellable /extensions"].into_iter().chain(losses);
        let losses: Vec<_> = losses.map(str::to_string).collect();
        assert_eq!(found, ("ab\n".to_string(), losses), "{field}");
    }
    Ok(())
}

#[test]
fn a_last_paragraph_without_content_leaves_no_blank_line() -> Result<(), Failure> {
    let strong = paragraph(&json!([{"type": "strong", "children": []}]));
    let d = paragraph(&json!([text("d")]));
    let soft = json!({"type": "soft_break"});
    let extension = json!({"type": "inline_extension", "name": "ex.e", "version": "1", "children": [], "fallback": [soft]});
    for (blocks, source) in [
        (json!([d, strong]), "d\n"),
        (json!([d, strong, strong]), "d\n"),
        (json!([d, paragraph(&json!([text("")]))]), "d\n"),
        (json!([paragraph(&json!([text("d"), soft]))]), "d\n"),
        (json!([paragraph(&json!([text("d"), extension]))]), "d\n"),
        // One at the start or in the middle keeps its lines.
        (json!([strong, d]), "\n\n\nd\n"),
        (json!([d, strong, d]), "d\n\n\n\nd\n"),
    ] {
        let (written, losses) = write(&blocks, &json!({}))?;
        assert_eq!(written, source, "{blocks}");
        assert!(!losses.is_empty(), "{blocks}");
    }
    Ok(())
}
