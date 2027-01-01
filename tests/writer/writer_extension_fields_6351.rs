//! C2-X-023, C2-W-117: the source of an extension stays when it cannot spell a field, and that field is reported alone.

use carve::api::{self, Carve, TreeReadOptions, WriteOptions};
use serde_json::{Value, json};

type Failure = Box<dyn std::error::Error>;

fn write(node: &Value) -> Result<(String, Vec<String>), Failure> {
    write_all(&json!([node]))
}

fn write_all(children: &Value) -> Result<(String, Vec<String>), Failure> {
    let document = json!({
        "type": "document",
        "astVersion": "3.0",
        "extensions": [{"name": "x.y", "version": "1", "required": false, "slots": ["s"]}],
        "children": children,
    });
    let tree = api::decode_tree(&document.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let losses = written
        .diagnostics
        .iter()
        .map(|loss| format!("{} {}", loss.code, loss.path.as_deref().unwrap_or("")));
    Ok((written.source, losses.collect()))
}

/// An extension of the source `form` with `fields`, inline in a paragraph.
fn extension(form: &str, body: &str, fields: &Value) -> Value {
    let kind = if form == "inline" { "inline" } else { "block" };
    let mut node = json!({
        "type": format!("{kind}_extension"),
        "name": "x.y",
        "version": "1",
        "children": [],
        "fallback": [],
        "source": {"form": form, "name": "foo", "body": body},
    });
    if let (Some(node), Some(fields)) = (node.as_object_mut(), fields.as_object()) {
        node.extend(fields.clone());
    }
    if kind == "block" {
        return node;
    }
    json!({"type": "paragraph", "children": [
        {"type": "text", "value": "a "}, node, {"type": "text", "value": " b"},
    ]})
}

/// The fields of a node, the attribute block of its source and the fields that source loses.
fn fields() -> Vec<(Value, &'static str, &'static [&'static str])> {
    vec![
        (json!({}), "", &[]),
        (json!({"dir": "rtl"}), "", &["dir"]),
        (json!({"lang": "de", "dir": "rtl"}), "{:de}", &["dir"]),
        (
            json!({"attrs": {"id": "i", "classes": ["c"]}, "dir": "ltr"}),
            "{#i .c}",
            &["dir"],
        ),
        (
            json!({"metadata": {"title": [{"type": "text", "value": "m"}]}}),
            "",
            &["metadata"],
        ),
        (
            json!({"attrs": {"classes": ["a b"]}}),
            "{class=\"a b\"}",
            &["attrs"],
        ),
        (
            json!({"attrs": {"classes": ["a\nb"]}}),
            "{class=\"a b\"}",
            &["attrs"],
        ),
        (json!({"attrs": {"id": "i\nj"}}), "{id=\"i j\"}", &["attrs"]),
        (
            json!({"attrs": {"keyValues": [["k", "a\nb"]]}}),
            "{k=\"a b\"}",
            &["attrs/keyValues/0/1"],
        ),
        (
            json!({"attrs": {"keyValues": [["k", "a\nb"]]}, "dir": "rtl"}),
            "{k=\"a b\"}",
            &["dir", "attrs/keyValues/0/1"],
        ),
        (
            json!({"attrs": {"classes": ["c d"], "keyValues": [["k", "a\nb"]]}}),
            "{class=\"c d\" k=\"a b\"}",
            &["attrs"],
        ),
        (
            json!({"attrs": {"id": "i"}, "lang": "a b", "dir": "rtl"}),
            "{#i}",
            &["lang", "dir"],
        ),
        (json!({"lang": "de}"}), "", &["lang"]),
        (json!({"lang": "de\n"}), "", &["lang"]),
        (json!({"id": "n1", "slots": {"s": []}}), "", &[]),
    ]
}

fn source(form: &str, block: &str) -> String {
    let above = if block.is_empty() {
        String::new()
    } else {
        format!("{block}\n")
    };
    match form {
        "div" => format!("{above}::: foo\nq\n:::\n"),
        "fence" => format!("{above}```foo\nq\n```\n"),
        "leaf" => format!("::foo[q]{block}\n"),
        _ => format!("a :foo[q]{block} b\n"),
    }
}

#[test]
fn a_field_without_a_spelling_is_lost_alone() -> Result<(), Failure> {
    for (form, body, path) in [
        ("div", "q\n", "/children/0"),
        ("fence", "q\n", "/children/0"),
        ("leaf", "q", "/children/0"),
        ("inline", "q", "/children/0/children/1"),
    ] {
        for (fields, block, lost) in fields() {
            let lost = lost
                .iter()
                .map(|field| format!("field-unspellable {path}/{field}"));
            assert_eq!(
                write(&extension(form, body, &fields))?,
                (source(form, block), lost.collect()),
                "{form} {fields}"
            );
        }
    }
    Ok(())
}

fn fence(value: &str, caption: bool) -> Value {
    let mut code = json!({"type": "code_block", "syntax": "foo", "value": value});
    if caption {
        code["caption"] = json!({"type": "caption", "children": [
            {"type": "paragraph", "children": [{"type": "text", "value": "cap"}]},
        ]});
    }
    json!([code])
}

#[test]
fn a_captioned_fence_keeps_its_caption() -> Result<(), Failure> {
    let fields = json!({"dir": "rtl", "fallback": fence("q\n", true)});
    assert_eq!(
        write(&extension("fence", "q\n", &fields))?,
        (
            "```foo\nq\n```\n^ cap\n".to_string(),
            vec!["field-unspellable /children/0/dir".to_string()]
        )
    );
    Ok(())
}

#[test]
fn a_fence_body_without_a_last_line_feed_is_not_its_source() -> Result<(), Failure> {
    let undeclared = "field-unspellable /extensions";
    let lost = "structure-unspellable /children/0";
    let value = "field-unspellable /children/0/fallback/0/value";
    let attrs = json!({"keyValues": [["k", "a\nb"]]});
    for (fallback, text, losses) in [
        (json!([]), "\n", &[undeclared, lost][..]),
        (fence("q\n", false), "```foo\nq\n```\n", &[undeclared, lost]),
        (
            fence("q", false),
            "```foo\nq\n```\n",
            &[undeclared, lost, value],
        ),
        (
            fence("q", true),
            "```foo\nq\n```\n^ cap\n",
            &[undeclared, lost, value],
        ),
    ] {
        let fields = json!({"dir": "rtl", "attrs": attrs, "fallback": fallback});
        assert_eq!(
            write(&extension("fence", "q", &fields))?,
            (
                text.to_string(),
                losses.iter().map(ToString::to_string).collect()
            ),
            "{fallback}"
        );
    }
    Ok(())
}

#[test]
fn an_inline_source_with_a_title_or_a_label_is_not_spelled() -> Result<(), Failure> {
    for field in ["title", "groupLabel"] {
        let mut source = json!({"form": "inline", "name": "foo", "body": "q"});
        source[field] = json!("T");
        assert_eq!(
            write(&extension("inline", "q", &json!({"source": source})))?,
            (
                "a  b\n".to_string(),
                vec![
                    "field-unspellable /extensions".to_string(),
                    "structure-unspellable /children/0/children/1".to_string()
                ]
            ),
            "{field}"
        );
    }
    Ok(())
}

#[test]
fn a_refused_body_and_its_spelled_sibling_keep_their_own_result() -> Result<(), Failure> {
    let refused = extension("div", "q", &json!({}));
    let spelled = extension("div", "q\n", &json!({"dir": "rtl"}));
    let source = "::: foo\nq\n:::\n";
    assert_eq!(
        write_all(&json!([refused, spelled]))?,
        (
            source.to_string(),
            vec![
                "structure-unspellable /children/0".to_string(),
                "field-unspellable /children/1/dir".to_string()
            ]
        )
    );
    assert_eq!(
        write_all(&json!([spelled, refused, spelled]))?,
        (
            format!("{source}\n{source}"),
            vec![
                "field-unspellable /children/0/dir".to_string(),
                "structure-unspellable /children/1".to_string(),
                "field-unspellable /children/2/dir".to_string()
            ]
        )
    );
    Ok(())
}

#[test]
fn a_language_with_a_pipe_keeps_the_source_in_a_table_cell() -> Result<(), Failure> {
    let fields = json!({"lang": "de k=\"x|y\"", "dir": "rtl"});
    let paragraph = extension("inline", "q", &fields);
    let cell = json!({"type": "table_cell", "header": false, "children": [
        {"type": "cell_paragraph", "children": paragraph["children"]},
    ]});
    let table = json!({"type": "table", "columns": [{"type": "table_column"}], "children": [
        {"type": "table_body", "children": [{"type": "table_row", "children": [cell]}]},
    ]});
    let path = "/children/0/children/0/children/0/children/0/children/0/children/1";
    assert_eq!(
        write(&table)?,
        (
            "| a :foo[q] b |\n".to_string(),
            vec![
                format!("field-unspellable {path}/lang"),
                format!("field-unspellable {path}/dir")
            ]
        )
    );
    Ok(())
}

#[test]
fn a_lost_field_keeps_the_text_behind_its_source() -> Result<(), Failure> {
    for (text, spelled) in [("{:de}", "\\{\\:de\\}"), ("{}", "\\{\\}")] {
        for (fields, block, lost) in [
            (json!({"dir": "rtl"}), "", "dir"),
            (json!({"lang": "fr", "dir": "rtl"}), "{:fr}", "dir"),
            (json!({"lang": "a b"}), "", "lang"),
        ] {
            let mut paragraph = extension("inline", "q", &fields);
            paragraph["children"][2]["value"] = json!(text);
            assert_eq!(
                write(&paragraph)?,
                (
                    format!("a :foo[q]{block}{spelled}\n"),
                    vec![format!("field-unspellable /children/0/children/1/{lost}")]
                ),
                "{fields} {text}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_refusal_does_not_reach_a_body_of_the_same_spelling() -> Result<(), Failure> {
    let body = "```\n:::\n```";
    let fallback = json!([{"type": "paragraph", "children": [{"type": "text", "value": "f"}]}]);
    let fields = json!({"fallback": fallback});
    let spelled = format!("{body}\n");
    assert_eq!(
        write_all(&json!([
            extension("div", body, &fields),
            extension("div", &spelled, &fields)
        ]))?,
        (
            "f\n\n:::: foo\n```\n:::\n```\n::::\n".to_string(),
            vec!["structure-unspellable /children/0".to_string()]
        )
    );
    Ok(())
}

#[test]
fn a_lost_block_that_writes_nothing_hides_no_field_behind_it() -> Result<(), Failure> {
    let mut unspelled = extension("div", "q\n", &json!({}));
    if let Some(node) = unspelled.as_object_mut() {
        node.remove("source");
    }
    let text =
        |value: &str| json!({"type": "paragraph", "children": [{"type": "text", "value": value}]});
    let mut blank = unspelled.clone();
    blank["fallback"] = json!([{"type": "paragraph", "children": []}]);
    for lost in [unspelled, blank, extension("div", "q", &json!({}))] {
        for (attrs, block) in [
            (json!({"classes": ["a\nb"]}), "{class=\"a b\"}"),
            (json!({"classes": ["a b"]}), "{class=\"a b\"}"),
            (json!({"id": "a\r\nb"}), "{id=\"a\r b\"}"),
            (
                json!({"classes": ["a\nb"], "keyValues": [["k", "a\nb"]]}),
                "{class=\"a b\" k=\"a b\"}",
            ),
        ] {
            let kept = extension("div", "q\n", &json!({"attrs": attrs}));
            let source = format!("> {block}\n> ::: foo\n> q\n> :::\n");
            for (blocks, source, at) in [
                (json!([lost, kept]), source.clone(), 1),
                (json!([lost, lost, kept]), source.clone(), 2),
                (
                    json!([text("p"), lost, kept, text("r")]),
                    format!("> p\n>\n{source}>\n> r\n"),
                    2,
                ),
            ] {
                let (written, losses) = write(&json!({"type": "block_quote", "children": blocks}))?;
                assert_eq!(written, source, "{blocks}");
                let fields: Vec<_> = losses
                    .iter()
                    .filter(|loss| !loss.starts_with("structure-unspellable"))
                    .collect();
                let field = format!("field-unspellable /children/0/children/{at}/attrs");
                assert_eq!(fields, [&field], "{blocks}");
                let kept = format!("structure-unspellable /children/0/children/{at}");
                assert!(!losses.contains(&kept), "{blocks} {losses:?}");
            }
        }
    }
    Ok(())
}

/// Writes a paragraph of `children`, and gives its source and the reports of its fields.
fn write_inlines(children: &Value) -> Result<(String, Vec<String>), Failure> {
    let (source, mut losses) = write(&json!({"type": "paragraph", "children": children}))?;
    losses.retain(|loss| loss.starts_with("field-unspellable"));
    Ok((source, losses))
}

fn inline(fields: &Value) -> Value {
    extension("inline", "q", fields)["children"][1].clone()
}

#[test]
fn a_lost_field_does_not_let_the_text_behind_a_sibling_become_its_language() -> Result<(), Failure>
{
    let (plain, lossy) = (
        inline(&json!({})),
        inline(&json!({"attrs": {"classes": ["a b"]}})),
    );
    let french = inline(&json!({"lang": "fr"}));
    let text = |value: &str| json!({"type": "text", "value": value});
    let strong = |node: &Value| json!({"type": "strong", "children": [node]});
    let behind = text("{:de}");
    let at = "field-unspellable /children/0/children";
    for (children, source, lost) in [
        (
            json!([lossy, text(" "), plain, behind]),
            ":foo[q]{class=\"a b\"} :foo[q]\\{:de}\n",
            "0/attrs",
        ),
        (
            json!([lossy, text(" "), french, behind]),
            ":foo[q]{class=\"a b\"} :foo[q]{:fr}\\{:de}\n",
            "0/attrs",
        ),
        (
            json!([text(" "), plain, behind]),
            " :foo[q]\\{\\:de\\}\n",
            "0/value",
        ),
        (
            json!([strong(&lossy), behind]),
            "*:foo[q]{class=\"a b\"}*\\{:de}\n",
            "0/children/0/attrs",
        ),
    ] {
        assert_eq!(
            write_inlines(&children)?,
            (source.to_string(), vec![format!("{at}/{lost}")]),
            "{children}"
        );
    }
    Ok(())
}

#[test]
fn a_lost_field_is_reported_beside_a_lost_inline() -> Result<(), Failure> {
    let lossy = inline(&json!({"attrs": {"classes": ["a\nb"]}}));
    let mut lost = inline(&json!({}));
    if let Some(node) = lost.as_object_mut() {
        node.remove("source");
    }
    let brace = json!({"type": "text", "value": "{k=v}"});
    let strong = |children: Value| json!({"type": "strong", "children": children});
    let spelled = ":foo[q]{class=\"a b\"}";
    let at = "field-unspellable /children/0/children";
    for (children, source, field) in [
        (
            json!([strong(json!([lossy, lost, brace])), brace]),
            format!("*{spelled}\\{{k=v}}*\\{{k=v}}\n"),
            "0/children/0/attrs",
        ),
        (
            json!([strong(json!([lost, lossy, brace])), brace]),
            format!("*{spelled}\\{{k=v}}*\\{{k=v}}\n"),
            "0/children/1/attrs",
        ),
        (
            json!([lost, {"type": "soft_break"}, lossy]),
            format!("\n{spelled}\n"),
            "2/attrs",
        ),
    ] {
        assert_eq!(
            write_inlines(&children)?,
            (source, vec![format!("{at}/{field}")]),
            "{children}"
        );
    }
    Ok(())
}
