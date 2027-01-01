//! C2-X-023, C2-W-006: the source of an inline extension is written only where it reads back at its place.
use crate::tree_losses::beside_the_list;
use carve::api::{self, Carve, TreeReadOptions, WriteOptions};
use serde_json::{Value, json};

type Failure = Box<dyn std::error::Error>;

const LOST: &str = "structure-unspellable";

fn text(value: &str) -> Value {
    json!({"type": "text", "value": value})
}

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn pair(kind: &str, children: &Value) -> Value {
    json!({"type": kind, "children": children})
}

/// An extension with the source `:name[body]`.
fn extension(name: &str, children: &Value, fallback: &Value, body: &str) -> Value {
    json!({"type": "inline_extension", "name": format!("carve.{name}"), "version": "1",
        "children": children, "fallback": fallback, "source": {"form": "inline", "name": name, "body": body}})
}

fn wiki(body: &str, fallback: &str) -> Value {
    extension("wiki", &json!([]), &json!([text(fallback)]), body)
}

fn write_blocks(blocks: &Value, enabled: &[&str]) -> Result<(String, Vec<String>), Failure> {
    let declared = ["carve.wiki", "carve.spoiler"];
    let declared =
        declared.map(|name| json!({"name": name, "version": "1", "required": false, "slots": []}));
    let document = json!({"type": "document", "astVersion": "3.0", "extensions": declared, "children": blocks});
    let tree = api::decode_tree(&document.to_string(), &TreeReadOptions::default())?;
    let mut options = WriteOptions::default();
    for name in enabled {
        options.extensions.push(name.parse()?);
    }
    let written = Carve::new().write_with_diagnostics(&tree, &options)?;
    let losses = beside_the_list(&written.diagnostics).into_iter();
    let losses = losses.map(|loss| format!("{} {}", loss.code, loss.path.as_deref().unwrap_or("")));
    Ok((written.source, losses.collect()))
}

/// Writes one paragraph, whose lost nodes are at `lost` below it.
fn check(children: &Value, enabled: &[&str], source: &str, lost: &[&str]) -> Result<(), Failure> {
    let written = write_blocks(&json!([pair("paragraph", children)]), enabled)?;
    let lost = lost
        .iter()
        .map(|path| format!("{LOST} /children/0/children/{path}"));
    assert_eq!(written, (source.to_string(), lost.collect()), "{children}");
    Ok(())
}

/// carve#8609
#[test]
fn a_pipe_in_the_source_of_a_cell_gets_a_backslash() -> Result<(), Failure> {
    let cell = |children: Value| {
        let cell = json!({"type": "table_cell", "header": false, "children": [pair("cell_paragraph", &children)]});
        let body = pair("table_body", &json!([pair("table_row", &json!([cell]))]));
        json!([{"type": "table", "columns": [{"type": "table_column"}], "children": [body]}])
    };
    for (body, source) in [
        ("a|b", "| :wiki[a\\|b] |\n"),
        ("`a|b`", "| :wiki[`a|b`] |\n"),
    ] {
        let written = write_blocks(&cell(json!([wiki(body, "b")])), &[])?;
        assert_eq!(written, (source.to_string(), Vec::new()), "{body}");
    }
    Ok(())
}

/// carve#8609
#[test]
fn a_source_that_does_not_open_at_its_place_gives_its_fallback() -> Result<(), Failure> {
    let note = pair("inline_footnote", &json!([wiki("Page^[abc]", "Page")]));
    check(&json!([note]), &[], "^[Page]\n", &["0/children/0"])?;
    let mut lines = Vec::new();
    for line in 0..9 {
        if line > 0 {
            lines.push(json!({"type": "soft_break"}));
        }
        lines.extend([wiki("`a ", "f"), code("c")]);
    }
    let lost: Vec<_> = (0..9).map(|line| (3 * line).to_string()).collect();
    let lost: Vec<_> = lost.iter().map(String::as_str).collect();
    check(&json!(lines), &[], &"f`c`\n".repeat(9), &lost)
}

/// carve-rs#6188: the code span at the end closes the empty one, so neither extension opens.
#[test]
fn a_source_in_a_code_span_gives_its_fallback() -> Result<(), Failure> {
    let emphasis = pair("emphasis", &json!([code(""), wiki("a", "z")]));
    let children = json!([text("A "), emphasis, wiki("a", "y"), code("")]);
    let (source, losses) = write_blocks(&json!([pair("paragraph", &children)]), &[])?;
    // A slash before a letter closes nothing, so the emphasis takes its braced form.
    assert_eq!(source, "A {/``z/}y``\n");
    for path in ["1/children/1", "2"] {
        let loss = format!("{LOST} /children/0/children/{path}");
        assert!(losses.contains(&loss), "{path} {losses:?}");
    }
    Ok(())
}

/// carve-rs#6187: C2-W-070 counts the nodes that are written.
#[test]
fn a_pair_takes_its_form_from_the_written_fallback() -> Result<(), Failure> {
    let strong = pair("strong", &json!([text("b")]));
    for (children, fallback, source) in [
        (strong.clone(), text("plain"), "*plain*\n"),
        (text("x"), strong, "{*{*b*}*}\n"),
    ] {
        let spoiler = extension("spoiler", &json!([children]), &json!([fallback]), "oops]");
        let outer = pair("strong", &json!([spoiler]));
        check(
            &json!([outer]),
            &["carve.spoiler"],
            source,
            &["0/children/0"],
        )?;
    }
    Ok(())
}

/// carve-rs#6188: the bundle leaves `other` for the host, and the text beside it is still compared.
#[test]
fn a_changed_extension_with_a_host_extension_in_it_gives_its_fallback() -> Result<(), Failure> {
    let other = json!({"type": "inline_extension", "name": "other", "children": [text("a")]});
    let shown =
        json!({"type": "span", "attrs": {"classes": ["ext-other"]}, "children": [text("a")]});
    for (word, source, lost) in [
        ("new ", "new [a]{.ext-other}\n", &["0"][..]),
        ("old ", ":spoiler[old :other[a]]\n", &[][..]),
    ] {
        let children = json!([text(word), other]);
        let fallback = json!([text(word), shown]);
        let spoiler = extension("spoiler", &children, &fallback, "old :other[a]");
        check(&json!([spoiler]), &["carve.spoiler"], source, lost)?;
    }
    Ok(())
}

/// carve-rs#6188: the abbreviation makes the text in the slot read otherwise.
#[test]
fn a_change_in_a_slot_is_reported_there() -> Result<(), Failure> {
    let request = json!({"call": "parse", "source": "x :index[ABC]\n\n*[ABC]: meaning\n",
        "options": {"extensions": ["carve.index"]}});
    let mut reply: Value = serde_json::from_str(&api::json::call(&request.to_string()))?;
    let mut tree = reply["ok"]["tree"].take();
    tree["children"][0]["children"][1]["slots"]["term"] = json!([text("ABC")]);
    let request = json!({"call": "writeWithDiagnostics", "tree": tree, "options": {"extensions": ["carve.index"]}});
    let reply: Value = serde_json::from_str(&api::json::call(&request.to_string()))?;
    let losses = reply["ok"]["diagnostics"]
        .as_array()
        .ok_or("no diagnostics")?;
    let losses: Vec<_> = losses
        .iter()
        .map(|loss| (loss["code"].as_str(), loss["path"].as_str()))
        .collect();
    let path = "/children/0/children/1/slots/term/0/value";
    assert_eq!(losses, [(Some("field-unspellable"), Some(path))]);
    Ok(())
}

/// The same form stands in a code span, and only one of the two extensions opens.
#[test]
fn a_form_in_a_code_span_takes_no_place_of_a_source() -> Result<(), Failure> {
    let form = ":wiki[Page^[abc]]";
    let note = pair("inline_footnote", &json!([wiki("Page^[abc]", "F1")]));
    let (open, span) = (wiki("Page^[abc]", "F2"), code(form));
    for (nodes, source) in [
        ([&note, &open, &span], format!("^[F1]{form}`{form}`\n")),
        ([&span, &note, &open], format!("`{form}`^[F1]{form}\n")),
        ([&open, &span, &note], format!("{form}`{form}`^[F1]\n")),
    ] {
        let at = nodes.iter().position(|node| *node == &note).unwrap_or(0);
        check(&json!(nodes), &[], &source, &[&format!("{at}/children/0")])?;
    }
    Ok(())
}

#[test]
fn a_source_of_two_lines_that_does_not_open_gives_its_fallback() -> Result<(), Failure> {
    let note = pair("inline_footnote", &json!([wiki("Page\n^[abc]", "Page")]));
    check(&json!([note]), &[], "^[Page]\n", &["0/children/0"])?;
    let quote = pair(
        "block_quote",
        &json!([pair("paragraph", &json!([wiki("a\nb", "f")]))]),
    );
    let written = write_blocks(&json!([quote]), &[])?;
    assert_eq!(written, ("> :wiki[a\n> b]\n".to_string(), Vec::new()));
    Ok(())
}

#[test]
fn a_source_in_the_caption_of_an_include_is_checked() -> Result<(), Failure> {
    let request =
        json!({"call": "parse", "source": "{{ part.crv @code:rust }}\n^ Cap\n", "options": {}});
    let mut reply: Value = serde_json::from_str(&api::json::call(&request.to_string()))?;
    let mut include = reply["ok"]["tree"]["children"][0].take();
    let note = pair("inline_footnote", &json!([wiki("Page^[abc]", "Page")]));
    include["caption"]["children"][0]["children"] = json!([note]);
    let (source, losses) = write_blocks(&json!([include]), &[])?;
    assert_eq!(source, "{{ part.crv @code:rust }}\n^ ^[Page]\n");
    let path = "/children/0/caption/children/0/children/0/children/0";
    assert_eq!(losses, [format!("{LOST} {path}")]);
    Ok(())
}

/// A bundle leaves `other` and `wiki` in the spoiler, and only the second is a node of an extension in the tree.
#[test]
fn an_unchanged_core_extension_beside_a_claimed_one_keeps_the_source() -> Result<(), Failure> {
    let source = ":spoiler[:other[a] :wiki[b]]\n";
    let options = json!({"extensions": ["carve.spoiler", "carve.wiki"]});
    let request = json!({"call": "parse", "source": source, "options": options});
    let mut reply: Value = serde_json::from_str(&api::json::call(&request.to_string()))?;
    let tree = reply["ok"]["tree"].take();
    let request = json!({"call": "writeWithDiagnostics", "tree": tree, "options": options});
    let reply: Value = serde_json::from_str(&api::json::call(&request.to_string()))?;
    assert_eq!(reply["ok"]["output"], source, "{reply}");
    assert_eq!(reply["ok"]["diagnostics"], json!([]));
    Ok(())
}
