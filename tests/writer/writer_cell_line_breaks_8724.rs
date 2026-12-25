//! C2-L-035, C2-B-184, C2-W-067: a hard break of a pipe table cell is spelled with a continuation row (carve#8724).
use crate::tree_losses::{FIELD, NODE, block, check, comment, hard, row, soft, text};
use carve::api::{
    Carve, Error, FormatOptions, ParseOptions, TreeReadOptions, WriteOptions, decode_tree,
    encode_tree, parse_with_layout,
};
use serde_json::{Value, json};

const CELL: &str = "/0/0/0/0/0/";

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn strong(children: &Value) -> Value {
    block("strong", children)
}

fn format(source: &str) -> String {
    Carve::new()
        .format(source, &FormatOptions::default())
        .unwrap_or_else(|error| panic!("{source}: {error}"))
}

/// `source` parsed and written from its tree alone, so nothing of its layout is left.
fn rewritten(source: &str) -> String {
    let carve = Carve::new();
    let tree = carve.parse(source, &ParseOptions::default()).unwrap();
    let json = encode_tree(&tree);
    let tree = decode_tree(&json, &TreeReadOptions::default()).unwrap();
    carve.write(&tree, &WriteOptions::default()).unwrap()
}

/// `cells` are written as `source` with no loss, and `source` reads back as the same tree.
fn exact(cells: &[Value], source: &str) -> Result<(), Error> {
    check(&[row(cells)], source, &[])?;
    assert_eq!(format(source), source);
    assert_eq!(rewritten(source), source);
    Ok(())
}

/// The cell `content` is written as `source`, with a loss at each path below the cell.
fn lossy(content: &Value, source: &str, losses: &[(&str, &str)]) -> Result<(), Error> {
    let paths: Vec<_> = losses
        .iter()
        .map(|(code, at)| (*code, format!("{CELL}{at}")))
        .collect();
    let losses: Vec<_> = paths
        .iter()
        .map(|(code, at)| (*code, at.as_str()))
        .collect();
    check(&[row(std::slice::from_ref(content))], source, &losses)?;
    assert_eq!(format(source), source);
    Ok(())
}

#[test]
fn a_break_between_fragments_starts_a_row() -> Result<(), Error> {
    let (a, b, c) = (text("a"), text("b"), text("c"));
    for (cells, source) in [
        (
            vec![json!([a, hard(), b, hard(), c]), json!([a, hard(), b])],
            "| a\\ | a\\ |\n+ b\\ | b |\n+ c | |\n",
        ),
        (
            vec![json!([a]), json!([a, hard(), b])],
            "| a | a\\ |\n+ | b |\n",
        ),
        (
            vec![json!([a, hard(), hard(), b]), json!([c])],
            "| a\\ | c |\n+ \\ | |\n+ b | |\n",
        ),
        (vec![json!([hard(), a])], "| \\ |\n+ a |\n"),
        (vec![json!([a, hard()])], "| a\\  |\n"),
        (vec![json!([a, hard(), hard()])], "| a\\ |\n+ \\  |\n"),
        (vec![json!([hard()])], "| \\  |\n"),
        (vec![json!([hard(), hard()])], "| \\ |\n+ \\  |\n"),
        (vec![json!([a, hard(), b, hard()])], "| a\\ |\n+ b\\  |\n"),
    ] {
        exact(&cells, source)?;
    }
    Ok(())
}

/// Each fragment is inline content of its own, so an opener on one side needs no escape for the other.
#[test]
fn the_fragments_are_escaped_on_their_own() -> Result<(), Error> {
    let (a, b, c) = (text("a"), text("b"), text("c"));
    for (cell, source) in [
        (
            json!([code("x"), hard(), code("y")]),
            "| `x`\\ |\n+ `y` |\n",
        ),
        (
            json!([code("x\\"), text(" b"), hard(), c]),
            "| `x\\` b\\ |\n+ c |\n",
        ),
        (
            json!([text("a\\"), hard(), text("\\b")]),
            "| a\\\\\\ |\n+ \\b |\n",
        ),
        (
            json!([text("*a"), hard(), text("b*")]),
            "| *a\\ |\n+ b* |\n",
        ),
        (
            json!([text("`a"), hard(), text("b`")]),
            "| `a\\ |\n+ b` |\n",
        ),
        (
            json!([text("a|"), hard(), text("|b")]),
            "| a\\|\\ |\n+ \\|b |\n",
        ),
        (json!([text("^"), hard(), text("<")]), "| ^\\ |\n+ < |\n"),
        (json!([a, hard(), text("+ b")]), "| a\\ |\n+ + b |\n"),
        (
            json!([strong(&json!([a])), hard(), strong(&json!([b]))]),
            "| *a*\\ |\n+ *b* |\n",
        ),
    ] {
        exact(&[cell], source)?;
    }
    Ok(())
}

#[test]
fn a_parsed_table_is_written_the_same_with_and_without_its_layout() {
    for source in [
        "|= a\\ |\n+ b |\n",
        "|={>} a\\ | c\\ |\n+ b | d |\n",
        "| a\\ | < | c |\n+ b | | |\n| x | y | z |\n",
        "| a\\ | c |\n+ b | |\n| ^ | d |\n",
        "> | a\\ |\n> + b |\n",
        "- x\n\n  | a\\ | c |\n  + b | |\n",
        "- | a\\ | x |\n  + b | |\n",
        "::: \\\n| a\\ |\n+ b |\n:::\n",
        "^[x]\n\n| a\\ |\n+ b |\n^ caption\n",
    ] {
        assert_eq!(format(source), source);
        assert_eq!(rewritten(source), source);
    }
    assert_eq!(
        rewritten("| a\\ | b |\n+ x\\ | |\n| ^ | d |\n+ e | |\n"),
        "| a\\ | b |\n+ x\\ | |\n+ e | |\n| ^ | d |\n"
    );
    assert_eq!(rewritten("| a\\ |\n+ b |\n+ c |\n"), "| a\\ |\n+ b c |\n");
}

/// An abbreviation splits the joined text, and the record stays at the space behind it.
#[test]
fn a_row_behind_an_abbreviation_stays() {
    for source in [
        "| HTML |\n+ b |\n\n*[HTML]: x\n",
        "| a\\ |\n+ HTML b |\n\n*[HTML]: x\n",
        "| HTML\\ |\n+ HTML |\n+ HTML |\n\n*[HTML]: x\n",
    ] {
        assert_eq!(format(source), source);
    }
}

#[test]
fn a_mark_around_a_break_is_split() -> Result<(), Error> {
    let (a, b, c) = (text("a"), text("b"), text("c"));
    let broken = json!([a, hard(), b]);
    let emphasis = block("emphasis", &broken);
    let span = |attrs: Value| json!({"type": "span", "attrs": attrs, "children": broken});
    for (content, source, losses) in [
        (
            json!([strong(&broken), text(" c")]),
            "| *a*\\ |\n+ *b* c |\n",
            vec![(NODE, "0")],
        ),
        (
            json!([strong(&json!([text("x "), emphasis, text(" y")]))]),
            "| *x /a/*\\ |\n+ */b/ y* |\n",
            vec![(NODE, "0"), (NODE, "0/1")],
        ),
        (
            json!([strong(&json!([a, hard(), b, hard(), c]))]),
            "| *a*\\ |\n+ *b*\\ |\n+ *c* |\n",
            vec![(NODE, "0")],
        ),
        (
            json!([strong(&json!([a, hard()]))]),
            "| *a*\\  |\n",
            vec![(NODE, "0")],
        ),
        (
            json!([strong(&json!([hard(), b]))]),
            "| \\ |\n+ *b* |\n",
            vec![(NODE, "0")],
        ),
        (
            json!([{"type": "link", "href": "u", "children": broken}]),
            "| [a](u)\\ |\n+ [b](u) |\n",
            vec![(NODE, "0")],
        ),
        (
            json!([span(json!({"id": "i", "classes": ["c"]}))]),
            "| [a]{#i .c}\\ |\n+ [b]{.c} |\n",
            vec![(NODE, "0")],
        ),
        (
            json!([span(json!({"id": "i"}))]),
            "| [a]{#i}\\ |\n+ [b]{} |\n",
            vec![(NODE, "0")],
        ),
        (
            json!([block("small_caps", &broken)]),
            "| a\\ |\n+ b |\n",
            vec![(NODE, "0")],
        ),
    ] {
        lossy(&content, source, &losses)?;
    }
    Ok(())
}

#[test]
fn a_break_that_no_row_can_hold_is_reported() -> Result<(), Error> {
    let (a, b, c) = (text("a"), text("b"), text("c"));
    let broken = json!([a, hard(), b]);
    for (content, source, losses) in [
        (
            json!([block("inline_footnote", &broken), hard(), c]),
            "| ^[a\\ b]\\ |\n+ c |\n",
            vec![(NODE, "0/1")],
        ),
        (
            json!([{"type": "inline_extension", "name": "kbd", "children": broken}]),
            "| :kbd[a\\ b] |\n",
            vec![(NODE, "0/1")],
        ),
        (
            json!([block("inline_footnote", &json!([strong(&broken)]))]),
            "| ^[*a\\ b*] |\n",
            vec![(NODE, "0/0/1")],
        ),
        (
            json!([strong(&json!([a, soft(), b])), hard(), c]),
            "| *a b*\\ |\n+ c |\n",
            vec![(NODE, "0/1")],
        ),
        (
            json!([a, hard(), text(" b")]),
            "| a\\ |\n+ b |\n",
            vec![(FIELD, "2/value")],
        ),
        // The soft break before it does not hide the lost space.
        (
            json!([a, soft(), c, hard(), text(" b")]),
            "| a c\\ |\n+ b |\n",
            vec![(NODE, "1"), (FIELD, "4/value")],
        ),
    ] {
        lossy(&content, source, &losses)?;
    }
    Ok(())
}

/// The comment takes the backslash of the break, and ends with the row.
#[test]
fn a_break_behind_a_line_comment_is_reported() -> Result<(), Error> {
    let (a, b) = (text("a"), text("b"));
    let x = comment("line", "x");
    for (content, source, losses) in [
        (
            json!([x, hard(), b]),
            "| %% x\\ |\n+ b |\n",
            vec![(FIELD, "0/value"), (NODE, "1")],
        ),
        (
            json!([a, hard(), x, hard(), b]),
            "| a\\ |\n+ %% x\\ |\n+ b |\n",
            vec![(FIELD, "2/value"), (NODE, "3")],
        ),
        (
            json!([x, soft(), a, hard(), b]),
            "| %% x a\\ |\n+ b |\n",
            vec![
                (FIELD, "0/value"),
                (NODE, "1"),
                (FIELD, "2/value"),
                (NODE, "3"),
            ],
        ),
        // The comment stands before a break that splits the mark around the two.
        (
            json!([strong(&json!([x, hard(), a, hard()]))]),
            "| {* %% x*}\\ |\n+ *a*\\  |\n",
            vec![(NODE, "0"), (FIELD, "0/0/value"), (NODE, "0/1")],
        ),
        // The backslash that ends the comment is no hard break.
        (
            json!([comment("line", "x\\"), soft(), b]),
            "| %% x\\ b |\n",
            vec![(FIELD, "0/value"), (NODE, "1"), (FIELD, "2/value")],
        ),
        (
            json!([comment("line", "x\\"), hard(), a, soft(), b]),
            "| %% x\\\\ a b |\n",
            vec![
                (FIELD, "0/value"),
                (NODE, "1"),
                (FIELD, "2/value"),
                (NODE, "3"),
                (FIELD, "4/value"),
            ],
        ),
    ] {
        lossy(&content, source, &losses)?;
    }
    Ok(())
}

/// The soft break of the second cell is the only loss, whatever the first spelling of the percent signs reads as.
#[test]
fn a_loss_in_another_cell_loses_no_break() -> Result<(), Error> {
    let span = json!({"type": "span", "attrs": {"classes": ["c"]}, "children": [soft()]});
    let cells = [
        json!([text("%%"), hard(), text("b"), hard()]),
        json!([span]),
    ];
    let source = "| \\%%\\ | [ ]{.c} |\n+ b\\  | |\n";
    let lost = "/0/0/0/1/0/0/0";
    check(&[row(&cells)], source, &[(NODE, lost)])
}

/// The blocks of one cell are written as their text, and the mark in the other is still split.
#[test]
fn a_mark_is_split_beside_a_cell_of_blocks() -> Result<(), Error> {
    let mut table = row(&[
        json!([text("x")]),
        json!([strong(&json!([text("a"), hard(), text("b")]))]),
    ]);
    let cell = &mut table["children"][0]["children"][0]["children"][0];
    cell["children"] = json!([
        block("paragraph", &json!([text("x")])),
        block("paragraph", &json!([text("y")])),
    ]);
    check(
        &[table],
        "| x y | *a*\\ |\n+ | *b* |\n",
        &[(NODE, "/0/0/0/0"), (NODE, "/0/0/0/1/0/0")],
    )
}

/// C2-L-020: a record behind a hard break names the first node behind it.
#[test]
fn the_record_behind_a_break_names_the_next_node() {
    let cell = "/children/0/children/0/children/0/children/0/children/0/children";
    for (source, expected) in [
        ("| a\\ |\n+ b |\n", vec![(1, 2, 0)]),
        ("| a\\ |\n+ *b* |\n", vec![(1, 2, 0)]),
        ("| a\\ |\n+ \\ |\n+ b |\n", vec![(1, 2, 0), (2, 3, 0)]),
        ("| a\\ |\n+ b |\n+ c |\n", vec![(1, 2, 0), (2, 2, 2)]),
        ("| a\\ |\n+ HT b |\n\n*[HT]: x\n", vec![(1, 2, 0)]),
        ("| HT |\n+ b |\n\n*[HT]: x\n", vec![(1, 1, 1)]),
    ] {
        let layout = parse_with_layout(source, &ParseOptions::default())
            .unwrap()
            .layout;
        let nodes = layout.as_value()["nodes"].as_array().unwrap().clone();
        let wraps = nodes.iter().find_map(|entry| entry.get("wraps"));
        let expected: Vec<_> = expected
            .iter()
            .map(|(line, child, offset)| json!({"line": line, "path": format!("{cell}/{child}"), "offset": offset}))
            .collect();
        assert_eq!(wraps, Some(&json!(expected)), "{source}");
        assert_eq!(format(source), source);
    }
}

/// C2-L-006: the record of a row behind a hard break is dropped once the break is gone. The row keeps its line count.
#[test]
fn a_record_without_its_break_is_dropped() {
    let parsed = parse_with_layout("| a\\ |\n+ b |\n", &ParseOptions::default()).unwrap();
    let edited = encode_tree(&parsed.tree).replace("\"hard_break\"", "\"code\",\"value\":\"x\"");
    let tree = decode_tree(&edited, &TreeReadOptions::default()).unwrap();
    let mut options = WriteOptions::default();
    options.layout = Some(parsed.layout);
    let written = Carve::new()
        .write_with_diagnostics(&tree, &options)
        .unwrap();
    assert_eq!(written.source, "| a`x`b |\n+ |\n");
    assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
}

#[test]
fn a_recorded_row_ends_the_line_comment_of_the_row_before() {
    let parsed = parse_with_layout("| %% x |\n+ a\\ |\n+ b |\n", &ParseOptions::default()).unwrap();
    let edited = encode_tree(&parsed.tree).replace("\"value\":\"b\"", "\"value\":\"c\"");
    let tree = decode_tree(&edited, &TreeReadOptions::default()).unwrap();
    let mut options = WriteOptions::default();
    options.layout = Some(parsed.layout);
    let written = Carve::new()
        .write_with_diagnostics(&tree, &options)
        .unwrap();
    assert_eq!(written.source, "| %% x |\n+ a\\ |\n+ c |\n");
    assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
}

/// Eight times the breaks of one cell take about eight times as long to write and format.
#[test]
fn a_cell_takes_time_in_step_with_its_breaks() {
    for in_mark in [false, true] {
        let least = |breaks: usize| {
            let mut content: Vec<Value> = (0..breaks).flat_map(|_| [text("a"), hard()]).collect();
            content.push(text("b"));
            let content = if in_mark {
                json!([strong(&json!(content))])
            } else {
                json!(content)
            };
            let tree =
                json!({"type": "document", "astVersion": "3.0", "children": [row(&[content])]});
            let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default()).unwrap();
            let time = || {
                let start = std::time::Instant::now();
                let written = Carve::new()
                    .write_with_diagnostics(&tree, &WriteOptions::default())
                    .unwrap();
                format(&written.source);
                start.elapsed()
            };
            (0..3).map(|_| time()).min().unwrap()
        };
        let (small, large) = (least(500), least(4000));
        assert!(
            large < small * 20,
            "in a mark: {in_mark}, {small:?} {large:?}"
        );
    }
}

/// Every mix of up to four nodes with a hard break reads back.
#[test]
fn every_mix_of_nodes_reads_back() {
    let parts = [
        text("a"),
        hard(),
        code("x"),
        strong(&json!([text("b")])),
        text("*"),
        text("_ "),
    ];
    let twice = |kind: &str, content: &[Value]| {
        content
            .windows(2)
            .any(|pair| pair.iter().all(|node| node["type"] == kind))
    };
    let mut mixes: Vec<Vec<Value>> = vec![Vec::new()];
    let mut count = 0;
    for _ in 0..4 {
        mixes = mixes
            .iter()
            .flat_map(|mix| {
                parts
                    .iter()
                    .map(|part| [&mix[..], std::slice::from_ref(part)].concat())
            })
            .collect();
        for mix in &mixes {
            if !mix.contains(&hard()) || twice("text", mix) || twice("code", mix) {
                continue;
            }
            count += 1;
            let tree = json!({"type": "document", "astVersion": "3.0",
                "children": [row(&[json!(mix), json!([text("c")])])]});
            let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default()).unwrap();
            let written = Carve::new()
                .write_with_diagnostics(&tree, &WriteOptions::default())
                .unwrap();
            assert!(written.diagnostics.is_empty(), "{mix:?}");
            assert_eq!(format(&written.source), written.source, "{mix:?}");
            assert_eq!(rewritten(&written.source), written.source, "{mix:?}");
        }
    }
    assert!(count > 300, "{count}");
}

fn ruby(base: &Value, annotation: &Value) -> Value {
    json!({"type": "ruby", "pairs": [{"type": "ruby_pair", "base": base, "annotation": annotation}]})
}

/// CC-9077 and its siblings (carve#8751).
#[test]
fn a_mark_in_a_ruby_base_is_split() -> Result<(), Error> {
    let (a, b, c) = (text("a"), text("b"), text("c"));
    let broken = strong(&json!([a, hard(), b]));
    let note = json!([c]);
    let base = json!([broken]);
    let first = "0/pairs/0/base/0";
    let split: [(Value, &str, &[&str]); 7] = [
        (
            json!([ruby(&base, &note)]),
            "| *a*\\ |\n+ *b*(c) |\n",
            &["0", first],
        ),
        (
            json!([text("p"), ruby(&base, &note)]),
            "| p{*a*}\\ |\n+ *b*(c) |\n",
            &["1", "1/pairs/0/base/0"],
        ),
        (
            json!([
                text("x "),
                ruby(&json!([text("p"), broken, text("q")]), &note),
                text(" y")
            ]),
            "| x p{*a*}\\ |\n+ {*b*}q(c) y |\n",
            &["1", "1/pairs/0/base/1"],
        ),
        (
            json!([ruby(&json!([ruby(&base, &note)]), &note)]),
            "| *a*\\ |\n+ *b*(c)(c) |\n",
            &["0", first, "0/pairs/0/base/0/pairs/0/base/0"],
        ),
        (
            json!([strong(&json!([ruby(&json!([a, hard(), b]), &note)]))]),
            "| *a\\ b(c)* |\n",
            &["0/0", "0/0/pairs/0/base/1"],
        ),
        (
            json!([ruby(&json!([a]), &base)]),
            "| a(*a\\ b*) |\n",
            &["0", "0/pairs/0/annotation/0/1"],
        ),
        (
            json!([{"type": "ruby", "pairs": [
                {"type": "ruby_pair", "base": [a], "annotation": note},
                {"type": "ruby_pair", "base": base, "annotation": [strong(&json!([text("")]))]},
            ]}]),
            "| a(c)*a*\\ |\n+ *b*() |\n",
            &["0", "0/pairs/1/base/0", "0/pairs/1/annotation/0"],
        ),
    ];
    for (content, source, losses) in split {
        let losses: Vec<_> = losses.iter().map(|at| (NODE, *at)).collect();
        lossy(&content, source, &losses)?;
    }
    Ok(())
}

/// CC-9091 (carve#8751): each part of a split reference keeps the label of the whole link.
#[test]
fn the_parts_of_a_split_reference_name_its_key() -> Result<(), Error> {
    for (form, key, source) in [
        (
            "collapsed",
            "a b",
            "| [a][a b]\\ |\n+ [b][a b] |\n\n[a b]: /u\n",
        ),
        (
            "shortcut",
            "a b",
            "| [a][a b]\\ |\n+ [b][a b] |\n\n[a b]: /u\n",
        ),
        ("full", "k", "| [a][k]\\ |\n+ [b][k] |\n\n[k]: /u\n"),
    ] {
        let link = json!({"type": "link", "key": key, "namespace": "link", "refForm": form, "href": "/u",
            "children": [text("a"), hard(), text("b")]});
        let definition = json!({"type": "link_reference_definition", "key": key, "namespace": "link", "href": "/u"});
        let path = format!("{CELL}0");
        check(
            &[row(&[json!([link])]), definition],
            source,
            &[(NODE, &path)],
        )?;
        assert_eq!(format(source), source);
    }
    Ok(())
}

/// The cell takes the backslash of an escaped pipe (C2-B-169), and a comment or a bracket ends the label.
#[test]
fn a_split_reference_whose_key_has_no_full_form_keeps_its_form() {
    for key in ["a\\|b c", "a %% c", "a]c"] {
        keeps_its_form(key);
    }
}

fn keeps_its_form(key: &str) {
    let link = json!({"type": "link", "key": key, "namespace": "link", "refForm": "collapsed", "href": "/x",
        "children": [text("a|b"), hard(), text("c")]});
    let definition =
        json!({"type": "link_reference_definition", "key": key, "namespace": "link", "href": "/x"});
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [row(&[json!([link])]), definition]});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default()).unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap()
        .source;
    assert!(
        written.starts_with("| [a\\|b][]\\ |\n+ [c][] |\n"),
        "{written}"
    );
}

/// C2-W-069: behind a word character a bare mark cannot open, so the first mark of a ruby base takes braces.
#[test]
fn a_mark_at_the_start_of_a_ruby_base_is_flanked() -> Result<(), Error> {
    let base = json!([strong(&json!([text("a")]))]);
    let content = json!([text("p"), ruby(&base, &json!([text("c")]))]);
    check(
        &[block("paragraph", &content)],
        "p{*a*}(c)\n",
        &[(NODE, "/0/1")],
    )
}

/// C2-I-026: a braced comment leaves the character before it in front of the mark.
#[test]
fn a_ruby_base_behind_a_braced_comment_is_flanked() -> Result<(), Error> {
    let base = json!([strong(&json!([text("z"), hard()]))]);
    let content = json!([
        text("a"),
        comment("braced", "hi"),
        ruby(&base, &json!([text("c")]))
    ]);
    lossy(
        &content,
        "| a{% hi %}{*z*}\\ |\n+ (c) |\n",
        &[(NODE, "2"), (NODE, "2/pairs/0/base/0")],
    )
}

#[test]
fn a_space_at_the_start_of_a_row_in_a_ruby_base_is_reported() -> Result<(), Error> {
    let base = json!([strong(&json!([text("a"), hard()])), text(" z")]);
    lossy(
        &json!([ruby(&base, &json!([text("c")]))]),
        "| *a*\\ |\n+ z(c) |\n",
        &[
            (NODE, "0"),
            (NODE, "0/pairs/0/base/0"),
            (FIELD, "0/pairs/0/base/1/value"),
        ],
    )
}

/// The id of a split mark stands at the first part that is written.
#[test]
fn an_empty_pair_is_no_part_of_a_split_mark() -> Result<(), Error> {
    let empty = block("emphasis", &json!([]));
    let mut mark = strong(&json!([empty, hard(), text("z")]));
    mark["attrs"] = json!({"id": "i"});
    lossy(
        &json!([mark]),
        "| \\ |\n+ *z*{#i} |\n",
        &[(NODE, "0"), (NODE, "0/0")],
    )
}
