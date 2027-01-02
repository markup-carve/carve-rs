//! C2-W-167, carve#8935: the writer reports the extension list of a document that the written source does not give back.

use carve::api::ast::{BlockExtension, CodeBlock, Node};
use carve::api::extensions::{Bundle, Claim, Claimed, Form, Matcher};
use carve::api::{
    Carve, Extension, ExtensionDeclaration, FormatOptions, IncludeAnswer, Input, ParseOptions,
    RenderOptions, StandardExtension, Tree, TreeReadOptions, WriteOptions, decode_tree,
    encode_tree,
};
use carve::include::{Cause, Includes, Request};
use serde_json::{Value, json};
use std::sync::Arc;

const TABS: &str = "::: tabs\n::: tab \"A\"\na\n:::\n:::\n";
const LIST: &str = "field-unspellable /extensions";

fn declared(name: &str) -> Value {
    json!({"name": name, "version": "1", "required": false, "slots": []})
}

fn document(extensions: &Value, children: &Value) -> Value {
    json!({"type": "document", "astVersion": "3.0", "extensions": extensions, "children": children})
}

fn hi(extensions: &Value) -> Value {
    document(
        extensions,
        &json!([{"type": "paragraph", "children": [{"type": "text", "value": "hi"}]}]),
    )
}

fn read(tree: &Value) -> Tree {
    decode_tree(&tree.to_string(), &TreeReadOptions::default()).expect("tree")
}

fn with(names: &[StandardExtension]) -> WriteOptions {
    let mut options = WriteOptions::default();
    options.extensions = names.iter().copied().map(Into::into).collect();
    options
}

/// The written source, and the code and path of each entry.
fn written(tree: &Value, options: &WriteOptions) -> (String, Vec<String>) {
    written_by(&Carve::new(), tree, options)
}

fn written_by(host: &Carve, tree: &Value, options: &WriteOptions) -> (String, Vec<String>) {
    let result = host
        .write_with_diagnostics(&read(tree), options)
        .expect("write");
    let losses = result.diagnostics.iter();
    let losses = losses.map(|e| format!("{} {}", e.code, e.path.as_deref().unwrap_or("")));
    (result.source, losses.collect())
}

fn losses(tree: &Value, options: &WriteOptions) -> Vec<String> {
    written(tree, options).1
}

fn parsed(source: &str, name: StandardExtension) -> Value {
    let mut host = Carve::new();
    host.enable_standard(name, false).expect("extension");
    let tree = host
        .parse(Input::Text(source), &ParseOptions::default())
        .expect("parse");
    serde_json::from_str(&encode_tree(&tree)).expect("json")
}

#[test]
fn a_list_that_nothing_uses_is_one_loss() {
    let plain = WriteOptions::default();
    let notes = declared("org.example.notes");
    for list in [json!([notes]), json!([notes, declared("org.example.tags")])] {
        let (source, losses) = written(&hi(&list), &plain);
        assert_eq!((source.as_str(), losses), ("hi\n", vec![LIST.to_string()]));
    }
    assert!(
        Carve::new()
            .write(&read(&hi(&json!([notes]))), &plain)
            .is_err()
    );
}

#[test]
fn the_root_data_of_a_namespace_is_a_second_loss() {
    let mut tree = hi(&json!([declared("org.example.notes")]));
    tree["data"] = json!({"org.example.notes": {"a": 1}});
    let data = "field-unspellable /data/org.example.notes";
    assert_eq!(losses(&tree, &WriteOptions::default()), [LIST, data]);
}

#[test]
fn an_empty_list_and_the_ignored_namespaces_are_no_loss() {
    let plain = WriteOptions::default();
    assert!(losses(&hi(&json!([])), &plain).is_empty());
    for name in [
        "carve.source",
        "carve.style",
        "carve.annotation",
        "carve.range",
    ] {
        assert!(
            losses(&hi(&json!([declared(name)])), &plain).is_empty(),
            "{name}"
        );
    }
    let mut range = declared("carve.range");
    range["version"] = json!("2");
    assert_eq!(losses(&hi(&json!([range])), &plain), [LIST]);
}

#[test]
fn the_data_of_a_text_gives_no_declaration_back() {
    let text = json!({"type": "text", "value": "b", "data": {"x.y": 1}});
    let children = json!([{"type": "paragraph", "children": [text]}]);
    let tree = document(&json!([declared("x.y")]), &children);
    let data = "field-unspellable /children/0/children/0/data";
    assert_eq!(losses(&tree, &WriteOptions::default()), [LIST, data]);
}

#[test]
fn a_node_written_as_its_fallback_gives_no_declaration_back() {
    let fallback = json!([{"type": "text", "value": "b"}]);
    let node = json!({"type": "inline_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": fallback});
    let children = json!([{"type": "paragraph", "children": [node]}]);
    let tree = document(&json!([declared("x.y")]), &children);
    let lost = "structure-unspellable /children/0/children/0";
    assert_eq!(losses(&tree, &WriteOptions::default()), [LIST, lost]);
}

#[test]
fn one_node_in_its_source_form_gives_the_declaration_back() {
    let node = |body: &str| {
        json!({"type": "inline_extension", "name": "x.y", "version": "1", "children": [],
            "fallback": [{"type": "text", "value": "f"}], "source": {"form": "inline", "name": "y", "body": body}})
    };
    let letter = json!({"type": "text", "value": "a"});
    let paragraph = |children: Value| json!({"type": "paragraph", "children": children});
    let list = json!([declared("x.y")]);
    let plain = WriteOptions::default();
    let unwritten = "structure-unspellable /children/0/children/1";
    // C2-X-049: no source form starts behind a letter.
    let first = paragraph(json!([letter, node("b")]));
    let alone = written(&document(&list, &json!([first])), &plain);
    assert_eq!(alone, ("af\n".into(), vec![LIST.into(), unwritten.into()]));
    let second = paragraph(json!([node("b")]));
    let beside = written(&document(&list, &json!([first, second])), &plain);
    assert_eq!(beside, ("af\n\n:y[b]\n".into(), vec![unwritten.into()]));
}

#[test]
fn a_source_name_that_no_matcher_of_the_call_takes_gives_no_declaration_back() {
    let options = with(&[StandardExtension::Spoiler]);
    for (source, renamed, losses) in [
        ("::: spoiler\nt\n:::\n", "::: spoiler\nt\n:::\n", vec![]),
        (
            "::: spoiler\nt\n:::\n",
            "::: xyz\nt\n:::\n",
            vec![LIST.into()],
        ),
    ] {
        let mut tree = parsed(source, StandardExtension::Spoiler);
        if renamed != source {
            tree["children"][0]["source"]["name"] = json!("xyz");
        }
        assert_eq!(written(&tree, &options), (renamed.into(), losses));
        // A reader without the extension has no say about the name.
        let plain = written(&tree, &WriteOptions::default());
        assert_eq!(plain, (renamed.into(), vec![]));
    }
}

/// The command line and the JSON calls enable the extensions on the host, not in the options of the write.
#[test]
fn the_extensions_of_the_host_read_the_source_too() {
    let plain = WriteOptions::default();
    for (source, name) in [
        ("::: details\nt\n:::\n", StandardExtension::Details),
        ("::: spoiler\nt\n:::\n", StandardExtension::Spoiler),
        (TABS, StandardExtension::Tabs),
        ("``` math\nx\n```\n", StandardExtension::MathBlock),
    ] {
        let mut host = Carve::new();
        host.enable_standard(name, false).expect("extension");
        let tree = parsed(source, name);
        assert_eq!(written_by(&host, &tree, &plain).1, Vec::<String>::new());
        // The reader declares the extension without this slot.
        let mut changed = tree.clone();
        let slots = changed["extensions"][0]["slots"].as_array_mut();
        slots.expect("slots").push(json!("extra"));
        assert_eq!(written_by(&host, &changed, &plain).1, [LIST], "{source}");
        // A core fence is claimed on the next read. A core div is written so that no matcher takes it.
        let core = Carve::new().parse(Input::Text(source), &ParseOptions::default());
        let core: Value = serde_json::from_str(&encode_tree(&core.expect("parse"))).expect("json");
        let core = document(&tree["extensions"], &core["children"]);
        let (text, losses) = written_by(&host, &core, &plain);
        let given = parsed(&text, name)["extensions"] == tree["extensions"];
        assert_eq!(given, name == StandardExtension::MathBlock);
        assert_eq!(losses.is_empty(), given, "{source}");
    }
}

#[test]
fn a_tab_without_a_record_stands_in_the_source_of_its_tabs() {
    let mut tree = parsed(TABS, StandardExtension::Tabs);
    let tab = tree["children"][0]["slots"]["tabs"][0].as_object_mut();
    assert!(tab.expect("tab").remove("source").is_some());
    let expected = (format!(":{}:\n", TABS.trim_end()), Vec::new());
    assert_eq!(written(&tree, &WriteOptions::default()), expected);
}

#[test]
fn another_node_without_a_record_is_not_taken_for_written() {
    let mut tree = parsed("::: details\nt\n:::\n", StandardExtension::Details);
    let mut math = parsed("``` math\nx\n```\n", StandardExtension::MathBlock);
    let node = math["children"][0].take();
    let declaration = math["extensions"][0].take();
    let list = tree["extensions"].as_array_mut().expect("list");
    list.push(declaration);
    let body = tree["children"][0]["slots"]["body"].as_array_mut();
    let body = body.expect("body");
    body.push(node);
    body[1].as_object_mut().expect("math").remove("source");
    assert!(losses(&tree, &WriteOptions::default()).contains(&LIST.to_string()));
}

/// A registration alone claims nothing, so the matcher of the options still decides.
#[test]
fn an_extension_that_the_host_registered_without_a_matcher_is_read_with_that_of_the_call() {
    let tree = parsed("::: details\nt\n:::\n", StandardExtension::Details);
    let options = with(&[StandardExtension::Details]);
    let mut declaration = ExtensionDeclaration::new("carve.details", "1");
    declaration.slots = vec!["title".into(), "body".into()];
    let mut host = Carve::new();
    host.register_extension(Extension::new(declaration))
        .expect("extension");
    assert_eq!(written_by(&host, &tree, &options).1, Vec::<String>::new());
    let mut changed = tree.clone();
    let slots = changed["extensions"][0]["slots"].as_array_mut();
    slots.expect("slots").push(json!("extra"));
    assert_eq!(written_by(&host, &changed, &options).1, [LIST]);
}

#[test]
fn a_parsed_tree_keeps_its_list_with_and_without_the_extension() {
    let tree = parsed(TABS, StandardExtension::Tabs);
    assert_eq!(tree["extensions"].as_array().map(Vec::len), Some(2));
    for options in [with(&[StandardExtension::Tabs]), WriteOptions::default()] {
        let (source, losses) = written(&tree, &options);
        assert!(losses.is_empty(), "{losses:?}");
        assert_eq!(
            parsed(&source, StandardExtension::Tabs)["extensions"],
            tree["extensions"]
        );
    }
    let mut host = Carve::new();
    host.enable_standard(StandardExtension::Tabs, false)
        .expect("extension");
    let format = host.format_with_diagnostics(TABS, &FormatOptions::default());
    assert!(format.expect("format").diagnostics.is_empty());
}

#[test]
fn a_declaration_beside_a_parsed_list_is_a_loss() {
    let mut tree = parsed(TABS, StandardExtension::Tabs);
    let list = tree["extensions"].as_array_mut().expect("list");
    list.push(declared("org.example.notes"));
    assert_eq!(losses(&tree, &with(&[StandardExtension::Tabs])), [LIST]);
}

/// The parse with the extensions of the call declares its own entry. A writer without the extension cannot know it.
#[test]
fn a_changed_declaration_is_a_loss_where_the_call_enables_the_extension() {
    let tree = parsed(TABS, StandardExtension::Tabs);
    for (field, value) in [
        ("required", json!(true)),
        ("slots", json!(["title", "body", "more"])),
    ] {
        let mut changed = tree.clone();
        changed["extensions"][0][field] = value;
        assert_eq!(
            losses(&changed, &with(&[StandardExtension::Tabs])),
            [LIST],
            "{field}"
        );
    }
    let mut reversed = tree;
    reversed["extensions"][0]["slots"] = json!(["body", "title"]);
    assert!(losses(&reversed, &WriteOptions::default()).is_empty());
}

#[test]
fn an_enabled_extension_without_a_node_is_a_loss() {
    let tree = hi(&json!([declared("carve.spoiler")]));
    assert_eq!(losses(&tree, &with(&[StandardExtension::Spoiler])), [LIST]);
}

fn details(children: &Value) -> Value {
    let tree = parsed("::: details\nt\n:::\n", StandardExtension::Details);
    document(&tree["extensions"], children)
}

/// carve-rs#6540: the writer parses its output only where a source name stands in a place that a matcher reads.
#[test]
fn a_source_name_in_prose_gives_no_declaration_back() {
    let options = with(&[StandardExtension::Details]);
    for text in [
        "the details here",
        "details",
        "a: details",
        "x `details",
        "::: details",
    ] {
        let node = json!({"type": "paragraph", "children": [{"type": "text", "value": text}]});
        assert_eq!(losses(&details(&json!([node])), &options), [LIST], "{text}");
    }
}

#[test]
fn a_node_in_the_locator_of_a_citation_gives_the_declaration_back() {
    let node = json!({"type": "inline_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": [{"type": "text", "value": "f"}], "source": {"form": "inline", "name": "y", "body": "b"}});
    let citation = |locator: &Value| {
        let citation = json!({"type": "citation", "key": "doe", "namespace": "citation",
            "locator": {"label": "page", "children": [locator]}});
        let group =
            json!({"type": "citation_group", "raw": "[@doe, p. :y[b]]", "children": [citation]});
        let children = json!([{"type": "paragraph", "children": [group]}]);
        let include =
            json!({"type": "include", "path": "c.crv", "file": "c.crv", "children": children});
        document(&json!([declared("x.y")]), &json!([include]))
    };
    let plain = WriteOptions::default();
    assert!(losses(&citation(&node), &plain).is_empty());
    let text = json!({"type": "text", "value": "4"});
    assert_eq!(losses(&citation(&text), &plain), [LIST]);
}

/// A claimer of the host can build a core node that another matcher takes, and no source name of that one is written.
#[test]
fn a_node_that_a_claimer_builds_gives_the_declaration_back() {
    let claimer = |_: &Claim<'_>| {
        let mut code = CodeBlock::default();
        code.syntax = Some("math".into());
        code.value = "x".into();
        let mut node = BlockExtension::default();
        node.name = "x.box".into();
        node.version = "1".into();
        node.fallback = vec![Node::Paragraph(Box::default())].into();
        node.children = vec![Node::CodeBlock(Box::new(code))].into();
        Some(Claimed::Block(node))
    };
    let mut bundle = Bundle::default();
    let declaration = ExtensionDeclaration::new("x.box", "1");
    bundle.extensions.push(Extension::new(declaration));
    let matcher = Matcher::new("x.box", Form::Div, "box", claimer);
    bundle.matchers.push(matcher);
    let mut host = Carve::new();
    host.register(bundle).expect("bundle");
    host.enable_standard(StandardExtension::MathBlock, false)
        .expect("extension");
    let source = "::: box\nt\n:::\n";
    let tree = host.parse(Input::Text(source), &ParseOptions::default());
    let mut tree: Value = serde_json::from_str(&encode_tree(&tree.expect("parse"))).expect("json");
    assert_eq!(tree["extensions"].as_array().map(Vec::len), Some(2));
    tree["children"][0]["children"] = json!([]);
    let plain = WriteOptions::default();
    assert_eq!(written_by(&host, &tree, &plain), (source.into(), vec![]));
}

/// The nodes stand in the source of the included file, which the written directive names.
#[test]
fn an_extension_in_an_expanded_include_is_no_loss() {
    let resolver = Arc::new(|request: &Request<'_>| {
        (request.path == "c.crv")
            .then(|| IncludeAnswer::new(TABS.as_bytes().to_vec(), "c.crv".to_string()))
            .ok_or(Cause::NotFound)
    });
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(resolver));
    let mut host = Carve::new();
    host.enable_standard(StandardExtension::Tabs, false)
        .expect("extension");
    let source = "{{ c.crv }}\n";
    let tree = host
        .parse(Input::Text(source), &options.parse_options())
        .expect("parse");
    let json = encode_tree(&tree);
    assert!(json.contains("\"extensions\""), "{json}");
    for options in [with(&[StandardExtension::Tabs]), WriteOptions::default()] {
        let result = Carve::new().write(&tree, &options);
        assert_eq!(result.expect("no loss"), source);
    }
}

/// A host can hold callbacks, which must not take these from the public options.
#[test]
fn the_options_stay_safe_to_use_across_a_caught_panic() {
    fn is_safe<T: std::panic::UnwindSafe + std::panic::RefUnwindSafe + Send + Sync>() {}
    is_safe::<WriteOptions>();
}
