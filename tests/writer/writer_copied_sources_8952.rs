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

fn mention() -> Value {
    json!({"type": "mention", "kind": "user", "target": "bob"})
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
    let mention = mention();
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
            vec![LOST, (NODE, "/0/4"), (FIELD, "/0/4/0/value")],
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

#[test]
fn a_core_extension_of_other_text_is_no_copy() {
    let blocks = [
        paragraph(&[core(&[text("other")])]),
        paragraph(&[sourced("hello")]),
        paragraph(&[text("a\n\nb :wiki[hello]")]),
    ];
    let source = ":wiki[other]\n\n:wiki[hello]\n\na\n\nb \\:wiki[hello]\n";
    check(&blocks, source, &[(FIELD, "/2/0/value")]).expect("the tree is written");
}

#[test]
fn the_blocks_behind_a_split_text_keep_their_values() {
    let blocks = |first: &[Value]| {
        let texts = ["b", "c"].map(|value| paragraph(&[text(value)]));
        [&[paragraph(first)], &texts[..]].concat()
    };
    let quote = block("block_quote", &json!(blocks(&[text("a\n\n")])));
    let losses = [(FIELD, "/0/0/0/value")];
    check(&[quote], "> a\n>\n> b\n>\n> c\n", &losses).expect("the tree is written");
    let source = "a\n\n[OK](ka)\n\nb\n\nc\n";
    let inlines = blocks(&[text("a\n\n"), link("ka")]);
    check(&inlines, source, &[LOST]).expect("the tree is written");
}

/// Of two equal nodes, the one that reads as text is reported, also in a mark that reads back.
#[test]
fn the_glued_one_of_equal_nodes_behind_a_split_text_is_reported() {
    let strong = |value| block("strong", &json!([text(value), mention()]));
    for (inlines, source, loss) in [
        (
            vec![split(), mention(), text(" "), mention()],
            "a\n\nb@bob @bob\n",
            Some("/0/1"),
        ),
        (
            vec![split(), text(" "), strong("x "), text(" "), strong("x")],
            "a\n\nb *x @bob* *x@bob*\n",
            Some("/0/4/1"),
        ),
        (
            vec![text("a\n\nb\r\n\r\nc "), mention()],
            "a\n\nb\r\n\r\nc @bob\n",
            None,
        ),
        (
            vec![split(), core(&[mention()]), sourced("hello")],
            "a\n\nb:wiki[@bob]:wiki[hello]\n",
            Some("/0/1"),
        ),
    ] {
        let losses = std::iter::once(LOST).chain(loss.map(|path| (NODE, path)));
        let losses: Vec<_> = losses.collect();
        check(&[paragraph(&inlines)], source, &losses).expect("the tree is written");
    }
}

/// The last paragraph holds the end of the tree, but not each node behind the first split text.
#[test]
fn a_node_between_two_split_texts_or_behind_them_is_reported() {
    let last = || text(" c\n\nd");
    for (inlines, source, losses) in [
        (
            vec![split(), text(" "), mention(), last(), mention()],
            "a\n\nb @bob c\n\nd@bob\n",
            vec![LOST, (FIELD, "/0/3/value"), (NODE, "/0/4")],
        ),
        (
            vec![split(), mention(), last(), text(" "), mention()],
            "a\n\nb@bob c\n\nd @bob\n",
            vec![LOST, (NODE, "/0/1"), (FIELD, "/0/2/value")],
        ),
    ] {
        check(&[paragraph(&inlines)], source, &losses).expect("the tree is written");
    }
}

/// The first text is reported for its blank, which says nothing about the marks in the last one.
#[test]
fn a_reported_text_takes_no_backslash_from_another_one() {
    let inlines = [text(" *m* n"), split(), text(":wiki[*m*]")];
    let source = " \\*m* na\n\nb:wiki[\\*m*]\n";
    let losses = [LOST, (FIELD, "/0/1/value")];
    check(&[paragraph(&inlines)], source, &losses).expect("the tree is written");
}

/// The letters in front of the last text equal those of the copy.
#[test]
fn a_copy_among_equal_letters_takes_no_backslash() {
    let blocks = [
        paragraph(&[sourced("ab")]),
        paragraph(&[text("a\n\nb :wiki[ab]")]),
    ];
    let source = ":wiki[ab]\n\na\n\nb \\:wiki[ab]\n";
    check(&blocks, source, &[(FIELD, "/1/0/value")]).expect("the tree is written");
}

/// Losses behind [`split`], each at a place of the paragraph.
fn check_behind(behind: &[Value], source: &str, lost: &[&str]) {
    let inlines = [&[split()], behind].concat();
    let losses = std::iter::once(LOST).chain(lost.iter().map(|path| (NODE, *path)));
    let losses: Vec<_> = losses.collect();
    check(&[paragraph(&inlines)], source, &losses).expect("the tree is written");
}

/// A text that spells the same node stands in front of other letters.
#[test]
fn a_node_that_a_text_spells_too_is_reported_where_it_is_lost() {
    let source = "a\n\nb @bob x@bob\n";
    check_behind(&[text(" @bob x"), mention()], source, &["/0/2"]);
    let source = "a\n\nb :wiki[ab] x:wiki[ab]\n";
    let inlines = [text(" :wiki[ab] x"), core(&[text("ab")])];
    check_behind(&inlines, source, &["/0/2"]);
    let source = "a\n\nb see @bob or see@bob\n";
    check_behind(&[text(" see @bob or see"), mention()], source, &["/0/2"]);
}

/// The first reading of the text or the lost node has other letters than the tree.
#[test]
fn a_node_behind_a_text_or_a_loss_that_reads_differently_is_no_loss() {
    for (value, source) in [
        (" [m]{.x} ", "a\n\nb \\[m]\\{.x} @bob\n"),
        (" ![a](i) ", "a\n\nb !\\[a](i) @bob\n"),
    ] {
        check_behind(&[text(value), mention()], source, &[]);
    }
    let lost = json!({"type": "inline_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": [text("q")]});
    let strong = block("strong", &json!([text("x")]));
    let inlines = [text(" "), lost, text(" "), strong];
    check_behind(&inlines, "a\n\nb q *x*\n", &["/0/2"]);
}

#[test]
fn an_empty_extension_behind_a_split_text_is_reported_where_it_is_lost() {
    check_behind(&[core(&[])], "a\n\nb:wiki[]\n", &["/0/1"]);
    let strong = block("strong", &json!([text("x"), core(&[])]));
    check_behind(&[text(" "), strong], "a\n\nb *x:wiki[]*\n", &["/0/2/1"]);
}

#[test]
fn a_node_behind_a_lost_copy_of_its_name_is_no_loss() {
    let inlines = [sourced("hello"), text(" "), core(&[text("z")])];
    check_behind(&inlines, "a\n\nbq :wiki[z]\n", &["/0/1"]);
}

/// The copy and the hard break start the first paragraph.
#[test]
fn a_node_in_the_last_paragraph_is_no_loss() {
    let inlines = [sourced("hello"), text("\n\nb "), mention()];
    let source = ":wiki[hello]\n\nb @bob\n";
    check(&[paragraph(&inlines)], source, &[(FIELD, "/0/1/value")]).expect("the tree is written");
    let hard_break = json!({"type": "hard_break"});
    let inlines = [split(), text(" "), hard_break, text("\nc "), mention()];
    let source = "a\n\nb \\\n\nc @bob\n";
    let losses = [LOST, (FIELD, "/0/3/value")];
    check(&[paragraph(&inlines)], source, &losses).expect("the tree is written");
}

#[test]
fn a_core_extension_beside_its_copy_takes_no_backslash() {
    let ab = || core(&[text("ab")]);
    let source = "a\n\nb :wiki[ab] :wiki[ab] \\:wiki[ab]\n";
    for [first, second] in [[sourced("ab"), ab()], [ab(), sourced("ab")]] {
        let inlines = [text(" "), first, text(" "), second, text(" :wiki[ab]")];
        check_behind(&inlines, source, &[]);
    }
    let source = "a\n\nb :wiki[ab] \\:wiki[ab]\n";
    let inlines = [text(" "), ab(), text(" :wiki[ab]")];
    check_behind(&inlines, source, &[]);
}

/// The words of the texts beside a node are not one word.
#[test]
fn a_node_that_a_text_beside_another_node_spells_is_reported_where_it_is_lost() {
    let strong = block("strong", &json!([text("x")]));
    let inlines = [text(" or @bob"), strong, text(" y"), mention()];
    check_behind(&inlines, "a\n\nb or @bob{*x*} y@bob\n", &["/0/4"]);
    let code = json!({"type": "code", "value": "q"});
    let inlines = [text(" @bob"), code, text("x y"), mention()];
    check_behind(&inlines, "a\n\nb @bob`q`x y@bob\n", &["/0/4"]);
}

/// A text in front of the copy or the node spells markup, whose letters count like those of a node.
#[test]
fn markup_in_a_text_in_front_moves_no_place() {
    let copy = sourced("*abcde*");
    let inlines = [text(" :other[z] "), copy, text(" :wiki[*abcde*] tail")];
    let source = "a\n\nb \\:other[z] :wiki[*abcde*] \\:wiki[\\*abcde*] tail\n";
    check_behind(&inlines, source, &[]);
    let inlines = [text(" "), core(&[]), text(" :wiki[]")];
    check_behind(&inlines, "a\n\nb :wiki[] \\:wiki[]\n", &[]);
    let comment = |value| json!({"type": "comment", "form": "braced", "value": value});
    for (inlines, source) in [
        (
            vec![text(" [m]{.x} bob "), mention()],
            "a\n\nb \\[m]\\{.x} bob @bob\n",
        ),
        (
            vec![text(" [m]{.x} "), comment("bob"), text(" "), mention()],
            "a\n\nb \\[m]\\{.x} {% bob %} @bob\n",
        ),
    ] {
        check_behind(&inlines, source, &[]);
    }
    let inlines = [text("a\n\n> b "), mention()];
    check(&[paragraph(&inlines)], "a\n\n\\> b @bob\n", &[LOST]).expect("the tree is written");
}

/// What stands beside the lost mention gives another one, which is none of the tree.
#[test]
fn a_mention_that_another_node_spells_does_not_stand_for_a_lost_one() {
    let small_caps = block("small_caps", &json!([text("o")]));
    let lost = json!({"type": "inline_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": [text("@bob")]});
    for (behind, source, lost) in [
        (
            vec![text(" "), sourced("@bob"), text(" x"), mention()],
            "a\n\nb :wiki[@bob] x@bob\n",
            vec!["/0/4"],
        ),
        (
            vec![text(" @b"), small_caps, text("b x"), mention()],
            "a\n\nb @bob x@bob\n",
            vec!["/0/2", "/0/4"],
        ),
        (
            vec![text(" "), lost, text(" x"), mention()],
            "a\n\nb @bob x@bob\n",
            vec!["/0/2", "/0/4"],
        ),
        (
            vec![text(" "), citation("@bob"), text(" x"), mention()],
            "a\n\nb @bob x@bob\n",
            vec!["/0/2", "/0/4"],
        ),
        (
            vec![text(" abcdefgh"), mention(), text(" abcdefgh "), mention()],
            "a\n\nb abcdefgh@bob abcdefgh @bob\n",
            vec!["/0/2"],
        ),
    ] {
        check_behind(&behind, source, &lost);
    }
}

/// The parse holds other letters than the source: the scheme in the first, the number of the list in the second.
#[test]
fn letters_that_the_parse_drops_change_no_choice() {
    let behind = |first: Value| {
        let last = text(" t :wiki[*m*] e");
        paragraph(&[text("t x\n\nz "), first, text(" "), sourced("*m*"), last])
    };
    let source = "t x\n\nz :wiki[<mailto:a@b.c>] :wiki[*m*] t \\:wiki[\\*m*] e\n";
    check(&[behind(sourced("<mailto:a@b.c>"))], source, &[LOST]).expect("the tree is written");
    let split = text("t x\n\n12345. ab\n\nz ");
    let blocks = [paragraph(&[split, sourced("*m*"), text(" :wiki[*m*] e")])];
    let source = "t x\n\n12345\\. ab\n\nz :wiki[*m*] \\:wiki[\\*m*] e\n";
    check(&blocks, source, &[LOST]).expect("the tree is written");
    // The copy shows as many letters as the list has numbers.
    let inlines = [text("t\n\n1. ab "), sourced("*m*"), text(" :wiki[*m*] e")];
    let source = "t\n\n1\\. ab :wiki[*m*] \\:wiki[\\*m*] e\n";
    check(&[paragraph(&inlines)], source, &[LOST]).expect("the tree is written");
}

/// The number of the list is no letter of the parse, so nothing tells which of the two mentions is lost.
#[test]
fn no_loss_among_equal_nodes_stays_unreported() {
    let first = text("a\n\n1. see the page for");
    let inlines = [first, mention(), text(" and the page for "), mention()];
    let source = "a\n\n1\\. see the page for@bob and the page for @bob\n";
    let losses = [LOST, (NODE, "/0/1"), (NODE, "/0/3")];
    check(&[paragraph(&inlines)], source, &losses).expect("the tree is written");
}

/// The number of the list is no letter of the parse, and the fallback of the lost extension spells the mention.
#[test]
fn a_fallback_that_spells_a_mention_does_not_stand_for_it() {
    let lost = json!({"type": "inline_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": [text("@bob")]});
    let first = text("a\n\n1. ab ");
    let inlines = [first, lost, text(" x"), mention(), text(" e")];
    let source = "a\n\n1\\. ab @bob x@bob e\n";
    let losses = [LOST, (NODE, "/0/1"), (NODE, "/0/3")];
    check(&[paragraph(&inlines)], source, &losses).expect("the tree is written");
}
