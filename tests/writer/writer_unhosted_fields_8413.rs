//! C2-W-117: a text and a non-breaking space lose `attrs`, `lang` and `dir` at the field. C2-X-057: the fallback of a
//! wiki is one text.

use crate::tree_losses::beside_the_list;
use carve::api::{self, Carve, ParseOptions, StandardExtension, TreeReadOptions, WriteOptions};
use serde_json::{Value, json};

type Failure = Box<dyn std::error::Error>;

fn write(document: &Value, extensions: &[&str]) -> Result<(String, Vec<String>), Failure> {
    write_with(&Carve::new(), document, extensions)
}

fn write_with(
    host: &Carve,
    document: &Value,
    extensions: &[&str],
) -> Result<(String, Vec<String>), Failure> {
    let tree = api::decode_tree(&document.to_string(), &TreeReadOptions::default())?;
    let mut options = WriteOptions::default();
    for name in extensions {
        options.extensions.push(name.parse()?);
    }
    let written = host.write_with_diagnostics(&tree, &options)?;
    let losses = beside_the_list(&written.diagnostics)
        .into_iter()
        .map(|loss| format!("{} {}", loss.code, loss.path.as_deref().unwrap_or("")));
    Ok((written.source, losses.collect()))
}

fn document(children: &Value) -> Value {
    json!({"type": "document", "astVersion": "3.0", "children": children})
}

fn paragraph(children: &Value) -> Value {
    document(&json!([{"type": "paragraph", "children": children}]))
}

/// `(`, a wiki node of the source `:wiki[a|]` with this fallback, `)`.
fn wiki(fallback: &Value) -> Value {
    let mut tree = paragraph(&json!([
        {"type": "text", "value": "("},
        {"type": "inline_extension", "name": "carve.wiki", "version": "1", "props": {"target": "a"},
            "children": [], "fallback": fallback, "source": {"form": "inline", "name": "wiki", "body": "a|"}},
        {"type": "text", "value": ")"},
    ]));
    tree["extensions"] =
        json!([{"name": "carve.wiki", "version": "1", "required": false, "slots": []}]);
    tree
}

#[test]
fn a_wiki_that_does_not_read_back_writes_its_fallback() -> Result<(), Failure> {
    let lost = ["structure-unspellable /children/0/children/1"];
    let wrong = json!([{"type": "text", "value": "b"}]);
    for (fallback, source, losses) in [
        (
            json!([{"type": "text", "value": ""}]),
            "(:wiki[a|])\n",
            &[][..],
        ),
        (json!([]), "()\n", &lost),
        (wrong.clone(), "(b)\n", &lost),
        (
            json!([{"type": "text", "value": "", "lang": "de"}]),
            "()\n",
            &[
                "structure-unspellable /children/0/children/1",
                "field-unspellable /children/0/children/1/fallback/0/lang",
            ],
        ),
    ] {
        let expected = (
            source.to_string(),
            losses.iter().map(ToString::to_string).collect(),
        );
        assert_eq!(write(&wiki(&fallback), &["carve.wiki"])?, expected);
        // The matchers of the host count too.
        for renderer in [false, true] {
            let mut host = Carve::new();
            host.enable_standard("carve.wiki".parse()?, renderer)?;
            assert_eq!(write_with(&host, &wiki(&fallback), &[])?, expected);
        }
    }
    // C2-X-023: a writer without the matcher keeps the source form.
    assert_eq!(write(&wiki(&wrong), &[])?, ("(:wiki[a|])\n".into(), vec![]));
    Ok(())
}

#[test]
fn a_text_loses_its_fields_and_nothing_else() -> Result<(), Failure> {
    let class = json!({"classes": ["k"]});
    for (children, source, losses) in [
        (
            json!([{"type": "text", "value": "a", "attrs": class, "lang": "de", "dir": "rtl"}, {"type": "code", "value": "x"}]),
            "a`x`\n",
            &["0/attrs", "0/lang", "0/dir"][..],
        ),
        (
            json!([{"type": "text", "value": "a", "attrs": class}, {"type": "text", "value": "b", "lang": "de"}]),
            "ab\n",
            &["0/attrs", "1/lang"],
        ),
        (
            json!([{"type": "text", "value": "a"}, {"type": "non_breaking_space", "dir": "rtl"}, {"type": "text", "value": "b"}]),
            "a\\ b\n",
            &["1/dir"],
        ),
        (
            json!([{"type": "strong", "children": [{"type": "text", "value": "a", "lang": "de"}]}]),
            "*a*\n",
            &["0/children/0/lang"],
        ),
    ] {
        let losses = losses
            .iter()
            .map(|at| format!("field-unspellable /children/0/children/{at}"));
        assert_eq!(
            write(&paragraph(&children), &[])?,
            (source.to_string(), losses.collect())
        );
    }
    Ok(())
}

#[test]
fn the_caption_of_a_claimed_fence_loses_its_fields() -> Result<(), Failure> {
    let mut tree = document(
        &json!([{"type": "block_extension", "name": "carve.fencedRender.mermaid", "version": "1",
        "children": [], "source": {"form": "fence", "name": "mermaid", "body": "g\n"},
        "fallback": [{"type": "code_block", "syntax": "mermaid", "value": "g\n", "caption": {"type": "caption",
            "children": [{"type": "paragraph", "children": [{"type": "text", "value": "c", "lang": "de"}]}]}}]}]),
    );
    tree["extensions"] = json!([{"name": "carve.fencedRender.mermaid", "version": "1", "required": false, "slots": []}]);
    let expected = (
        "```mermaid\ng\n```\n^ c\n".to_string(),
        vec![
            "field-unspellable /children/0/fallback/0/caption/children/0/children/0/lang"
                .to_string(),
        ],
    );
    assert_eq!(write(&tree, &[])?, expected);
    assert_eq!(write(&tree, &["carve.fencedRender.mermaid"])?, expected);
    Ok(())
}

#[test]
fn a_text_that_the_writer_does_not_spell_ends_the_write() -> Result<(), Failure> {
    let text = json!([{"type": "text", "value": "4", "lang": "de"}]);
    let citation = json!([{"type": "citation_group", "raw": "[@doe, p. 4]", "children": [
        {"type": "citation", "key": "doe", "namespace": "citation",
            "locator": {"label": "page", "children": text}}]}]);
    let losses = [
        "structure-unspellable /children/0/children/0",
        "field-unspellable /children/0/children/0/children/0/locator/children/0/lang",
    ];
    assert_eq!(
        write(&paragraph(&citation), &[])?,
        (
            "[@doe, p. 4]\n".to_string(),
            losses.map(String::from).to_vec()
        )
    );
    let mut titled = paragraph(&json!([{"type": "text", "value": "a"}]));
    titled["metadata"] = json!({"title": text});
    assert_eq!(write(&titled, &[])?.0, "a\n");
    Ok(())
}

#[test]
fn a_code_value_behind_a_text_with_a_language_is_repaired() -> Result<(), Failure> {
    let tree = document(
        &json!([{"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "tight",
        "children": [{"type": "list_item", "children": [{"type": "paragraph", "children": [
            {"type": "text", "value": "a", "lang": "de"}, {"type": "text", "value": "b"}, {"type": "soft_break"},
            {"type": "text", "value": "1. "}, {"type": "code", "value": "\n1. "}]}]}]}]),
    );
    let at = "field-unspellable /children/0/children/0/children/0/children";
    let losses = vec![format!("{at}/0/lang"), format!("{at}/4/value")];
    assert_eq!(
        write(&tree, &[])?,
        ("- ab\n  1\\. ` 1. `\n".to_string(), losses)
    );
    Ok(())
}

#[test]
fn a_wiki_with_standard_data_reads_back() -> Result<(), Failure> {
    let mut tree = wiki(&json!([{"type": "text", "value": ""}]));
    tree["extensions"] = json!([
        {"name": "carve.source", "version": "1", "required": false, "slots": []},
        {"name": "carve.wiki", "version": "1", "required": false, "slots": []},
    ]);
    tree["children"][0]["children"][1]["data"] = json!({"carve.source": {"format": "html", "locator": {"part": "input"}, "importer": {"name": "x", "version": "1"}}});
    assert_eq!(
        write(&tree, &["carve.wiki"])?,
        ("(:wiki[a|])\n".to_string(), Vec::new())
    );
    Ok(())
}

#[test]
fn an_unread_fallback_keeps_the_claim_around_it() -> Result<(), Failure> {
    let mut host = Carve::new();
    for name in [StandardExtension::Tabs, StandardExtension::Wiki] {
        host.enable_standard(name, false)?;
    }
    let source = "::: tabs\n::: tab \"T\"\n:wiki[a]\n:::\n:::\n";
    let tree = host.parse(source, &ParseOptions::default())?;
    let mut tree = serde_json::from_str::<Value>(&api::encode_tree(&tree))?;
    let tabs = write(&tree, &["carve.tabs"])?;
    let wiki = "/children/0/slots/tabs/0/slots/body/0/children/0";
    let text = tree.pointer_mut(&format!("{wiki}/fallback/0"));
    text.ok_or("no wiki in the tab")?["lang"] = json!("de");
    assert_eq!(write(&tree, &["carve.tabs"])?, tabs);
    // With its matcher the wiki reads back, so its fallback must be the one that the claim gives.
    let fallback = tree.pointer_mut(&format!("{wiki}/fallback"));
    *fallback.ok_or("no fallback")? = json!([]);
    let written = write(&tree, &["carve.tabs", "carve.wiki"])?;
    assert_eq!(written.1, ["structure-unspellable /children/0"]);
    Ok(())
}

#[test]
fn a_resolved_include_does_not_break_the_claim_around_it() -> Result<(), Failure> {
    let mut host = Carve::new();
    host.enable_standard(StandardExtension::Tabs, false)?;
    let tree = host.parse(
        "::: tabs\n::: tab \"T\"\n{{ a }}\n:::\n:::\n",
        &ParseOptions::default(),
    )?;
    let mut tree = serde_json::from_str::<Value>(&api::encode_tree(&tree))?;
    let include = tree
        .pointer_mut("/children/0/slots/tabs/0/slots/body/0")
        .ok_or("no include in the tab")?;
    include["file"] = json!("a.crv");
    include["children"] =
        json!([{"type": "paragraph", "children": [{"type": "text", "value": "x", "lang": "de"}]}]);
    let source = ":::: tabs\n::: tab \"T\"\n{{ a }}\n:::\n::::\n";
    assert_eq!(write(&tree, &["carve.tabs"])?, (source.into(), vec![]));
    Ok(())
}

#[test]
fn a_wiki_with_the_source_of_another_name_writes_its_fallback() -> Result<(), Failure> {
    let mut tree = wiki(&json!([{"type": "text", "value": "a"}]));
    tree["children"][0]["children"][1]["source"] =
        json!({"form": "inline", "name": "other", "body": "a"});
    let lost = vec!["structure-unspellable /children/0/children/1".to_string()];
    assert_eq!(write(&tree, &["carve.wiki"])?, ("(a)\n".to_string(), lost));
    Ok(())
}
