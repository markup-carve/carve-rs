//! C2-W-117: a name that a copied source gives does not hide the loss of an equal one of the tree (carve#8974).
use crate::tree_losses::{FIELD, NODE, block, check, text};
use serde_json::{Value, json};

fn paragraph(inlines: &[Value]) -> Value {
    block("paragraph", &json!(inlines))
}

fn mention() -> Value {
    json!({"type": "mention", "kind": "user", "target": "bob"})
}

fn tag() -> Value {
    json!({"type": "tag", "name": "t"})
}

/// A citation group that does not read back as one.
fn citation(raw: &str) -> Value {
    let citation = json!({"type": "citation", "key": "k", "namespace": "citation"});
    json!({"type": "citation_group", "raw": raw, "children": [citation]})
}

fn sourced(body: &str) -> Value {
    json!({"type": "inline_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": [text("q")], "source": {"form": "inline", "name": "wiki", "body": body}})
}

/// The parse takes the letters of most of the second paragraphs out of the text.
#[test]
fn a_name_in_a_copied_source_does_not_hide_a_lost_one() {
    let lost = (NODE, "/0/2");
    for (copied, name, written, losses) in [
        (
            citation("[@bob]"),
            mention(),
            "[@bob] x@bob",
            vec![(NODE, "/0/0"), lost],
        ),
        (
            citation("[@k #t]"),
            tag(),
            "[@k #t] x#t",
            vec![(NODE, "/0/0"), lost],
        ),
        (sourced("@bob"), mention(), ":wiki[@bob] x@bob", vec![lost]),
    ] {
        for (behind, place) in [
            ("[z]: q", "/1/0/0"),
            ("1. q", "/1/0/0"),
            ("[^1]: q", "/1/0/0"),
            ("q", "/1/0"),
        ] {
            let blocks = [
                paragraph(&[copied.clone(), text(" x"), name.clone()]),
                paragraph(&[citation(behind)]),
            ];
            let losses = [losses.clone(), vec![(NODE, place)]].concat();
            check(&blocks, &format!("{written}\n\n{behind}\n"), &losses)
                .expect("the tree is written");
        }
    }
}

/// Each name of the tree that stands is found, though one of a copied source stands beside it.
#[test]
fn a_name_beside_a_copied_one_is_not_reported() {
    let blocks = [
        paragraph(&[
            citation("[@bob]"),
            text(" "),
            mention(),
            text(" x"),
            mention(),
        ]),
        paragraph(&[citation("[z]: q")]),
        paragraph(&[mention()]),
    ];
    let losses = [(NODE, "/0/0"), (NODE, "/0/4"), (NODE, "/1/0/0")];
    check(&blocks, "[@bob] @bob x@bob\n\n[z]: q\n\n@bob\n", &losses).expect("the tree is written");
}

/// The writer leaves the `@bob` of the third text without its backslash.
#[test]
fn a_name_in_a_text_does_not_hide_a_lost_one() {
    let blocks = [paragraph(&[
        citation("a. q"),
        text(" b "),
        text("a @bob b"),
        mention(),
        text("a @bob b"),
    ])];
    let losses = [(NODE, "/0/0/0"), (NODE, "/0/3")];
    check(&blocks, "a. q b a @bob b@boba \\@bob b\n", &losses).expect("the tree is written");
}

/// What the writer leaves out or spells in another way is not found at a name that stands.
#[test]
fn a_name_that_stands_is_not_taken_for_one_of_another_node() {
    let title =
        json!({"type": "div", "title": [text("@bob\n")], "children": [paragraph(&[mention()])]});
    let mut span = block("span", &json!([text("q")]));
    span["attrs"] = json!({"classes": ["@bob"]});
    let raw = json!({"type": "raw_inline", "value": "<x>", "format": "html"});
    let html = json!({"type": "tag", "name": "html"});
    let gone = || paragraph(&[citation("[^1]: q")]);
    for (blocks, source, losses) in [
        (
            vec![title, gone()],
            ":::\n@bob\n:::\n\n[^1]: q\n",
            vec![
                (FIELD, "/0/title"),
                (FIELD, "/0/title/0/value"),
                (NODE, "/1/0/0"),
            ],
        ),
        (
            vec![paragraph(&[span, text(" "), mention(), text("@")]), gone()],
            "[q]{class=\"@bob\"} @bob@\n\n[^1]: q\n",
            vec![(NODE, "/1/0/0")],
        ),
        (
            vec![paragraph(&[raw, text(" "), html, text(" # ")]), gone()],
            "`<x>`{=html} #html #\n\n[^1]: q\n",
            vec![(NODE, "/1/0/0")],
        ),
        (
            vec![
                paragraph(&[citation("@bob"), mention()]),
                gone(),
                paragraph(&[mention()]),
                paragraph(&[citation("1. q")]),
            ],
            "@bob@bob\n\n[^1]: q\n\n@bob\n\n1. q\n",
            vec![
                (NODE, "/0/0"),
                (NODE, "/0/1"),
                (NODE, "/1/0/0"),
                (NODE, "/3/0/0"),
            ],
        ),
    ] {
        check(&blocks, source, &losses).expect("the tree is written");
    }
}

/// The attributes of a node in a title stand there as text.
#[test]
fn a_name_in_an_attribute_does_not_hide_a_lost_one() {
    let mut strong = block("strong", &json!([text("q")]));
    strong["attrs"] = json!({"classes": ["@bob"]});
    let mut div = json!({"type": "div", "title": [strong], "children": []});
    div["attrs"] = json!({"classes": ["note"]});
    let mut second = mention();
    second["attrs"] = json!({"id": "bob"});
    check(
        &[paragraph(&[mention(), second]), div],
        "@bob@bob\n\n{.note}\n::: \"*q*{class=\\\"@bob\\\"}\"\n\n:::\n",
        &[
            (NODE, "/0/1"),
            (FIELD, "/0/1/attrs"),
            (FIELD, "/1/title/0/attrs"),
        ],
    )
    .expect("the tree is written");
}

/// The class, the marker and the note key have the letters of the name behind them.
#[test]
fn a_name_behind_equal_letters_is_told_apart() {
    let named = |name: &str| json!({"type": "mention", "kind": "user", "target": name});
    let with_class = |name: &str, inlines: &[Value]| {
        let mut paragraph = paragraph(inlines);
        paragraph["attrs"] = json!({"classes": [name]});
        paragraph
    };
    let gone = || paragraph(&[citation("[^1]: q")]);
    for (blocks, source, losses) in [
        (
            vec![with_class("bob", &[mention(), text(" @bob")]), gone()],
            "{.bob}\n@bob \\@bob\n\n[^1]: q\n",
            vec![(NODE, "/1/0/0")],
        ),
        (
            vec![
                paragraph(&[citation("[^a]: @a")]),
                with_class("ab", &[named("ab"), named("a")]),
            ],
            "[^a]: @a\n\n{.ab}\n@ab@a\n",
            vec![(NODE, "/0/0/0"), (NODE, "/1/1")],
        ),
        (
            vec![
                with_class("bob", &[citation("[@bob]"), text(" x"), mention()]),
                gone(),
            ],
            "{.bob}\n[@bob] x@bob\n\n[^1]: q\n",
            vec![(NODE, "/0/0"), (NODE, "/0/2"), (NODE, "/1/0/0")],
        ),
        (
            vec![
                paragraph(&[citation("[@_a]"), text(" x"), named("_a")]),
                gone(),
            ],
            "[@_a] x@_a\n\n[^1]: q\n",
            vec![(NODE, "/0/0"), (NODE, "/0/2"), (NODE, "/1/0/0")],
        ),
    ] {
        check(&blocks, source, &losses).expect("the tree is written");
    }
}

/// The source has no attribute of an empty paragraph, and in front of a name it can hold the key, the target and the value
/// of blocks.
#[test]
fn an_equal_name_in_a_block_field_or_a_lost_attribute_is_told_apart() {
    let mut empty = paragraph(&[]);
    empty["attrs"] = json!({"id": "t"});
    let definition = json!({"type": "link_reference_definition", "namespace": "link", "key": "k",
        "href": "/@bob"});
    let link = json!({"type": "link", "href": "/@bob", "children": [mention()]});
    let front = json!({"type": "frontmatter", "format": "yaml", "value": "author: \"@bob\"\n"});
    let note = json!({"type": "footnote", "key": "bob", "namespace": "footnote",
        "children": [paragraph(&[mention(), text("@")])]});
    let gone = || paragraph(&[citation("1. q")]);
    for (blocks, source, losses) in [
        (vec![empty, paragraph(&[tag()])], "#t\n", vec![(NODE, "/0")]),
        (
            vec![gone(), definition, paragraph(std::slice::from_ref(&link))],
            "1. q\n\n[k]: /@bob\n\n[@bob](/@bob)\n",
            vec![(NODE, "/0/0/0")],
        ),
        (
            vec![front, paragraph(&[link]), gone()],
            "---\nauthor: \"@bob\"\n---\n\n[@bob](/@bob)\n\n1. q\n",
            vec![(NODE, "/2/0/0")],
        ),
        (
            vec![gone(), note],
            "1. q\n\n[^bob]: @bob@\n",
            vec![(NODE, "/0/0/0")],
        ),
    ] {
        check(&blocks, source, &losses).expect("the tree is written");
    }
}

/// The value of a raw block, a code block and a cell stands behind parts that the tree holds in another order or lacks.
#[test]
fn an_equal_name_in_the_value_of_a_block_does_not_stand_for_a_standing_one() {
    let raw = json!({"type": "raw_block", "format": "latex", "value": "x @bob\n"});
    let code = json!({"type": "code_block", "value": "@bob\n", "lang": "bob",
        "attrs": {"classes": ["x"]}});
    let with_syntax = json!({"type": "code_block", "value": "@bob\n", "syntax": "@bob",
        "attrs": {"classes": ["x"]}});
    let standing = || paragraph(&[mention(), text("@")]);
    let gone = || paragraph(&[citation("[^1]: q")]);
    for (block, source, mut losses) in [
        (raw, "```=latex\nx @bob\n```", vec![]),
        (code, "{.x :bob}\n```\n@bob\n```", vec![]),
        (
            with_syntax,
            "{.x}\n```\n@bob\n```",
            vec![(FIELD, "/0/syntax")],
        ),
    ] {
        losses.push((NODE, "/2/0/0"));
        let source = format!("{source}\n\n@bob@\n\n[^1]: q\n");
        check(&[block, standing(), gone()], &source, &losses).expect("the tree is written");
    }
}

/// The key ends at its bracket, so the source has no note, and the rest of the key reads as a name.
#[test]
fn a_name_in_a_broken_key_does_not_hide_a_lost_one() {
    let note = json!({"type": "footnote", "key": "] @bob", "namespace": "footnote",
        "children": [paragraph(&[json!({"type": "tag", "name": "bob"}), mention()])]});
    check(
        &[note],
        "[^] @bob]: #bob@bob\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/1")],
    )
    .expect("the tree is written");
}

/// The source holds `@bob` as often as the tree gives it, but one more in the lost extension and one less with the letter
/// behind it.
#[test]
fn a_longer_name_does_not_stand_for_a_lost_one() {
    let quoted = [
        paragraph(&[text("é "), mention(), text("a\n\nb")]),
        paragraph(&[sourced("x @bob")]),
    ];
    check(
        &[
            paragraph(&[text("y"), mention(), mention()]),
            block("block_quote", &json!(quoted)),
        ],
        "y@bob@bob\n\n> é @boba\n>\n> b\n>\n> :wiki[x @bob]\n",
        &[
            (NODE, "/0/1"),
            (NODE, "/0/2"),
            (FIELD, "/1/0/1/target"),
            (FIELD, "/1/0/2/value"),
            (NODE, "/1/1/0"),
        ],
    )
    .expect("the tree is written");
}

/// The writer leaves out the content of a citation definition, a comment and the attributes of an empty paragraph or a
/// section, so what they hold gives no name of the source.
#[test]
fn an_equal_name_that_the_source_lacks_does_not_stand_for_a_standing_one() {
    let code = |value: &str| json!({"type": "code", "value": value});
    let definition = json!({"type": "citation_definition", "namespace": "citation", "key": "k",
        "children": [text("Release notes, tag "), code("#t")]});
    let mut empty = paragraph(&[]);
    empty["attrs"] = json!({"id": "t"});
    let comment = json!({"type": "comment", "form": "block", "value": " @bob"});
    let line = |inline: Value| json!({"type": "line", "children": [inline]});
    let lines = json!({"type": "line_block", "children": [line(comment), line(mention())]});
    for (blocks, source, losses) in [
        (
            vec![definition, paragraph(&[tag()])],
            "#t\n",
            vec![(NODE, "/0/0"), (NODE, "/0/1")],
        ),
        (
            vec![empty, paragraph(&[code("#t"), text(" "), tag()])],
            "`#t` #t\n",
            vec![(NODE, "/0")],
        ),
        (vec![lines], "::: |\n\n@bob\n:::\n", vec![(NODE, "/0/0/0")]),
    ] {
        check(&blocks, source, &losses).expect("the tree is written");
    }
}

/// The label of a group stands in front of its content and behind its title.
#[test]
fn a_name_in_a_group_label_does_not_stand_for_a_standing_one() {
    let title = json!([{"type": "code", "value": "a@bob.de"}]);
    let titled = json!({"type": "div", "groupLabel": "@bob", "title": title, "children": []});
    check(
        &[
            paragraph(&[citation("1. q")]),
            titled,
            paragraph(&[mention(), mention()]),
        ],
        "1. q\n\n::: \"`a@bob.de`\" [@bob]\n\n:::\n\n@bob@bob\n",
        &[(NODE, "/0/0/0"), (NODE, "/2/1")],
    )
    .expect("the tree is written");
    let label = json!({"type": "admonition", "kind": "tip", "groupLabel": "@bob", "title": [mention()],
        "children": []});
    check(
        &[label, paragraph(&[citation("1. q")])],
        "::: tip \"@bob\" [@bob]\n\n:::\n\n1. q\n",
        &[(NODE, "/1/0/0")],
    )
    .expect("the tree is written");
    let group = json!({"type": "div", "groupLabel": "@bob",
        "children": [paragraph(&[mention(), text("@")])]});
    check(
        &[group, paragraph(&[citation("[^1]: q")])],
        "::: [@bob]\n@bob@\n:::\n\n[^1]: q\n",
        &[(NODE, "/1/0/0")],
    )
    .expect("the tree is written");
}

/// A block extension keeps its title with its source, and only a comment that is a block has attributes.
#[test]
fn a_name_in_a_copied_title_or_beside_a_comment_does_not_stand_for_a_standing_one() {
    let extension = json!({"type": "block_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": [], "source": {"form": "fence", "name": "wiki", "body": "#t\n",
        "title": "#t @bob"}});
    let mut tagged = paragraph(&[tag()]);
    tagged["attrs"] = json!({"id": "t", "classes": ["t", "#t"]});
    let comment = json!({"type": "comment", "form": "block", "value": "#t", "attrs": {"id": "t"}});
    for (blocks, source, losses) in [
        (
            vec![
                extension,
                paragraph(&[mention()]),
                paragraph(&[tag(), mention()]),
            ],
            "```wiki \"#t @bob\"\n#t\n```\n\n@bob\n\n#t@bob\n",
            vec![(NODE, "/2/1")],
        ),
        (
            vec![paragraph(&[citation("[z]: q")]), tagged, comment],
            "[z]: q\n\n{#t .t class=\"#t\"}\n#t\n\n{#t}\n%%%\n#t\n%%%\n",
            vec![(NODE, "/0/0/0")],
        ),
    ] {
        check(&blocks, source, &losses).expect("the tree is written");
    }
}

/// The source lacks the first `@bob`, so the letters alone take the second one for it and the last one for the second.
#[test]
fn a_standing_name_between_a_lost_and_another_equal_one_is_not_reported() {
    let definition = |content: Value| {
        json!({"type": "citation_definition", "namespace": "citation", "key": "k",
            "children": [content]})
    };
    let code = json!({"type": "code_block", "value": "@bob\n"});
    let titled = json!({"type": "code_block", "value": "x\n", "title": [text("@bob")]});
    let label = json!({"type": "div", "groupLabel": "@bob", "children": []});
    let gone = paragraph(&[citation("[^1]: q")]);
    for (blocks, source, losses) in [
        (
            vec![definition(text("@bob")), paragraph(&[mention()]), code],
            "@bob\n\n```\n@bob\n```\n",
            vec![(NODE, "/0/0")],
        ),
        (
            vec![
                titled,
                paragraph(&[mention(), mention()]),
                definition(text("@bob")),
            ],
            "``` \"@bob\"\nx\n```\n\n@bob@bob\n",
            vec![(NODE, "/1/1"), (NODE, "/2/0")],
        ),
        (
            vec![
                paragraph(&[mention(), mention()]),
                paragraph(&[mention(), text("-")]),
                label,
                gone,
            ],
            "@bob@bob\n\n@bob-\n\n::: [@bob]\n\n:::\n\n[^1]: q\n",
            vec![(NODE, "/0/1"), (NODE, "/3/0/0")],
        ),
        (
            vec![
                paragraph(&[text("x"), mention()]),
                definition(mention()),
                paragraph(&[text("by "), mention(), text(".")]),
            ],
            "x@bob\n\nby @bob.\n",
            vec![(NODE, "/0/1"), (NODE, "/1/0")],
        ),
    ] {
        check(&blocks, source, &losses).expect("the tree is written");
    }
}

/// The source lacks an equal name of a comment or a definition beside the ones that an include, a citation and an extension
/// give.
#[test]
fn a_standing_name_beside_a_copied_and_a_lost_one_is_not_reported() {
    let definition = |content: Value| {
        json!({"type": "citation_definition", "namespace": "citation", "key": "k",
            "children": [content]})
    };
    let line = |inline: Value| json!({"type": "line", "children": [inline]});
    let comment = json!({"type": "comment", "form": "block", "value": " @bob"});
    let lines = json!({"type": "line_block", "children": [line(comment), line(mention())]});
    let include = json!({"type": "include", "path": "a.crv", "section": "t"});
    let extension = json!({"type": "block_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": [], "source": {"form": "div", "name": "wiki", "title": "#t", "body": "#t\n"}});
    let code = json!({"type": "code", "value": "#t"});
    for (blocks, source, losses) in [
        (
            vec![include, paragraph(&[tag()]), definition(code)],
            "{{ a.crv #t }}\n\n#t\n",
            vec![(NODE, "/2/0")],
        ),
        (
            vec![lines, paragraph(&[citation("[@k @bob]")])],
            "::: |\n\n@bob\n:::\n\n[@k @bob]\n",
            vec![(NODE, "/0/0/0"), (NODE, "/1/0")],
        ),
        (
            vec![extension, paragraph(&[tag()]), definition(tag())],
            "::: wiki \"#t\"\n#t\n:::\n\n#t\n",
            vec![(NODE, "/2/0")],
        ),
    ] {
        check(&blocks, source, &losses).expect("the tree is written");
    }
}

/// The definition holds an equal name, and nothing else gives one.
#[test]
fn a_standing_name_behind_a_lost_one_is_not_reported() {
    let definition = json!({"type": "citation_definition", "namespace": "citation", "key": "k",
        "children": [text("x"), mention()]});
    let comment = json!({"type": "comment", "form": "block", "value": " #t"});
    let lines = json!({"type": "line_block",
        "children": [{"type": "line", "children": [comment]}]});
    let critic = json!({"type": "critic_comment", "value": "ask #t"});
    for (blocks, source, losses) in [
        (
            vec![definition.clone(), paragraph(&[mention()])],
            "@bob\n",
            vec![(NODE, "/0/0"), (NODE, "/0/1")],
        ),
        (
            vec![
                paragraph(&[citation("[^1]: q")]),
                definition,
                paragraph(&[mention()]),
            ],
            "[^1]: q\n\n@bob\n",
            vec![(NODE, "/0/0/0"), (NODE, "/1/0"), (NODE, "/1/1")],
        ),
        (
            vec![lines, paragraph(&[tag(), critic])],
            "::: |\n\n:::\n\n#t{#ask #t#}\n",
            vec![(NODE, "/0/0/0")],
        ),
    ] {
        check(&blocks, source, &losses).expect("the tree is written");
    }
}

/// The writer leaves out the comment and the paragraph without content, and the label gives an equal name.
#[test]
fn a_standing_name_between_two_that_are_left_out_is_not_reported() {
    let line = |inline: Value| json!({"type": "line", "children": [inline]});
    let comment = json!({"type": "comment", "form": "block", "value": " @bob"});
    let lines = json!({"type": "line_block", "children": [line(comment), line(mention())]});
    let empty = json!({"type": "paragraph", "children": [], "attrs": {"id": "bob"}});
    let label = json!({"type": "div", "groupLabel": "@bob", "children": []});
    let losses = [(NODE, "/0/0/0"), (NODE, "/1")];
    let source = "::: |\n\n@bob\n:::\n\n::: [@bob]\n\n:::\n";
    check(&[lines, empty, label], source, &losses).expect("the tree is written");
}

/// The label of a code block stands in front of its content, and the escaped hyphen does not make the mention longer.
#[test]
fn a_standing_name_behind_the_label_of_a_code_block_is_not_reported() {
    let empty = json!({"type": "paragraph", "children": [], "attrs": {"id": "x"}});
    let labeled =
        json!({"type": "code_block", "value": "x\n", "syntax": "js", "groupLabel": "@bob"});
    let code = json!({"type": "code", "value": "@bob"});
    for behind in ["-x", "_x"] {
        let blocks = [
            empty.clone(),
            labeled.clone(),
            paragraph(&[mention(), text(behind)]),
            paragraph(std::slice::from_ref(&code)),
        ];
        let source = format!("```js [@bob]\nx\n```\n\n@bob\\{behind}\n\n`@bob`\n");
        check(&blocks, &source, &[(NODE, "/0")]).expect("the tree is written");
    }
}

/// The comment behind the list is reported, but its text stands in the source.
#[test]
fn a_standing_name_behind_a_reported_comment_is_not_reported() {
    let list = json!({"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "tight",
        "children": [{"type": "list_item", "children": [paragraph(&[text("one")])]}]});
    let comment = json!({"type": "comment", "form": "line", "value": "todo @bob"});
    let code = json!({"type": "code", "value": "@bob"});
    let definition = json!({"type": "citation_definition", "namespace": "citation", "key": "k",
        "children": [mention()]});
    let blocks = [
        list,
        comment,
        paragraph(&[mention(), text(" "), code]),
        definition,
    ];
    let source = "- one\n\n%% todo @bob\n\n@bob `@bob`\n";
    check(&blocks, source, &[(NODE, "/1"), (NODE, "/3/0")]).expect("the tree is written");
}

/// The source holds the attributes of a row behind its cells, and the comment behind a code block in front of its caption.
#[test]
fn a_standing_name_that_the_source_holds_in_another_order_is_not_reported() {
    let cell = json!({"type": "table_cell", "header": false,
        "children": [{"type": "cell_paragraph", "children": [tag()]}]});
    let table = json!({"type": "table", "columns": [{"type": "table_column"}],
        "children": [{"type": "table_body",
            "children": [{"type": "table_row", "attrs": {"id": "t"}, "children": [cell]}]}]});
    let link = json!({"type": "link", "href": "#t", "children": [text("t")]});
    let empty = json!({"type": "heading", "level": 2, "attrs": {"id": "intro"}, "children": []});
    let captioned = json!({"type": "code_block", "value": "x\n", "syntax": "js",
        "caption": {"type": "caption", "children": [paragraph(&[text("by "), mention()])]}});
    let comment = json!({"type": "comment", "form": "line", "value": "ask @bob"});
    let caption = json!({"type": "caption", "children": [paragraph(&[text("Two")])]});
    let group =
        json!({"type": "figure_group", "children": [captioned, comment], "caption": caption});
    let place = paragraph(&[text("x")]);
    for (blocks, source) in [
        (
            vec![group, place, empty.clone()],
            "::: figure\n```js\nx\n```\n^ by @bob\n:::\n%% ask @bob\n^ Two\n\nx\n",
        ),
        (
            vec![paragraph(&[link]), table, empty.clone()],
            "[t](#t)\n\n| #t |{#t}\n",
        ),
        (
            vec![captioned, comment, empty],
            "```js\nx\n```\n%% ask @bob\n^ by @bob\n",
        ),
    ] {
        check(&blocks, source, &[(NODE, "/2")]).expect("the tree is written");
    }
}

/// The source holds what stands behind the hard break of a cell in a row of its own, behind the other cells.
#[test]
fn a_standing_name_beside_a_cell_with_a_hard_break_is_not_reported() {
    let cell = |content: &[Value]| {
        json!({"type": "table_cell", "header": false,
            "children": [{"type": "cell_paragraph", "children": content}]})
    };
    let table = |cells: [Value; 2]| {
        json!({"type": "table", "columns": [{"type": "table_column"}, {"type": "table_column"}],
            "children": [{"type": "table_body",
                "children": [{"type": "table_row", "children": cells}]}]})
    };
    let hard = json!({"type": "hard_break"});
    let code = json!({"type": "code", "value": "cc @bob"});
    let definition = json!({"type": "citation_definition", "namespace": "citation", "key": "k",
        "children": [text("Doe")]});
    for (cells, source) in [
        (
            [cell(&[text("run"), hard.clone(), code]), cell(&[mention()])],
            "| run\\ | @bob |\n+ `cc @bob` | |\n",
        ),
        (
            [
                cell(&[text("run"), hard.clone(), mention()]),
                cell(&[text("@bob")]),
            ],
            "| run\\ | \\@bob |\n+ @bob | |\n",
        ),
    ] {
        let blocks = [definition.clone(), table(cells)];
        check(&blocks, source, &[(NODE, "/0/0")]).expect("the tree is written");
    }
    // The second name of the cell is the lost one.
    let definition = json!({"type": "citation_definition", "namespace": "citation", "key": "k",
        "children": [text("x"), mention()]});
    let cells = [cell(&[hard, mention(), mention()]), cell(&[mention()])];
    let losses = [(NODE, "/0/0"), (NODE, "/0/1"), (NODE, "/1/0/0/0/0/2")];
    let source = "| \\ | @bob |\n+ @bob@bob | |\n";
    check(&[definition, table(cells)], source, &losses).expect("the tree is written");
}

/// The writer puts the attributes of a row behind its first line, and splits a link that holds a hard break.
#[test]
fn a_standing_name_behind_a_hard_break_in_a_row_with_attributes_is_not_reported() {
    let link = |content: &[Value]| json!({"type": "link", "href": "/@bob", "children": content});
    let row = |content: Value| {
        json!({"type": "table_row", "children": [{"type": "table_cell", "header": false,
            "children": [{"type": "cell_paragraph", "children": content}]}]})
    };
    let table = |rows: &[Value]| {
        json!({"type": "table", "columns": [{"type": "table_column"}],
            "children": [{"type": "table_body", "children": rows}]})
    };
    let hard = json!({"type": "hard_break"});
    let definition = json!({"type": "citation_definition", "namespace": "citation", "key": "k",
        "children": [text("Doe")]});
    let mut attributed = row(json!([text("Fix"), hard, link(&[mention()])]));
    attributed["attrs"] = json!({"keyValues": [["by", "@bob"]]});
    let split = row(json!([link(&[mention(), hard, text("@bob")])]));
    let mut captioned = table(&[split, row(json!([mention()]))]);
    captioned["caption"] = json!({"type": "caption", "children": [paragraph(&[text("@bob")])]});
    for (blocks, source, lost) in [
        (
            vec![table(&[attributed]), definition],
            "| Fix\\ |{by=@bob}\n+ [@bob](/@bob) |\n",
            "/1/0",
        ),
        (
            vec![captioned],
            "| [@bob](/@bob)\\ |\n+ [\\@bob](/@bob) |\n| @bob |\n^ \\@bob\n",
            "/0/0/0/0/0/0",
        ),
    ] {
        check(&blocks, source, &[(NODE, lost)]).expect("the tree is written");
    }
}

/// An option of an include and an invalid part of it have the sign of a mention.
#[test]
fn a_standing_name_behind_the_options_of_an_include_is_not_reported() {
    let empty = json!({"type": "heading", "level": 2, "attrs": {"id": "intro"}, "children": []});
    for (field, value, name) in [
        ("options", json!({"code": true}), "code"),
        ("options", json!({"lines": "2-3"}), "lines"),
        ("invalid", json!(["@nope"]), "nope"),
    ] {
        let mut include = json!({"type": "include", "path": "a.crv"});
        include[field] = value;
        let mention = json!({"type": "mention", "kind": "user", "target": name});
        let blocks = [
            include,
            paragraph(&[mention, text(&format!(" @{name}"))]),
            empty.clone(),
        ];
        let lines = if name == "lines" { ":2-3" } else { "" };
        let source = format!("{{{{ a.crv @{name}{lines} }}}}\n\n@{name} \\@{name}\n");
        check(&blocks, &source, &[(NODE, "/2")]).expect("the tree is written");
    }
}

/// The comments behind a captioned code block stand in front of its caption, whose names keep their order.
#[test]
fn a_standing_name_in_a_caption_behind_moved_comments_is_not_reported() {
    let empty = json!({"type": "heading", "level": 2, "attrs": {"id": "intro"}, "children": []});
    let captioned = json!({"type": "code_block", "value": "x\n", "syntax": "js",
        "caption": {"type": "caption", "children": [paragraph(&[mention(), mention()])]}});
    let comment = json!({"type": "comment", "form": "line", "value": "@bob"});
    let losses = [(NODE, "/0/caption/0/1"), (NODE, "/3")];
    let blocks = [captioned, comment.clone(), comment, empty];
    let source = "```js\nx\n```\n%% @bob\n%% @bob\n^ @bob@bob\n";
    check(&blocks, source, &losses).expect("the tree is written");
}

/// The comments at the end of a figure group with a caption stand behind the group.
#[test]
fn a_standing_name_in_a_caption_in_front_of_the_comments_of_a_group_is_not_reported() {
    let empty = json!({"type": "heading", "level": 2, "attrs": {"id": "intro"}, "children": []});
    let caption = |content: &[Value]| json!({"type": "caption", "children": [paragraph(content)]});
    let captioned = json!({"type": "code_block", "value": "x\n", "syntax": "js",
        "caption": caption(&[text("@bob x "), mention()])});
    let comment = json!({"type": "comment", "form": "line", "value": "@bob"});
    let blocks = |children: &[Value]| {
        let group = json!({"type": "figure_group", "children": children,
            "caption": caption(&[text("Two")])});
        [group, empty.clone()]
    };
    let code = "```js\nx\n```\n";
    let source = format!("::: figure\n{code}^ \\@bob x @bob\n:::\n%% @bob\n^ Two\n");
    let group = blocks(&[captioned.clone(), comment.clone()]);
    check(&group, &source, &[(NODE, "/1")]).expect("the tree is written");
    // The ones between two blocks move in front of the caption.
    let source = format!("::: figure\n{code}%% @bob\n^ \\@bob x @bob\n\nq\n:::\n^ Two\n");
    let group = blocks(&[captioned, comment, paragraph(&[text("q")])]);
    check(&group, &source, &[(NODE, "/1")]).expect("the tree is written");
}

/// The writer leaves out a title that the opener of a code block cannot hold.
#[test]
fn a_name_in_a_title_that_is_left_out_does_not_stand_for_a_standing_one() {
    for title in ["@bob\n", "@bob`"] {
        let block = json!({"type": "code_block", "syntax": "bad space", "value": "\n",
            "title": [text(title)]});
        let code = json!({"type": "code", "value": "ob"});
        let blocks = [block, paragraph(&[text("@b"), code, text(" "), mention()])];
        let losses = [(FIELD, "/0/syntax"), (FIELD, "/0/title")];
        check(&blocks, "```\n\n```\n\n\\@b`ob` @bob\n", &losses).expect("the tree is written");
    }
}

/// An extension that is written from its source has the caption of its fallback behind it.
#[test]
fn a_standing_name_behind_the_caption_of_a_copied_fence_is_not_reported() {
    let empty = json!({"type": "heading", "level": 2, "attrs": {"id": "intro"}, "children": []});
    for (inlines, spelled) in [
        (vec![text("@bob")], "\\@bob"),
        (vec![mention()], "@bob"),
        (vec![mention(), text(" @bob")], "@bob \\@bob"),
    ] {
        let code = json!({"type": "code_block", "value": "x\n", "syntax": "mermaid",
            "caption": {"type": "caption", "children": [paragraph(&inlines)]}});
        let extension = json!({"type": "block_extension", "name": "x.y", "version": "1",
            "children": [], "fallback": [code],
            "source": {"form": "fence", "name": "mermaid", "body": "x\n"}});
        let comment = json!({"type": "comment", "form": "line", "value": "@bob"});
        let place = paragraph(&[mention(), text(" @bob")]);
        let blocks = [extension.clone(), place.clone(), empty.clone()];
        let source = format!("```mermaid\nx\n```\n^ {spelled}\n\n@bob \\@bob\n");
        check(&blocks, &source, &[(NODE, "/2")]).expect("the tree is written");
        let blocks = [extension, comment, place, empty.clone()];
        let source = format!("```mermaid\nx\n```\n^ {spelled}\n\n%% @bob\n\n@bob \\@bob\n");
        check(&blocks, &source, &[(NODE, "/3")]).expect("the tree is written");
    }
}

/// The writer reports an extension whose source and fallback differ, and writes its source.
#[test]
fn a_standing_name_behind_an_extension_with_another_fallback_is_not_reported() {
    let code = json!({"type": "code_block", "value": "x\n", "syntax": "js",
        "caption": {"type": "caption", "children": [paragraph(&[mention(), mention()])]}});
    let extension = json!({"type": "block_extension", "name": "x.y", "version": "1",
        "children": [], "fallback": [code],
        "source": {"form": "fence", "name": "mermaid", "body": "@bob\n"}});
    let blocks = [extension, paragraph(&[mention(), text("@bob x ")])];
    let losses = [(NODE, "/0"), (NODE, "/0/fallback/0/caption/0/1")];
    let source = "```mermaid\n@bob\n```\n^ @bob@bob\n\n@bob@bob x\n";
    check(&blocks, source, &losses).expect("the tree is written");
}

/// The title, the label or the attributes of such an extension can hold the name too.
#[test]
fn a_standing_name_in_front_of_a_lost_extension_is_not_reported() {
    let empty = json!({"type": "heading", "level": 2, "attrs": {"id": "intro"}, "children": []});
    let code = json!({"type": "code_block", "value": "x\n", "syntax": "mermaid",
        "caption": {"type": "caption", "children": [paragraph(&[mention(), mention()])]}});
    for (pointer, value, opener) in [
        ("/source/title", json!("t @bob"), "```mermaid \"t @bob\""),
        ("/source/groupLabel", json!("@bob"), "```mermaid [@bob]"),
        (
            "/attrs/keyValues",
            json!([["t", "@bob"]]),
            "{t=@bob}\n```mermaid",
        ),
    ] {
        let mut extension = json!({"type": "block_extension", "name": "x.y", "version": "1",
            "children": [], "fallback": [code],
            "source": {"form": "fence", "name": "mermaid", "body": "x\n"}});
        let mut steps = pointer.split('/').skip(1);
        let (field, name) = (steps.next().unwrap(), steps.next().unwrap());
        extension[field][name] = value;
        let blocks = [
            paragraph(&[text(" x @bob"), text("q ")]),
            paragraph(&[mention()]),
            extension,
            empty.clone(),
        ];
        let losses = [
            (FIELD, "/0/0/value"),
            (NODE, "/2"),
            (NODE, "/2/fallback/0/caption/0/1"),
            (NODE, "/3"),
        ];
        let source = format!(" x \\@bobq\n\n@bob\n\n{opener}\nx\n```\n^ @bob@bob\n");
        check(&blocks, &source, &losses).expect("the tree is written");
    }
}
