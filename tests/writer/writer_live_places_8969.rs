//! C2-W-117: behind a text over a blank line, a text that spells an extension or a comment of the tree takes the
//! backslash, whatever letters the parse drops (carve#8969, carve#8970).
use crate::tree_losses::{FIELD, NODE, block, check, comment, text};
use carve::api::{Carve, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

fn core(name: &str, value: &str) -> Value {
    json!({"type": "inline_extension", "name": name, "children": [text(value)]})
}

fn sourced(body: &str) -> Value {
    json!({"type": "inline_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": [text("q")], "source": {"form": "inline", "name": "wiki", "body": body}})
}

/// Checks one paragraph whose texts at `lost` lose their values.
fn check_paragraph(inlines: &[Value], source: &str, lost: &[usize]) {
    let paths: Vec<_> = lost.iter().map(|at| format!("/0/{at}/value")).collect();
    let losses: Vec<_> = paths.iter().map(|path| (FIELD, path.as_str())).collect();
    check(&[block("paragraph", &json!(inlines))], source, &losses).expect("the tree is written");
}

#[test]
fn a_list_number_behind_the_extension_moves_no_backslash() {
    for number in ["1", "12", "123", "1234567"] {
        let last = text(&format!(" e\n\n{number}. ab"));
        let inlines = [text("t\n\nz :k[a] "), core("k", "a"), last];
        let source = format!("t\n\nz \\:k[a] :k[a] e\n\n{number}\\. ab\n");
        check_paragraph(&inlines, &source, &[0, 2]);
    }
}

/// Where a text in front opens a list in the first reading, a node behind it can be reported although it reads back.
fn check_source(inlines: &[Value], source: &str) {
    let tree = json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": "x.y", "version": "1", "required": false, "slots": []}],
        "children": [block("paragraph", &json!(inlines))]});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default()).expect("a tree");
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default());
    assert_eq!(written.expect("the tree is written").source, source);
}

#[test]
fn list_numbers_on_both_sides_move_no_backslash() {
    for (first, last) in [("1", "12"), ("12", "1"), ("12", "12"), ("123", "7")] {
        let front = format!("t\n\n{first}. ab\n\nz ");
        let source = |middle: &str| format!("t\n\n{first}\\. ab\n\nz {middle} e\n\n{last}\\. ab\n");
        let behind = text(&format!(" :k[a] e\n\n{last}. ab"));
        let inlines = [text(&front), core("k", "a"), behind];
        check_source(&inlines, &source(":k[a] \\:k[a]"));
        let behind = text(&format!(" e\n\n{last}. ab"));
        let inlines = [text(&format!("{front}:k[a] ")), core("k", "a"), behind];
        check_source(&inlines, &source("\\:k[a] :k[a]"));
        let behind = text(&format!(" :wiki[*m*] e\n\n{last}. ab"));
        let inlines = [text(&front), sourced("*m*"), behind];
        check_source(&inlines, &source(":wiki[*m*] \\:wiki[\\*m*]"));
    }
}

#[test]
fn a_comment_that_a_text_spells_takes_the_backslash() {
    for (behind, escaped) in [
        (" {% bob %} x", " \\{% bob %} x"),
        (" {%%} x", " \\{%%} x"),
        (" {% *m* {.x} %} x", " \\{% \\*m* {.x} %} x"),
        (" {% a %} {% b %} x", " \\{% a %} \\{% b %} x"),
    ] {
        let source = format!("a\n\nb{escaped}\n");
        check_paragraph(&[text("a\n\nb"), text(behind)], &source, &[0]);
        check_paragraph(&[text(&format!("a\n\nb{behind}"))], &source, &[0]);
    }
    let inlines = [text("a\n\nb"), text(" {% bob\nbar %} x")];
    check_paragraph(&inlines, "a\n\nb \\{% bob\nbar %} x\n", &[0, 1]);
}

#[test]
fn a_text_in_an_extension_beside_its_spelling_takes_the_backslash() {
    let inlines = [text("a\n\nb "), core("k", "*m*"), text(" :k[*m*] x")];
    check_paragraph(&inlines, "a\n\nb :k[\\*m*] \\:k[\\*m*] x\n", &[0]);
}

#[test]
fn a_mark_in_an_extension_beside_a_text_that_spells_it_stays() {
    let strong = block("strong", &json!([text("m")]));
    let held = json!({"type": "inline_extension", "name": "k", "children": [strong]});
    let inlines = [text("a\n\n12. ab :k[*m*] "), held, text(" x")];
    check_source(&inlines, "a\n\n12\\. ab \\:k[\\*m*] :k[*m*] x\n");
}

/// An equal node in the text in front does not take the place of the one in the extension.
#[test]
fn a_node_in_an_extension_beside_a_text_that_spells_it_stays() {
    let mention = json!({"type": "mention", "kind": "user", "target": "longname"});
    let link = json!({"type": "link", "href": "ka", "children": [text("OK")]});
    for (node, spelled, escaped) in [
        (mention, "@longname", "\\@longname"),
        (link, "[OK](ka)", "[OK\\](ka)"),
    ] {
        let held = json!({"type": "inline_extension", "name": "k", "children": [node]});
        let front = text(&format!("a\n\nb :k[{spelled}] "));
        let source = format!("a\n\nb \\:k[{escaped}] :k[{spelled}]\n");
        check_paragraph(&[front, held], &source, &[0]);
    }
}

/// No letter stands between the two marks.
#[test]
fn a_mark_of_a_sign_keeps_no_other_mark() {
    let mark = |value| block("strong", &json!([text(value)]));
    let inlines = [text("a\n\nb "), mark("!"), text(" *x*")];
    check_paragraph(&inlines, "a\n\nb *!* \\*x*\n", &[0]);
    let inlines = [text("a\n\nb *x* "), mark("!")];
    check_paragraph(&inlines, "a\n\nb \\*x* *!*\n", &[0]);
}

/// The signs between them tell which one is of the tree.
#[test]
fn equal_nodes_without_a_letter_keep_their_places() {
    let mark = |value| block("strong", &json!([text(value)]));
    let link = json!({"type": "link", "href": "#", "children": [text("?")]});
    let inlines = [text("a\n\nb [?](#) ! "), link, text(" ! z")];
    check_paragraph(&inlines, "a\n\nb \\[?](#) ! [?](#) ! z\n", &[0]);
    for (spelled, escaped) in [("*!*", "\\*!*"), ("*?*", "\\*?*")] {
        let inlines = [text(&format!("a\n\nb {spelled} ")), mark("!")];
        check_paragraph(&inlines, &format!("a\n\nb {escaped} *!*\n"), &[0]);
        let marks = [text("a\n\nb "), mark("!"), text(" "), mark("!")];
        let behind = [text(&format!(" {spelled} ")), mark("?")];
        let inlines = [marks.as_slice(), behind.as_slice()].concat();
        check_paragraph(&inlines, &format!("a\n\nb *!* *!* {escaped} *?*\n"), &[0]);
    }
}

/// The marks of the nodes and lines in front are no signs of the tree.
#[test]
fn equal_nodes_behind_other_marks_keep_their_places() {
    let mark = || block("strong", &json!([text("!")]));
    let link = json!({"type": "link", "href": "#", "children": [text("?")]});
    let inlines = [text("a\n\nb "), link, text(" *!* "), mark()];
    check_paragraph(&inlines, "a\n\nb [?](#) \\*!* *!*\n", &[0]);
    let split = block("paragraph", &json!([text("a\n\nb ??")]));
    let quote = block(
        "block_quote",
        &json!([block("paragraph", &json!([mark(), text(" *!* x")]))]),
    );
    let source = "a\n\nb ??\n\n> *!* \\*!* x\n";
    check(&[split, quote], source, &[(FIELD, "/0/0/value")]).expect("the tree is written");
    let number = [text("a\n\n12. ?? "), mark(), text(" *!* x")];
    check_source(&number, "a\n\n12\\. ?? *!* \\*!* x\n");
}

#[test]
fn a_line_comment_in_front_moves_no_backslash() {
    let line = comment("line", "abc");
    let soft = json!({"type": "soft_break"});
    let inlines = [
        text("a\n\nb {% bob %}"),
        line,
        soft,
        comment("braced", "bob"),
        text(" x"),
    ];
    let source = "a\n\nb \\{% bob %} %% abc\n{% bob %} x\n";
    check_paragraph(&inlines, source, &[0]);
}

#[test]
fn a_comment_of_the_tree_beside_one_that_a_text_spells_stays() {
    let bob = || comment("braced", "bob");
    let inlines = [text("a\n\nb {% bob %} "), bob(), text(" x")];
    check_paragraph(&inlines, "a\n\nb \\{% bob %} {% bob %} x\n", &[0]);
    let inlines = [text("a\n\nb "), bob(), text(" {% bob %} x")];
    check_paragraph(&inlines, "a\n\nb {% bob %} \\{% bob %} x\n", &[0]);
    let inlines = [text("a\n\n12. b "), bob(), text(" {% bob %} x")];
    check_source(&inlines, "a\n\n12\\. b {% bob %} \\{% bob %} x\n");
    let inlines = [
        text("a\n\nb {% q %} "),
        comment("braced", "c %} d"),
        text(" x"),
    ];
    check_paragraph(&inlines, "a\n\nb \\{% q %} {% c %} d %} x\n", &[0, 1]);
}

#[test]
fn a_spelled_comment_in_another_host_takes_the_backslash() {
    let texts = || json!([text("a\n\nb"), text(" {% bob %} x")]);
    let quote = block("block_quote", &json!([block("paragraph", &texts())]));
    let losses = [(FIELD, "/0/0/0/value")];
    check(&[quote], "> a\n>\n> b \\{% bob %} x\n", &losses).expect("the tree is written");
    let blocks = [
        block("paragraph", &json!([text("a\n\nb")])),
        block("paragraph", &json!([text("see {% bob %} x")])),
    ];
    let source = "a\n\nb\n\nsee \\{% bob %} x\n";
    check(&blocks, source, &[(FIELD, "/0/0/value")]).expect("the tree is written");
}

/// The writer gives the empty term a comment of its own.
#[test]
fn a_comment_that_the_writer_adds_takes_no_backslash() {
    let empty = block("definition_term", &json!([]));
    let body = json!({"type": "definition_description",
        "children": [block("paragraph", &json!([text("a\n\nb {% bob %} x")]))]});
    let list = json!({"type": "definition_list", "children": [empty, body]});
    let source = ":: %%\n: a\n\n  b \\{% bob %} x\n";
    check(
        &[list],
        source,
        &[(NODE, "/0/0"), (FIELD, "/0/1/0/0/value")],
    )
    .expect("the tree is written");
}
