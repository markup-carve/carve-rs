//! C2-W-117: no backslash goes into a source that the writer copies, and a text over a blank line is reported at its
//! value (carve#8952).
use crate::tree_losses::{FIELD, NODE, block, check, text};
use serde_json::{Value, json};

fn paragraph(inlines: &[Value]) -> Value {
    block("paragraph", &json!(inlines))
}

fn link(href: &str) -> Value {
    json!({"type": "link", "href": href, "children": [text("OK")]})
}

fn sourced(body: &str) -> Value {
    json!({"type": "inline_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": [text("q")], "source": {"form": "inline", "name": "wiki", "body": body}})
}

fn core(children: &[Value]) -> Value {
    json!({"type": "inline_extension", "name": "wiki", "children": children})
}

/// A citation group that does not read back as one.
fn citation(raw: &str) -> Value {
    let citation = json!({"type": "citation", "key": "j", "namespace": "citation"});
    json!({"type": "citation_group", "raw": raw, "children": [citation]})
}

fn split() -> Value {
    text("a\n\nb")
}

const LOST: (&str, &str) = (FIELD, "/0/0/value");

/// CC-9527 is the first of these.
#[test]
fn an_equal_construct_in_a_text_behind_takes_the_backslash() {
    for (body, escaped) in [
        ("[OK](ka)", "\\[OK](ka)"),
        ("*m*", "\\*m*"),
        ("@bob", "\\@bob"),
        ("<http://a.b>", "\\<http://a.b>"),
        ("[m]{.x}", "[m]\\{.x}"),
        ("*m*\n[OK](ka)", "\\*m*\n\\[OK](ka)"),
    ] {
        let behind = text(&format!(" {body}"));
        let blocks = [paragraph(&[split(), text(" "), sourced(body), behind])];
        let source = format!("a\n\nb :wiki[{body}] {escaped}\n");
        let losses = if body.contains('\n') {
            vec![LOST, (FIELD, "/0/3/value")]
        } else {
            vec![LOST]
        };
        check(&blocks, &source, &losses).expect("the tree is written");
    }
}

#[test]
fn a_copied_source_stays_in_each_order_and_host() {
    let copy = || sourced("[OK](ka)");
    let strong = block("strong", &json!([copy()]));
    let inlines = [
        (
            vec![copy(), text(" - "), copy(), text(" [OK](ka)")],
            ":wiki[[OK](ka)] - :wiki[[OK](ka)] \\[OK](ka)",
        ),
        (
            vec![copy(), copy(), text(" [OK](ka)")],
            ":wiki[[OK](ka)]:wiki[[OK](ka)] \\[OK](ka)",
        ),
        (
            vec![copy(), text(" [OK](ka) "), copy()],
            ":wiki[[OK](ka)] \\[OK](ka) :wiki[[OK](ka)]",
        ),
        (
            vec![core(&[link("ka")]), text(" "), copy(), text(" [OK](ka)")],
            ":wiki[[OK](ka)] :wiki[[OK](ka)] \\[OK](ka)",
        ),
        (
            vec![strong, text(" [OK](ka)")],
            "*:wiki[[OK](ka)]* \\[OK](ka)",
        ),
    ];
    for (behind, source) in inlines {
        let inlines = [vec![split(), text(" ")], behind].concat();
        let source = format!("a\n\nb {source}\n");
        check(&[paragraph(&inlines)], &source, &[LOST]).expect("the tree is written");
    }
}

/// The prefix of a quote stands between the lines of the source.
#[test]
fn a_copied_source_over_two_lines_of_a_quote_stays() {
    let inlines = [split(), text(" "), sourced("m\n*k*"), text(" *k*")];
    let quote = block("block_quote", &json!([paragraph(&inlines)]));
    let source = "> a\n>\n> b :wiki[m\n> *k*] \\*k*\n";
    check(&[quote], source, &[(FIELD, "/0/0/0/value")]).expect("the tree is written");
}

#[test]
fn a_copied_citation_takes_no_backslash() {
    let copy = || citation("[@k, *m*]");
    let blocks = [paragraph(&[split(), text(" "), copy(), text(" *m*")])];
    let losses = [LOST, (NODE, "/0/2")];
    check(&blocks, "a\n\nb [@k, *m*] \\*m*\n", &losses).expect("the tree is written");
    let linked = [
        text("a\n\nb [OK](ka) "),
        link("ka"),
        citation("[@k, [OK](ka)]"),
        text(" z"),
    ];
    let source = "a\n\nb \\[OK](ka) [OK](ka)[@k, [OK](ka)] z\n";
    check(&[paragraph(&linked)], source, &losses).expect("the tree is written");
}

/// A lost extension is written as its fallback, so its source gives no link.
#[test]
fn a_lost_extension_keeps_no_link_in_a_text() {
    let blocks = [
        paragraph(&[text("x"), sourced("[OK](ka)")]),
        paragraph(&[split(), text(" "), sourced("[OK](ka)"), text(" [OK](ka)")]),
    ];
    let source = "xq\n\na\n\nb :wiki[[OK](ka)] \\[OK](ka)\n";
    check(&blocks, source, &[(NODE, "/0/1"), (FIELD, "/1/0/value")]).expect("the tree is written");
}

#[test]
fn a_text_that_spells_the_whole_source_takes_the_backslashes() {
    let inlines = [split(), text(" :wiki[*m*] "), sourced("*m*"), text("z")];
    let source = "a\n\nb \\:wiki[\\*m*] :wiki[*m*]z\n";
    check(&[paragraph(&inlines)], source, &[LOST]).expect("the tree is written");
}

/// The loss stands behind the text and the copy, so the comparison reads both.
#[test]
fn an_extension_between_the_text_that_spells_it_and_a_loss_keeps_its_source() {
    for (body, spelled) in [
        ("*m*", "\\:wiki[\\*m*]"),
        ("[OK](ka)", "\\:wiki\\[\\[OK](ka)]"),
        ("[m]{.x}", "\\:wiki[\\[m]\\{.x}]"),
    ] {
        let inlines = [
            text(&format!(":wiki[{body}] ")),
            sourced(body),
            text(" "),
            split(),
        ];
        let source = format!("{spelled} :wiki[{body}] a\n\nb\n");
        let losses = [(FIELD, "/0/3/value")];
        check(&[paragraph(&inlines)], &source, &losses).expect("the tree is written");
    }
}

#[test]
fn a_text_over_a_blank_line_is_reported_at_its_value() {
    let heading = json!({"type": "heading", "level": 1, "children": [split()]});
    let quote = block("block_quote", &json!([paragraph(&[split()])]));
    let second = (FIELD, "/0/2/value");
    for (tree, source, losses) in [
        (paragraph(&[split()]), "a\n\nb\n", vec![LOST]),
        (paragraph(&[text("a \n \n\nb")]), "a\n\n\nb\n", vec![LOST]),
        (heading, "= a\n\n  b\n", vec![LOST]),
        (quote, "> a\n>\n> b\n", vec![(FIELD, "/0/0/0/value")]),
        (
            paragraph(&[split(), link("ka"), split()]),
            "a\n\nb[OK](ka)a\n\nb\n",
            vec![LOST, second],
        ),
        (
            paragraph(&[link("ka"), text("\n\nb")]),
            "[OK](ka)\n\nb\n",
            vec![(FIELD, "/0/1/value")],
        ),
    ] {
        check(&[tree], source, &losses).expect("the tree is written");
    }
}

/// The comparison ends at such a text, and what is lost behind it is still reported.
#[test]
fn a_node_behind_a_text_over_a_blank_line_is_reported_where_it_is_lost() {
    let mention = json!({"type": "mention", "kind": "user", "target": "bob"});
    let comment = json!({"type": "comment", "form": "braced", "value": "c %} d"});
    let strong = |value| block("strong", &json!([text(value)]));
    for (behind, source, losses) in [
        (
            vec![mention.clone()],
            "a\n\nb@bob\n",
            vec![LOST, (NODE, "/0/1")],
        ),
        (vec![text(" "), mention], "a\n\nb @bob\n", vec![LOST]),
        (
            vec![comment],
            "a\n\nb{% c %} d %}\n",
            vec![LOST, (FIELD, "/0/1/value")],
        ),
        (
            vec![text(" "), strong("m"), text(" "), strong("m\n\nn")],
            "a\n\nb *m* *m\n\nn*\n",
            vec![LOST, (NODE, "/0/4")],
        ),
        (
            vec![text(" "), core(&[text("m")]), core(&[split()])],
            "a\n\nb :wiki[m]:wiki[a\n\nb]\n",
            vec![LOST, (NODE, "/0/3"), (FIELD, "/0/3/0/value")],
        ),
    ] {
        let inlines = [vec![split()], behind].concat();
        check(&[paragraph(&inlines)], source, &losses).expect("the tree is written");
    }
}
