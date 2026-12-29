//! C2-W-117: a link, an image, a reference or a definition beside another loss stays what it is, or has a report.
use crate::tree_losses::{FIELD, NODE, block, check, soft, text};
use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn link(href: &str, content: &[Value]) -> Value {
    json!({"type": "link", "href": href, "children": content})
}

fn reference(key: &str, form: &str, href: &str, label: &str) -> Value {
    json!({"type": "link", "key": key, "namespace": "link", "refForm": form, "href": href,
        "children": [text(label)]})
}

fn definition(key: &str, href: &str) -> Value {
    json!({"type": "link_reference_definition", "key": key, "namespace": "link", "href": href})
}

fn image(src: &str, alt: &str) -> Value {
    json!({"type": "image", "src": src, "alt": alt})
}

fn footnote(key: &str) -> Value {
    let body = block("paragraph", &json!([text("fn")]));
    json!({"type": "footnote", "key": key, "namespace": "footnote", "children": [body]})
}

fn paragraph(nodes: &[Value]) -> Value {
    block("paragraph", &json!(nodes))
}

/// The paragraph `a`, `b` as code spans with `behind`.
fn lossy(behind: &[Value]) -> Value {
    let mut nodes = vec![code("a"), code("b")];
    nodes.extend_from_slice(behind);
    paragraph(&nodes)
}

const SECOND: [(&str, &str); 1] = [(NODE, "/0/1")];

/// carve#8945, CC-9495 and CC-9496.
#[test]
fn a_link_behind_a_text_that_ends_in_a_label_stays() -> Result<(), Error> {
    let ok = link("legit", &[text("OK")]);
    check(
        &[lossy(&[text("[z][a]"), ok.clone()])],
        "`ab`\\[z]\\[a][OK](legit)\n",
        &SECOND,
    )?;
    let shortcut = reference("OK", "shortcut", "u", "OK");
    check(
        &[lossy(&[text("[z][a]"), shortcut]), definition("OK", "u")],
        "`ab`\\[z]\\[a][OK]\n\n[OK]: u\n",
        &SECOND,
    )?;
    let picture = image("pic", "i");
    check(
        &[lossy(&[text("[z][a]"), link("legit", &[picture])])],
        "`ab`\\[z]\\[a][![i](pic)](legit)\n",
        &SECOND,
    )?;
    // In a container and behind a run of three spans.
    let run = [code("a"), code("b"), code("c"), text("[z][a]"), ok];
    check(
        &[block("block_quote", &json!([paragraph(&run)]))],
        "> `abc`\\[z]\\[a][OK](legit)\n",
        &[(NODE, "/0/0/1"), (NODE, "/0/0/2")],
    )
}

/// carve#8940, CC-9497 and CC-9498.
#[test]
fn an_image_and_a_definition_with_the_target_of_a_text_stay() -> Result<(), Error> {
    check(
        &[lossy(&[text("[[z](u)"), image("u", "")])],
        "`ab`\\[\\[z](u)![](u)\n",
        &SECOND,
    )?;
    let ok = reference("r", "full", "u", "OK");
    let nested = text("![![![![z](u)](u)](u)](u)");
    check(
        &[
            paragraph(&[ok, code("a"), code("b"), nested]),
            definition("r", "u"),
        ],
        "[OK][r]`ab`!\\[!\\[!\\[!\\[z](u)](u)](u)](u)\n\n[r]: u\n",
        &[(NODE, "/0/2")],
    )
}

/// carve#8941, CC-9499 and CC-9500.
#[test]
fn a_link_whose_text_holds_a_label_and_a_bracket_stays() -> Result<(), Error> {
    let held = link("legit", &[text("[^q] ]")]);
    check(
        &[lossy(std::slice::from_ref(&held)), footnote("q")],
        "`ab`[\\[^q\\] \\]](legit)\n\n[^q]: fn\n",
        &SECOND,
    )?;
    let nested = text("![![![![z](u)](u)](u)](u)");
    check(
        &[
            paragraph(&[nested, code("a"), code("b"), held]),
            footnote("q"),
        ],
        "!\\[!\\[!\\[!\\[z](u)](u)](u)](u)`ab`[\\[^q\\] \\]](legit)\n\n[^q]: fn\n",
        &[(NODE, "/0/2")],
    )
}

/// The attributes of the last span stand behind the joined one, so they are part of its loss.
#[test]
fn a_run_whose_last_span_has_attributes_keeps_the_link() -> Result<(), Error> {
    let last = json!({"type": "code", "value": "b", "attrs": {"id": "x"}});
    let ok = link("legit", &[text("OK")]);
    check(
        &[paragraph(&[code("a"), last, text("[z][a]"), ok])],
        "`ab`{#x}\\[z]\\[a][OK](legit)\n",
        &SECOND,
    )
}

/// CC-9501: no source holds the link, so it is reported at its own path beside the span.
#[test]
fn a_link_without_a_spelling_has_a_report_beside_another_loss() -> Result<(), Error> {
    check(
        &[paragraph(&[
            link("u v", &[text("c")]),
            code("a"),
            code("b"),
        ])],
        "[c](u v)`ab`\n",
        &[(NODE, "/0/0"), (NODE, "/0/2")],
    )
}

/// A link that reads back has no report of its own, whatever stands in it or beside it.
#[test]
fn a_link_that_reads_back_has_no_report() -> Result<(), Error> {
    let spans = [code("a"), code("b")];
    check(
        &[paragraph(&[link("u", &spans)])],
        "[`ab`](u)\n",
        &[(NODE, "/0/0/1")],
    )?;
    let ok = link("u", &[text("OK")]);
    check(
        &[lossy(&[ok.clone(), text(" "), ok])],
        "`ab`[OK](u) [OK](u)\n",
        &SECOND,
    )?;
    check(
        &[
            paragraph(&[text(" x")]),
            paragraph(&[link("u", &[text("a\u{A0}b")])]),
        ],
        " x\n\n[a\u{A0}b](u)\n",
        &[(FIELD, "/0/0/value")],
    )
}

/// The attributes of the last span keep the reports of their own losses.
#[test]
fn a_lost_value_in_the_attributes_of_a_run_has_a_report() -> Result<(), Error> {
    let last = json!({"type": "code", "value": "b", "attrs": {"keyValues": [["k", "a\nb"]]}});
    let ok = link("legit", &[text("OK")]);
    check(
        &[paragraph(&[code("a"), last, text("[z][a]"), ok])],
        "`ab`{k=\"a b\"}\\[z]\\[a][OK](legit)\n",
        &[(NODE, "/0/1"), (FIELD, "/0/1/attrs/keyValues/0/1")],
    )
}

/// A shortcut that a label in front of it makes a full reference is not the same link.
#[test]
fn a_reference_keeps_its_form() -> Result<(), Error> {
    let shortcut = reference("ok", "shortcut", "u", "ok");
    check(
        &[lossy(&[text("[z][ok]"), shortcut]), definition("ok", "u")],
        "`ab`\\[z]\\[ok][ok]\n\n[ok]: u\n",
        &SECOND,
    )
}

/// CC-9518 and CC-9519: a text that ends the block is one more loss, and an extension holds the link.
#[test]
fn a_link_stays_beside_a_line_feed_and_in_an_extension() -> Result<(), Error> {
    let ok = link("legit", &[text("OK")]);
    let nodes = [
        text("[z][a]"),
        ok.clone(),
        text(" and "),
        ok,
        text("a\n\nb"),
    ];
    check(
        &[lossy(&nodes)],
        "`ab`\\[z]\\[a][OK](legit) and [OK](legit)a\n\nb\n",
        &[(NODE, "/0/1"), (FIELD, "/0/6/value")],
    )?;
    let ok = link("legit", &[text("OK")]);
    let held = [code("a"), code("b"), text("[z][a]"), ok.clone()];
    let wiki = json!({"type": "inline_extension", "name": "wiki", "children": held});
    check(
        &[paragraph(&[wiki])],
        ":wiki[`ab`\\[z\\]\\[a\\][OK](legit)]\n",
        &[(NODE, "/0/0/1")],
    )?;
    // The escapes that the lines behind a line feed need stay too.
    check(
        &[paragraph(&[text("[z][a]"), ok, text("a\n\n- b")])],
        "\\[z]\\[a][OK](legit)a\n\n\\- b\n",
        &[(FIELD, "/0/2/value")],
    )
}

/// The repair behind a line feed takes no report away, and works in a quote.
#[test]
fn the_other_losses_beside_a_line_feed_keep_their_reports() -> Result<(), Error> {
    let ok = link("legit", &[text("OK")]);
    check(
        &[paragraph(&[
            text("[z][a]"),
            ok.clone(),
            soft(),
            text("\nb"),
        ])],
        "\\[z]\\[a][OK](legit)\n\nb\n",
        &[(FIELD, "/0/3/value")],
    )?;
    let nodes = [text("[z][a]"), ok.clone(), text("a\n\n"), text(" b")];
    check(
        &[lossy(&nodes)],
        "`ab`\\[z]\\[a][OK](legit)a\n\n b\n",
        &[(NODE, "/0/1"), (FIELD, "/0/4/value"), (FIELD, "/0/5/value")],
    )?;
    let quote = block("block_quote", &json!([paragraph(&[text("x\n y")])]));
    check(
        &[paragraph(&[text("[z][a]"), ok, text("a\n\nb")]), quote],
        "\\[z]\\[a][OK](legit)a\n\nb\n\n> x\n>  y\n",
        &[(FIELD, "/0/2/value"), (FIELD, "/1/0/0/value")],
    )
}

/// Of three equal links the one that stays has no report.
#[test]
fn the_lost_one_of_equal_links_has_the_report() -> Result<(), Error> {
    let ok = link("legit", &[text("OK")]);
    // No escape is found beside a joined span with a blank line.
    let nodes = [
        code("a"),
        code("x\n\ny"),
        text("[z][a]"),
        ok.clone(),
        text("c"),
    ];
    let lost = paragraph(&nodes);
    check(
        &[lost.clone(), paragraph(&[ok]), lost],
        "`ax  y`\\[z][a][OK](legit)c\n\n[OK](legit)\n\n`ax  y`\\[z][a][OK](legit)c\n",
        &[
            (NODE, "/0/1"),
            (NODE, "/0/3"),
            (NODE, "/2/1"),
            (NODE, "/2/3"),
        ],
    )
}

/// Two equal links between equal words: both stay, and a line feed in a joined span is no hindrance.
#[test]
fn equal_links_stay_beside_a_span_with_a_line_feed() -> Result<(), Error> {
    let ok = link("u", &[text("ok")]);
    let words = text("123456za");
    let nodes = [
        code("a\nb"),
        code("b"),
        text("123456[z][a]"),
        ok.clone(),
        words.clone(),
        ok,
        words,
    ];
    check(
        &[paragraph(&nodes)],
        "`a\nbb`123456\\[z]\\[a][ok](u)123456za[ok](u)123456za\n",
        &SECOND,
    )
}

/// The layout of a tree follows its nodes to the joined tree.
#[test]
fn a_layout_keeps_the_link_too() -> Result<(), Error> {
    let ok = link("legit", &[text("OK")]);
    let tree = json!({"type": "document", "astVersion": "3.0",
        "children": [lossy(&[text("[z][a]"), ok])]});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let mut options = WriteOptions::default();
    let read = carve::api::parse_with_layout("", &carve::api::ParseOptions::default())?;
    options.layout = Some(read.layout);
    let written = Carve::new().write_with_diagnostics(&tree, &options)?;
    assert_eq!(written.source, "`ab`\\[z]\\[a][OK](legit)\n");
    Ok(())
}
