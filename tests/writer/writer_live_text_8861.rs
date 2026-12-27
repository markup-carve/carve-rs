//! C2-W-088: where the same letters stand before a lost node and a text that spells it, their order tells them apart
//! (carve#8861).
use crate::tree_losses::{FIELD, NODE, block, check, text};
use carve::api::{Carve, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn raw(value: &str) -> Value {
    json!({"type": "raw_inline", "format": "html", "value": value})
}

fn with_onclick(mut node: Value, value: &str) -> Value {
    node["attrs"] = json!({"keyValues": [["onclick", value]]});
    node
}

/// The source of the document `blocks`.
fn write(blocks: &[Value]) -> String {
    let extensions = json!([{"name": "x.y", "version": "1", "required": false, "slots": []}]);
    let tree = json!({"type": "document", "astVersion": "3.0", "extensions": extensions, "children": blocks});
    let tree =
        decode_tree(&tree.to_string(), &TreeReadOptions::default()).expect("the tree is read");
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default());
    written.expect("the tree is written").source
}

fn paragraph(inlines: &[Value]) -> Value {
    block("paragraph", &json!(inlines))
}

#[test]
fn text_behind_the_letters_of_a_lost_raw_node_stays_text() {
    let blocks = [
        paragraph(&[code("q"), raw("<script>alert(1)</script>")]),
        paragraph(&[code("<script>"), code("alert(1)</script>"), text("{=html}")]),
    ];
    let source =
        "`q``<script>alert(1)</script>`\\{=html}\n\n`<script>alert(1)</script>`\\{=html}\n";
    check(&blocks, source, &[(NODE, "/0/0"), (NODE, "/1/1")]).expect("the tree is written");
}

#[test]
fn text_behind_the_letters_of_a_lost_attribute_stays_text() {
    let blocks = [
        paragraph(&[with_onclick(text("click here now"), "y")]),
        paragraph(&[
            text("click here "),
            code("no"),
            code("w"),
            text("{onclick=y}"),
        ]),
    ];
    let source = "click here now\n\nclick here `now`\\{onclick=y}\n";
    check(&blocks, source, &[(FIELD, "/0/0/attrs"), (NODE, "/1/2")]).expect("the tree is written");
}

#[test]
fn a_raw_node_beside_its_twin_stays_in_either_order() {
    let lost = paragraph(&[with_onclick(text("x"), "z")]);
    let spelled = [code("a"), code("b"), text("{=html}")];
    let first = [&[raw("ab"), text(" ")], &spelled[..]].concat();
    let source = "x\n\n`ab`{=html} `ab`\\{=html}\n";
    let losses = [(FIELD, "/0/0/attrs"), (NODE, "/1/3")];
    check(&[lost.clone(), paragraph(&first)], source, &losses).expect("the tree is written");

    let raw_behind = [&spelled[..], &[text(" "), raw("ab")]].concat();
    let source = "x\n\n`ab`\\{=html} `ab`{=html}\n";
    let losses = [(FIELD, "/0/0/attrs"), (NODE, "/1/1")];
    check(&[lost, paragraph(&raw_behind)], source, &losses).expect("the tree is written");
}

#[test]
fn an_attribute_stays_beside_a_text_that_spells_it() {
    let twins = [
        with_onclick(code("a"), "y"),
        text(" "),
        code("a"),
        text("{onclick=y}"),
    ];
    let blocks = [
        paragraph(&[with_onclick(text("a"), "y")]),
        paragraph(&twins),
    ];
    let source = "a\n\n`a`{onclick=y} `a`\\{onclick=y}\n";
    check(&blocks, source, &[(FIELD, "/0/0/attrs")]).expect("the tree is written");
}

#[test]
fn joined_attributes_stay_apart_from_a_text_behind_them() {
    let classed = |mut node: Value, name: &str| {
        node["attrs"] = json!({"classes": [name]});
        node
    };
    let lost = paragraph(&[classed(text("z"), "x")]);
    let spelled = [code("a"), classed(code("b"), "k"), text("{.x}")];
    let source = "z\n\n`ab`{.k}\\{.x}\n";
    let written = write(&[lost.clone(), paragraph(&spelled)]);
    assert_eq!(written, source);
    let spelled = [
        classed(text("abc"), "k"),
        code("!"),
        code("?"),
        text("{.x}"),
    ];
    let written = write(&[lost, paragraph(&spelled)]);
    assert_eq!(written, "z\n\nabc`!?`\\{.x}\n");
}

#[test]
fn a_lost_title_moves_no_text_or_node_behind_it() {
    let title = json!([text("a\nb"), with_onclick(code("c"), "z")]);
    let children = json!([paragraph(&[with_onclick(code("d"), "y")])]);
    let blocks = [
        json!({"type": "div", "title": title, "children": children}),
        paragraph(&[code("d"), code("e"), text("{onclick=y}")]),
        paragraph(&[with_onclick(code("d"), "y")]),
    ];
    let source = ":::\n`d`{onclick=y}\n:::\n\n`de`\\{onclick=y}\n\n`d`{onclick=y}\n";
    assert_eq!(write(&blocks), source);

    let title = json!([text("abcdefgh{=html}\n")]);
    let children = json!([paragraph(&[text("intro")])]);
    let div = json!({"type": "div", "title": title, "children": children});
    let written = write(&[div, paragraph(&[raw("abcdefgh")])]);
    assert_eq!(written, ":::\nintro\n:::\n\n`abcdefgh`{=html}\n");
}

fn classed(mut node: Value) -> Value {
    node["attrs"] = json!({"classes": ["x"]});
    node
}

/// A paragraph whose class is lost.
fn lost() -> Value {
    paragraph(&[classed(text("xyz"))])
}

fn div(title: &str, inlines: &[Value]) -> Value {
    json!({"type": "div", "title": [text(title)], "children": [paragraph(inlines)]})
}

#[test]
fn a_lost_title_is_told_from_another_one_with_the_same_letters() {
    let intro = [text("intro")];
    let blocks = [
        div("abcdefgh{=html}\n", &intro),
        paragraph(&[raw("abcdefgh")]),
        div("abcdefgh", &intro),
    ];
    let source = ":::\nintro\n:::\n\n`abcdefgh`{=html}\n\n::: \"abcdefgh\"\nintro\n:::\n";
    assert_eq!(write(&blocks), source);

    let image = json!({"type": "image", "src": "u", "alt": "b"});
    let blocks = [
        paragraph(&[text("![a](u)")]),
        div("t\nt", &[image, text("![c](u)")]),
    ];
    let source = "!\\[a](u)\n\n:::\n![b](u)!\\[c](u)\n:::\n";
    assert_eq!(write(&blocks), source);
}

#[test]
fn a_run_of_texts_goes_on_behind_a_node_that_shows_nothing() {
    let empty = block("emphasis", &json!([]));
    let split = paragraph(&[text("hey\n\n"), empty.clone(), text("{.x}\nyo")]);
    assert!(write(&[lost(), split]).contains("\\{.x}"));
    let split = paragraph(&[text("<b>\n\n{.x}\nyo")]);
    assert!(write(&[lost(), split]).contains("\\{.x}"));

    let first = paragraph(&[code("q"), raw("ab")]);
    let split = paragraph(&[code("a"), code("b"), text(""), empty, text("{=html}")]);
    assert!(write(&[first, split]).ends_with("`ab`\\{=html}\n"));
}

#[test]
fn an_attribute_stays_on_a_node_without_letters() {
    let twins = [classed(text("a")), text(" {.x} "), classed(code("!"))];
    assert!(write(&[paragraph(&twins)]).contains("`!`{.x}"));
    let spelled = [code("!"), code("?"), text("{.x}{.x}")];
    assert!(write(&[lost(), paragraph(&spelled)]).starts_with("xyz\n\n`!?`\\{.x}"));

    let node = json!({"type": "emphasis", "attrs": {"id": "i"}, "children": [text("b")]});
    let source = write(&[paragraph(&[text("\nabc"), node, text("{#i}")])]);
    assert!(source.contains("{/b/}{#i}"), "{source}");
}

#[test]
fn copied_and_flattened_slots_keep_their_meaning() {
    let fallback = json!([code("a"), code("b"), text("{.x}")]);
    let extension = json!({"type": "inline_extension", "name": "x.y", "version": "1",
        "props": {"k": "v"}, "children": [], "fallback": fallback});
    let source = write(&[lost(), paragraph(&[extension])]);
    assert_eq!(source, "xyz\n\n`ab`\\{.x}\n");

    let children = json!([{"type": "citation", "key": "a", "namespace": "citation"}]);
    let citation = json!({"type": "citation_group", "raw": "[link](u)", "children": children});
    let source = write(&[lost(), paragraph(&[citation])]);
    assert_eq!(source, "xyz\n\n[link](u)\n");
}

#[test]
fn equal_paragraphs_are_matched() {
    let twins = [
        with_onclick(text("click here now"), "y"),
        text(" click here "),
        code("no"),
        code("w"),
        text("{onclick=y}"),
    ];
    let mut blocks = vec![paragraph(&[with_onclick(text("gone"), "y")])];
    blocks.resize(10, paragraph(&twins));
    let twin = "\nclick here now click here `now`\\{onclick=y}\n";
    assert_eq!(write(&blocks), format!("gone\n{}", twin.repeat(9)));
}

fn extension(children: &[Value], fallback: &[Value]) -> Value {
    json!({"type": "inline_extension", "name": "x.y", "version": "1", "props": {"k": "v"}, "children": children,
        "fallback": fallback})
}

fn titled(title: &[Value]) -> Value {
    json!({"type": "div", "title": title, "children": [paragraph(&[text("!")])]})
}

#[test]
fn a_slot_without_a_report_is_not_lost() {
    let joined = titled(&[code("<"), code("b>"), text("{.x}")]);
    let source = "xyz\n\n::: \"`<b>`\\{.x}\"\n!\n:::\n";
    assert_eq!(write(&[lost(), joined]), source);

    let twins = [titled(&[text("b{.x}\n")]), titled(&[classed(code("b"))])];
    assert_eq!(write(&twins), ":::\n!\n:::\n\n::: \"`b`{.x}\"\n!\n:::\n");

    let inside = paragraph(&[text("hey\n\n{.x}\nyo")]);
    let caption = json!({"type": "caption", "children": [inside]});
    let quote =
        json!({"type": "block_quote", "children": [paragraph(&[text("i")])], "caption": caption});
    let written = write(&[lost(), quote]);
    assert!(written.contains("\\{.x}"), "{written}");
}

#[test]
fn joined_code_spans_keep_their_letters() {
    let joined = paragraph(&[code("<"), code("b>"), text("{.x}")]);
    let source = "xyz\n\n`<b>`\\{.x}\n\nb\n";
    assert_eq!(write(&[lost(), joined, paragraph(&[text("b")])]), source);

    let joined = paragraph(&[code("<"), code("ab"), text("{.x}")]);
    let kept = paragraph(&[classed(code("ab"))]);
    assert_eq!(write(&[joined, kept]), "`<ab`\\{.x}\n\n`ab`{.x}\n");

    let spelled = paragraph(&[code("a"), text("\n\n`<foo>`")]);
    assert_eq!(write(&[spelled]), "`a`\n\n\\`<foo>`\n");
}

#[test]
fn a_ruby_keeps_its_text() {
    let pair = json!({"type": "ruby_pair", "base": [text("a")], "annotation": [text("bc")]});
    let ruby = json!({"type": "ruby", "pairs": [pair]});
    let spelled = paragraph(&[ruby, code("a"), code("b"), text("{.x}")]);
    let source = "xyz\n\na(bc)`ab`\\{.x}\n\nc\n";
    assert_eq!(write(&[lost(), spelled, paragraph(&[text("c")])]), source);
}

#[test]
fn only_the_fallback_of_an_extension_counts() {
    let link = json!({"type": "link", "href": "u", "children": [text("Read more")]});
    let linked = extension(&[text("[Read more](u)")], &[link]);
    let source = "xyz\n\n[Read more](u)\n";
    assert_eq!(write(&[lost(), paragraph(&[linked])]), source);

    let kept = extension(&[text("abcdefgh{.x}")], &[classed(code("abcdefgh"))]);
    let source = "xyz\n\n`abcdefgh`{.x}\n";
    assert_eq!(write(&[lost(), paragraph(&[kept])]), source);

    let between = extension(&[], &[text("q")]);
    let texts = paragraph(&[text("a"), between, text("abcdefgh\n\n{.x}\nyo")]);
    let source = "xyz\n\naqabcdefgh\n\n\\{.x}\nyo\n";
    assert_eq!(write(&[lost(), texts]), source);
}

#[test]
fn a_class_behind_an_empty_code_span_is_text() {
    let twice = paragraph(&[code("a"), code("b"), text("{.x}{.x}")]);
    let empty = paragraph(&[classed(code(""))]);
    let source = "`ab`\\{.x}\\{.x}\n\n``{.x}\n";
    assert_eq!(write(&[twice, empty]), source);
}

#[test]
fn an_attribute_line_is_escaped_and_not_the_last_inline_node() {
    let inlines = [text("g\n\n{.x}\njk"), code("l"), classed(code("n"))];
    let source = "g\n\n\\{.x}\njk`ln`{.x}\n";
    assert_eq!(write(&[paragraph(&inlines)]), source);
}

fn quote(caption: &[Value], short: &[Value]) -> Value {
    let mut caption = json!({"type": "caption", "children": caption});
    if !short.is_empty() {
        caption["short"] = json!(short);
    }
    json!({"type": "block_quote", "children": [paragraph(&[text("i")])], "caption": caption})
}

#[test]
fn a_caption_in_a_cell_or_a_caption_is_written_as_text() {
    let inner = quote(&[paragraph(&[code("a"), code("b"), text("{.x}")])], &[]);
    let source = "xyz\n\n> i\n^ i `ab`\\{.x}\n";
    assert_eq!(
        write(&[lost(), quote(std::slice::from_ref(&inner), &[])]),
        source
    );

    let image = json!({"type": "image", "src": "u", "alt": "a"});
    let images = paragraph(&[image, text("![a](u)")]);
    let div = json!({"type": "div", "title": [text("a")], "children": [images]});
    let source = "> i\n^ a ![a](u)!\\[a](u)\n";
    assert_eq!(write(&[quote(&[div], &[])]), source);

    let cell = json!({"type": "table_cell", "header": false, "children": [inner]});
    let row = json!({"type": "table_row", "children": [cell]});
    let body = json!({"type": "table_body", "children": [row]});
    let table = json!({"type": "table", "columns": [], "children": [body]});
    let source = "xyz\n\n| i `ab`\\{.x} |\n";
    assert_eq!(write(&[lost(), table]), source);
}

#[test]
fn a_block_keeps_its_class_behind_a_lost_text() {
    let q = classed(paragraph(&[text("q")]));
    let short = quote(&[paragraph(&[text("i")])], &[text("{.x}")]);
    assert_eq!(write(&[short, q.clone()]), "> i\n^ i\n\n{.x}\nq\n");

    let raw = classed(json!({"type": "raw_inline", "format": "html", "value": ""}));
    let source = "``{=html}\n\n{.x}\nq\n";
    assert_eq!(write(&[paragraph(&[raw]), q.clone()]), source);

    let joined = paragraph(&[code("a"), classed(code(""))]);
    let source = "`a`{.x}\n\n{.x}\nq\n";
    assert_eq!(write(&[joined, q.clone()]), source);

    let block = classed(json!({"type": "code_block", "value": ""}));
    assert_eq!(write(&[quote(&[block], &[]), q]), "> i\n\n{.x}\nq\n");
}
