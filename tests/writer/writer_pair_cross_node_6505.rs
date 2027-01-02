//! C2-W-069 (carve-rs#6505): a form that a raw value opens can end in the spelling of a later node, so the pair around
//! both takes the form in which the reader holds its whole content.
use crate::tree_losses::{FIELD, NODE, block, check, comment, soft, text};
use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

fn cited(raw: &str) -> Value {
    let citation = json!({"type": "citation", "key": "j", "namespace": "citation"});
    json!({"type": "citation_group", "raw": raw, "children": [citation]})
}

fn strong(nodes: &[Value]) -> Value {
    block("paragraph", &json!([block("strong", &json!(nodes))]))
}

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

/// C2-I-057: a run of marks before a brace is text in a bare pair and ends a braced one.
#[test]
fn a_run_of_a_text_and_a_raw_value_leaves_the_pair_bare() -> Result<(), Error> {
    check(
        &[strong(&[text("x**"), cited("*}"), text("*a")])],
        "*x\\***}\\*a*\n",
        &[(NODE, "/0/0/1")],
    )
}

#[test]
fn a_backtick_in_a_ruby_ends_the_code_span_of_a_raw_value() -> Result<(), Error> {
    let ruby = json!({"type": "ruby", "pairs": [{"type": "ruby_pair",
        "base": [text("*}`b*c")], "annotation": [text("t")]}]});
    check(
        &[strong(&[cited("x`"), ruby])],
        "{*x`*}`b*c(t)*}\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/1")],
    )
}

#[test]
fn a_backtick_in_a_destination_ends_the_code_span_of_a_raw_value() -> Result<(), Error> {
    let link = json!({"type": "link", "href": "u`u", "children": [text("x")]});
    check(
        &[strong(&[cited("x**} `*"), link, text("*b")])],
        "*x**} `*[x](u`u)\\*b*\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/1")],
    )
}

#[test]
fn an_editorial_comment_ends_the_comment_of_a_raw_value() -> Result<(), Error> {
    let note = json!({"type": "critic_comment", "value": "q"});
    check(
        &[strong(&[cited("x**} {# *a"), note, text("*b")])],
        "*x**} {# *a{#q#}\\*b*\n",
        &[(NODE, "/0/0/0")],
    )
}

/// A mark in a raw value that starts with a bracket pairs as any other.
#[test]
fn a_mark_behind_a_raw_bracket_keeps_the_braces() -> Result<(), Error> {
    let literal = json!({"type": "literal_inline", "value": "q"});
    let autolink = json!({"type": "autolink", "href": "https://a.b/*}"});
    check(
        &[strong(&[
            cited("[*"),
            cited("{% *"),
            literal,
            autolink,
            text("b"),
        ])],
        "{*[*{% *!`q`<https://a.b/*}>b*}\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/1"), (NODE, "/0/0/3")],
    )
}

/// A run of two backticks in a text ends no code span that one backtick opens.
#[test]
fn a_run_of_backticks_in_a_text_stays_a_run() -> Result<(), Error> {
    let nodes = [cited("x`**} "), text("``"), soft(), text("*b")];
    check(&[strong(&nodes)], "*x`**} ``\n\\*b*\n", &[(NODE, "/0/0/0")])
}

/// C2-W-112: two code spans side by side are written as one, so no run of backticks stands between them.
#[test]
fn code_spans_side_by_side_end_no_code_span() -> Result<(), Error> {
    let nodes = [cited("x``**} "), code("a"), code("b"), text("*b")];
    check(
        &[strong(&nodes)],
        "*x``**} `ab`\\*b*\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/2")],
    )
}

/// C2-W-117: a line feed in a line comment is written as a space, so its second line stays in the comment.
#[test]
fn a_line_comment_keeps_its_second_line() -> Result<(), Error> {
    let note = comment("line", "a\n`");
    let nodes = [
        text("x"),
        note,
        soft(),
        cited("x**} "),
        code("y"),
        text("*b"),
    ];
    check(
        &[strong(&nodes)],
        "*x %% a `\nx**} `y`\\*b*\n",
        &[(FIELD, "/0/0/1/value"), (NODE, "/0/0/3")],
    )
}

/// C2-I-013: a destination with a space makes no link, so the repairs decide about the marks in its title.
#[test]
fn a_link_that_reads_as_text_leaves_the_braces() -> Result<(), Error> {
    let link = json!({"type": "link", "href": "a b", "tooltip": "*}",
        "children": [text("x*"), code("many")]});
    check(
        &[strong(&[cited("word *"), link])],
        "{*word *[x\\*`many`](a b \"*}\")*}\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/1")],
    )
}

/// A mark of a text behind the one of a raw value takes a backslash, so the two form no run.
#[test]
fn an_escaped_mark_behind_a_raw_one_keeps_the_braces() -> Result<(), Error> {
    check(
        &[strong(&[cited("x*"), text("*}"), code("z"), text("*b")])],
        "{*x*\\*}`z`\\*b*}\n",
        &[(NODE, "/0/0/0")],
    )
}

#[test]
fn a_run_of_backticks_over_a_text_and_a_raw_value_leaves_the_pair_bare() -> Result<(), Error> {
    check(
        &[strong(&[text("b`"), cited("`**} "), code("y"), text("*a")])],
        "*b``**} `y`\\*a*\n",
        &[(NODE, "/0/0/1")],
    )
}

#[test]
fn a_mark_before_a_brace_in_a_text_leaves_the_pair_bare() -> Result<(), Error> {
    check(
        &[strong(&[cited("x{% *} %} "), text("*}a")])],
        "*x{% *} %} \\*}a*\n",
        &[(NODE, "/0/0/0")],
    )
}

/// The parse that decides reads the escapes of the last step of the write too: behind them `{#` opens no comment, so
/// the bare form of the first strong would lose it.
#[test]
fn a_form_that_the_last_escapes_break_is_not_taken() -> Result<(), Error> {
    let image = json!({"type": "image", "src": "a #} b", "alt": "a*b"});
    check(
        &[strong(&[text("*b"), cited("x**} {# *a"), image])],
        "{**bx**} \\{# *a![a*b](a #} b)*}\n",
        &[(NODE, "/0/0/1"), (NODE, "/0/0/2")],
    )
}

/// The lost nodes here are no reason to lose the strong around them as well.
#[test]
fn a_strong_around_a_lost_node_reads_back() -> Result<(), Error> {
    let image = json!({"type": "image", "src": "a #} b", "alt": "%}"});
    check(
        &[strong(&[text("b*"), image])],
        "{*b*![%}](a #} b)*}\n",
        &[(NODE, "/0/0/1")],
    )?;
    let autolink = json!({"type": "autolink", "href": "https://a.b/`c"});
    check(
        &[strong(&[text("`*"), autolink])],
        "{*\\`*<https://a.b/`c>*}\n",
        &[(NODE, "/0/0/1")],
    )
}

/// Each strong of a paragraph takes its own form.
#[test]
fn every_lost_strong_of_a_paragraph_reads_back() -> Result<(), Error> {
    let lost = || {
        block(
            "strong",
            &json!([cited("{% *} %} z"), code("y"), text("*a")]),
        )
    };
    let kept = || block("strong", &json!([cited("x*"), text("*}"), code("z")]));
    let nodes = [lost(), text(" and "), kept(), text(" and "), lost()];
    check(
        &[block("paragraph", &json!(nodes))],
        "{*{% *} %} z`y`*a*} and {*x*\\*}`z`*} and {*{% *} %} z`y`*a*}\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/2/0"), (NODE, "/0/4/0")],
    )
}

/// Braces around one strong alone would pair marks inside it and leave the other no opener.
#[test]
fn two_strongs_change_their_form_together() -> Result<(), Error> {
    let ruby = |base: &str, annotation: &str| {
        let pair =
            json!({"type": "ruby_pair", "base": [cited(base)], "annotation": [text(annotation)]});
        json!({"type": "ruby", "pairs": [pair]})
    };
    let nodes = json!([
        cited("{% *} %} z"),
        ruby("}", "{*"),
        ruby("*", "x"),
        soft(),
        text("x")
    ]);
    let pair = || block("strong", &nodes);
    let paths = ["0", "1", "1/pairs/0/base/0", "2", "2/pairs/0/base/0"];
    let paths: Vec<_> = (["/0/1", "/0/3"].iter())
        .flat_map(|strong| paths.map(|path| format!("{strong}/{path}")))
        .collect();
    let losses: Vec<_> = paths.iter().map(|path| (NODE, path.as_str())).collect();
    check(
        &[block(
            "paragraph",
            &json!([text("p "), pair(), text(" , p "), pair()]),
        )],
        "p {*{% *} %} z}(\\{\\*)*(x)\nx*} , p {*{% *} %} z}(\\{\\*)*(x)\nx*}\n",
        &losses,
    )
}

/// The bare form of the first strong comes with a report for the second one, which the braces do not lose.
#[test]
fn a_form_with_a_new_report_is_not_taken() -> Result<(), Error> {
    let mut first = block("strong", &json!([cited("a**}"), text("*}a")]));
    first["attrs"] = json!({"classes": ["c"]});
    let second = block("strong", &json!([text("S")]));
    check(
        &[block("paragraph", &json!([first, text("}"), second]))],
        "{*a**}\\*}a*}{.c}\\}{*S*}\n",
        &[
            (FIELD, "/0/0/attrs"),
            (NODE, "/0/0/0"),
            (FIELD, "/0/1/value"),
        ],
    )
}

/// Two strongs that differ only in a backslash are told apart.
#[test]
fn an_escaped_twin_does_not_hide_a_lost_strong() -> Result<(), Error> {
    let whole = block("strong", &json!([text("x**}a*b")]));
    let lost = block("strong", &json!([cited("x**}"), text("a*b")]));
    check(
        &[block("paragraph", &json!([whole, text(" and "), lost]))],
        "{*x*\\*}a*b*} and *x**}a\\*b*\n",
        &[(NODE, "/0/2/0")],
    )
}

/// Braces would hold the whole strong and lose the code span in it, so the bare form stays.
#[test]
fn a_form_that_costs_another_node_is_not_taken() -> Result<(), Error> {
    let ruby = |base: Value, annotation: &str| {
        let pair = json!({"type": "ruby_pair", "base": [base], "annotation": [text(annotation)]});
        json!({"type": "ruby", "pairs": [pair]})
    };
    let first = ruby(text("*}`"), "a");
    let second = ruby(cited("*"), "q");
    check(
        &[strong(&[cited("^"), first, cited("`"), second, code("yz")])],
        "*^\\*}`(a)`*(q)`yz`*\n",
        &[
            (NODE, "/0/0/0"),
            (NODE, "/0/0/1"),
            (NODE, "/0/0/2"),
            (NODE, "/0/0/3"),
            (NODE, "/0/0/3/pairs/0/base/0"),
        ],
    )
}

/// The code span takes the second strong in, and the parse of the last raw value stands in for it.
#[test]
fn a_raw_value_that_spells_the_strong_proves_nothing() -> Result<(), Error> {
    let pair = || {
        let mut pair = block("strong", &json!([cited("a**}"), text("*}a")]));
        pair["attrs"] = json!({"classes": ["c"]});
        pair
    };
    let twin = cited("` *a**}\\*}a*{.c}");
    let nodes = json!([pair(), text("} "), cited("q`"), pair(), twin]);
    check(
        &[block("paragraph", &nodes)],
        "{*a**}\\*}a*}{.c}\\} q`*a**}\\*}a*{.c}` *a**}\\*}a*{.c}\n",
        &[
            (FIELD, "/0/0/attrs"),
            (NODE, "/0/0/0"),
            (FIELD, "/0/1/value"),
            (NODE, "/0/2"),
            (NODE, "/0/3/0"),
            (NODE, "/0/4"),
        ],
    )
}

/// The braces of the first strong would hide the loss of the second one from the last steps of the write.
#[test]
fn a_form_that_hides_a_loss_is_not_taken() -> Result<(), Error> {
    let nodes = json!([
        text("`"),
        block("strong", &json!([cited("{*a"), text("a*b")])),
        block("strong", &json!([text("`"), text(" ")])),
        block("strong", &json!([cited("a*b*}"), code("x")])),
    ]);
    check(
        &[block("paragraph", &nodes)],
        "\\`{*{*aa*b*}{*\\` *}*a*b*}`x`*\n",
        &[(NODE, "/0/1/0"), (NODE, "/0/2"), (NODE, "/0/3/0")],
    )
}

/// The value of the code span spells the braced form of a strong that reads back, so that one stays bare.
#[test]
fn a_strong_that_reads_back_keeps_its_form() -> Result<(), Error> {
    let nodes = json!([
        block("strong", &json!([code("*")])),
        text(" m "),
        code("*`*`*"),
        text(" k "),
        block("strong", &json!([cited("x* *}"), text("*b")])),
    ]);
    check(
        &[block("paragraph", &nodes)],
        "*`*`* m ``*`*`*`` k *x* \\*}\\*b*\n",
        &[(NODE, "/0/4/0")],
    )
}

/// The braced form of the second strong would end the emphasis in it early, and that one holds no mark of its own.
#[test]
fn a_form_that_costs_an_emphasis_is_not_taken() -> Result<(), Error> {
    let inner = block("strong", &json!([soft()]));
    let emphasis = block("emphasis", &json!([cited("*}"), code("*a*b*")]));
    let nodes = json!([
        block("strong", &json!([cited("x**} "), inner])),
        block("strong", &json!([emphasis])),
        cited("/"),
    ]);
    check(
        &[block("paragraph", &nodes)],
        "{*x**} {*\n*}*}*/*}`*a*b*`/*/\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/1/0/0"), (NODE, "/0/2")],
    )
}

/// The other form would hold the last emphasis from opener to closer and lose the strong in it without a report.
#[test]
fn a_form_that_hides_a_lost_strong_is_not_taken() -> Result<(), Error> {
    let strong = |nodes: Value| block("strong", &nodes);
    let nodes = json!([
        strong(json!([cited("x**} ")])),
        block(
            "emphasis",
            &json!([strong(json!([text("`"), code("*a*b*")]))])
        ),
        cited("`"),
        block(
            "emphasis",
            &json!([strong(json!([text("x*"), text("/"), text("[x]")]))])
        ),
    ]);
    check(
        &[block("paragraph", &nodes)],
        "{*x**} *}/*\\``*a*b*`*/`/\\*x*\\/[x]*/\n",
        &[
            (NODE, "/0/0/0"),
            (NODE, "/0/1"),
            (NODE, "/0/2"),
            (NODE, "/0/3"),
        ],
    )
}

/// The code span takes the strong in, and the two raw values behind it spell its other form between them.
#[test]
fn raw_values_that_spell_the_strong_together_prove_nothing() -> Result<(), Error> {
    let pair = block("strong", &json!([cited("x**}"), text("a*b")]));
    for twin in [
        vec![cited("` *x*"), cited("*}a\\*b*")],
        vec![cited("` *x**}a\\*b*")],
    ] {
        let nodes = [&[cited("`"), pair.clone()], &twin[..]].concat();
        let mut losses = vec![(NODE, "/0/0"), (NODE, "/0/1/0")];
        losses.extend([(NODE, "/0/2"), (NODE, "/0/3")].iter().take(twin.len()));
        check(
            &[block("paragraph", &json!(nodes))],
            "`{*x**}a*b*}` *x**}a\\*b*\n",
            &losses,
        )?;
    }
    Ok(())
}

/// The bare form of the first strong would read back and keep the third one from opening, which holds its content in part.
#[test]
fn a_form_that_closes_the_opener_of_another_strong_is_not_taken() -> Result<(), Error> {
    let note = json!({"type": "critic_comment", "value": "b*c"});
    let pair = || {
        let nodes = json!([
            text("b*}"),
            cited("x**} {# *"),
            block("underline", &json!([note])),
            text("x\\"),
        ]);
        block("strong", &nodes)
    };
    let nodes = json!([pair(), text(" , "), pair(), text(" , "), pair()]);
    check(
        &[block("paragraph", &nodes)],
        "{*b\\*}x**} {# *{_{#b*c#}_}x\\\\*} \\, {*b*}x**} {# *{_{#b*c#}_}x\\\\*} , {*b*}x**} {# *{_{#b*c#}_}x\\\\*}\n",
        &[(NODE, "/0/0/1"), (NODE, "/0/2/1"), (NODE, "/0/4/1")],
    )
}

/// The code span of the last raw value is none of the tree, so it does not make up for the one that braces would lose.
#[test]
fn a_raw_code_span_does_not_hide_a_lost_one() -> Result<(), Error> {
    let ruby = |base: Value, annotation: &str| {
        let pair = json!({"type": "ruby_pair", "base": [base], "annotation": [text(annotation)]});
        json!({"type": "ruby", "pairs": [pair]})
    };
    let pair = strong(&[
        cited("^"),
        ruby(text("*}`"), "a"),
        cited("`"),
        ruby(cited("*"), "q"),
        code("yz"),
    ]);
    let twin = block("paragraph", &json!([cited("`yz`")]));
    check(
        &[block("block_quote", &json!([pair, twin]))],
        "> *^\\*}`(a)`*(q)`yz`*\n>\n> `yz`\n",
        &[
            (NODE, "/0/0/0/0"),
            (NODE, "/0/0/0/1"),
            (NODE, "/0/0/0/2"),
            (NODE, "/0/0/0/3"),
            (NODE, "/0/0/0/3/pairs/0/base/0"),
            (NODE, "/0/1/0"),
        ],
    )
}

/// Two long strongs with the same ends and the same length are not one spelling.
#[test]
fn strongs_with_the_same_ends_take_their_own_forms() -> Result<(), Error> {
    let (a, b) = ("a".repeat(32), "b".repeat(32));
    let whole = block("strong", &json!([text(&format!("{a}x*yxyz{b}"))]));
    let lost = block(
        "strong",
        &json!([cited(&format!("{a}**}}")), text(&format!("*}}{b}"))]),
    );
    check(
        &[block("paragraph", &json!([whole, text(" and "), lost]))],
        &format!("{{*{a}x*yxyz{b}*}} and *{a}**}}\\*}}{b}*\n"),
        &[(NODE, "/0/2/0")],
    )
}

/// A collapsed reference whose text is a private-use character of the tree.
#[test]
fn a_private_use_character_in_a_collapsed_reference_is_no_sign() -> Result<(), Error> {
    let lost = block(
        "strong",
        &json!([cited("{% *} %} z"), code("y"), text("*a")]),
    );
    let link = json!({"type": "link", "href": "/u", "namespace": "link", "key": "\u{F0000}",
        "refForm": "collapsed",
        "children": [text("\u{F0000}")]});
    let definition = json!({"type": "link_reference_definition", "namespace": "link",
        "key": "\u{F0000}", "href": "/u"});
    check(
        &[
            block("paragraph", &json!([lost, text(" "), link])),
            definition,
        ],
        "{*{% *} %} z`y`*a*} [\u{F0000}][]\n\n[\u{F0000}]: /u\n",
        &[(NODE, "/0/0/0")],
    )
}

/// The bare form reads the mark of the strong as a text, which is no node of the tree for the braces to keep.
#[test]
fn a_text_of_the_misread_form_is_not_kept() -> Result<(), Error> {
    let lost = block(
        "strong",
        &json!([cited("{% *} %} z"), code("y"), text("*a")]),
    );
    check(
        &[block(
            "paragraph",
            &json!([lost, text(" "), code("z"), text("*")]),
        )],
        "{*{% *} %} z`y`*a*} `z`*\n",
        &[(NODE, "/0/0/0")],
    )?;
    let image = json!({"type": "image", "alt": "%}", "src": "a #} b"});
    let lost = block("strong", &json!([text("b*"), image]));
    check(
        &[block("paragraph", &json!([lost, code("q"), text("b")]))],
        "{*b*![%}](a #} b)*}`q`b\n",
        &[(NODE, "/0/0/1")],
    )
}

/// The braces take two columns more, so the padding behind the cell is shorter.
#[test]
fn an_aligned_table_takes_the_form_that_reads_back() -> Result<(), Error> {
    let lost = block(
        "strong",
        &json!([cited("{% *} %} z"), code("y"), text("*a")]),
    );
    let row = |content: Value| {
        let cell = json!({"type": "table_cell", "header": false,
            "children": [{"type": "cell_paragraph", "children": [content]}]});
        json!({"type": "table_row", "children": [cell]})
    };
    let body = json!({"type": "table_body", "children": [row(lost), row(text(&"v".repeat(22)))]});
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [
        {"type": "table", "columns": [{"type": "table_column"}], "children": [body]}]});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let mut options = WriteOptions::default();
    options.align_tables = true;
    let written = Carve::new().write_with_diagnostics(&tree, &options)?;
    let wide = "v".repeat(22);
    assert_eq!(
        written.source,
        format!("| {{*{{% *}} %}} z`y`*a*}}    |\n| {wide} |\n")
    );
    Ok(())
}

/// The reference takes the spelling of its key, so the emphasis in it has no place of its own.
#[test]
fn an_emphasis_in_a_respelled_reference_does_not_hide_a_whole_strong() -> Result<(), Error> {
    let emphasis = block("emphasis", &json!([text("b-")]));
    let link = json!({"type": "link", "href": "/u", "namespace": "link", "refForm": "collapsed",
        "key": "/b\\-/", "children": [emphasis]});
    let definition = json!({"type": "link_reference_definition", "namespace": "link",
        "key": "/b\\-/", "href": "/u"});
    let image = json!({"type": "image", "alt": "%}", "src": "a #} b"});
    let lost = block("strong", &json!([text("c*"), link, image]));
    check(
        &[block("paragraph", &json!([lost])), definition],
        "{*c*[/b\\-/][]![%}](a #} b)*}\n\n[/b\\-/]: /u\n",
        &[(NODE, "/0/0/2")],
    )
}

/// The last write escapes the bare opener here, which moves no node behind it.
#[test]
fn an_escaped_opener_moves_no_node() -> Result<(), Error> {
    let pair = json!({"type": "ruby_pair", "base": [text("^")], "annotation": [text("*}")]});
    let ruby = json!({"type": "ruby", "pairs": [pair]});
    let raised = block("superscript", &json!([text("q")]));
    let lost = block("strong", &json!([cited("[*"), ruby, text("a`b"), raised]));
    check(
        &[block("paragraph", &json!([lost, text(" z")]))],
        "{*[*^(\\*})a`b{^q^}*} z\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/1")],
    )
}
