//! C2-W-117: a link beside a copied citation is kept by a backslash in front of the citation, or has a report
//! (carve#8957). CC-9534 and CC-9535 are the first two shapes.
use crate::tree_losses::{FIELD, NODE, block, check, text};
use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

const NESTED: &str = r"[@k, \] [OK](ka)]";

/// A citation group, which no source reads back as.
fn cited(raw: &str) -> Value {
    let citation = json!({"type": "citation", "key": "j", "namespace": "citation"});
    json!({"type": "citation_group", "raw": raw, "children": [citation]})
}

fn link(href: &str) -> Value {
    named(href, "OK")
}

fn named(href: &str, label: &str) -> Value {
    json!({"type": "link", "href": href, "children": [text(label)]})
}

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn reference(form: &str, label: &str) -> Value {
    json!({"type": "link", "key": "r", "namespace": "link", "refForm": form, "href": "u",
        "children": [text(label)]})
}

fn definition() -> Value {
    json!({"type": "link_reference_definition", "key": "r", "namespace": "link", "href": "u"})
}

fn span(nodes: &[Value]) -> Value {
    json!({"type": "span", "attrs": {"classes": ["s"]}, "children": nodes})
}

fn paragraph(nodes: &[Value]) -> Value {
    block("paragraph", &json!(nodes))
}

/// Checks a paragraph of `nodes`, whose write reports the nodes at `lost` as a whole.
fn check_line(nodes: &[Value], source: &str, lost: &[&str]) -> Result<(), Error> {
    let losses: Vec<_> = lost.iter().map(|path| (NODE, *path)).collect();
    check(&[paragraph(nodes)], &format!("{source}\n"), &losses)
}

/// The source of the document `blocks` and the paths of its losses.
fn write(blocks: &[Value]) -> Result<(String, Vec<String>), Error> {
    let tree = json!({"type": "document", "astVersion": "3.0", "children": blocks});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let losses = written.diagnostics.iter();
    let paths = losses.map(|loss| loss.path.clone().unwrap_or_default());
    let paths = paths.map(|path| path.replace("/children/", "/"));
    Ok((written.source, paths.collect()))
}

#[test]
fn a_link_behind_a_citation_stays() -> Result<(), Error> {
    let ka = || link("ka");
    let escaped = format!(r"\{NESTED}[OK](ka)");
    check_line(&[cited(NESTED), ka()], &escaped, &["/0/0"])?;
    check_line(&[cited("[@k]"), ka()], r"\[@k][OK](ka)", &["/0/0"])?;
    let balanced = [cited("[@k, [OK](ka)]"), ka()];
    check_line(&balanced, r"\[@k, [OK](ka)][OK](ka)", &["/0/0"])?;
    let two = [cited("[@k]"), ka(), ka()];
    check_line(&two, r"\[@k][OK](ka)[OK](ka)", &["/0/0"])?;
    let between = [ka(), cited(NESTED), ka()];
    check_line(&between, &format!("[OK](ka){escaped}"), &["/0/1"])?;
    // A closing bracket in a code span or an autolink closes nothing.
    let in_code = [cited("[@k, `]`]"), ka()];
    check_line(&in_code, r"\[@k, `]`][OK](ka)", &["/0/0"])?;
    let in_address = [cited("[@k, <http://a.b/]>]"), ka()];
    check_line(&in_address, r"\[@k, <http://a.b/]>][OK](ka)", &["/0/0"])
}

#[test]
fn the_citation_with_the_open_bracket_takes_the_backslash() -> Result<(), Error> {
    let ka = || link("ka");
    let two = [cited("[@k]"), cited("[@k]"), ka()];
    check_line(&two, r"[@k]\[@k][OK](ka)", &["/0/0", "/0/1"])?;
    let nested = [cited(NESTED), cited(NESTED), ka()];
    let source = format!(r"{NESTED}\{NESTED}[OK](ka)");
    check_line(&nested, &source, &["/0/0", "/0/1"])?;
    let split = [cited("[@k, "), cited("a]"), ka()];
    check_line(&split, r"\[@k, a][OK](ka)", &["/0/0", "/0/1"])?;
    let empty = block("emphasis", &json!([]));
    let around = [cited(r"[@k, \] [OK]"), empty, cited("(ka)]"), ka()];
    let source = r"\[@k, \] [OK]\(ka)][OK](ka)";
    check_line(&around, source, &["/0/0", "/0/1", "/0/2"])?;
    let wrapped = [block("small_caps", &json!([cited("[@k]")])), ka()];
    check_line(&wrapped, r"\[@k][OK](ka)", &["/0/0", "/0/0/0"])
}

#[test]
fn a_shortcut_in_front_of_a_citation_stays() -> Result<(), Error> {
    let line = paragraph(&[reference("shortcut", "r"), cited("[x]")]);
    let source = "[r]\\[x]\n\n[r]: u\n";
    check(&[line, definition()], source, &[(NODE, "/0/1")])
}

#[test]
fn a_citation_that_takes_no_link_gets_no_backslash() -> Result<(), Error> {
    let ka = || link("ka");
    let apart = [cited("[@k]"), text("x"), ka()];
    check_line(&apart, "[@k]x[OK](ka)", &["/0/0"])?;
    check_line(&[ka(), cited("[@k]")], "[OK](ka)[@k]", &["/0/1"])?;
    check_line(&[cited("[@k](u)"), ka()], "[@k](u)[OK](ka)", &["/0/0"])
}

#[test]
fn a_link_that_no_spelling_keeps_has_a_report() -> Result<(), Error> {
    let ka = || link("ka");
    let held = [span(&[cited(NESTED), ka()])];
    let source = format!("[{NESTED}[OK](ka)]{{.s}}");
    check_line(&held, &source, &["/0/0/0", "/0/0/1"])?;
    let behind = [cited("see [@k]"), ka()];
    check_line(&behind, "see [@k][OK](ka)", &["/0/0", "/0/1"])?;
    let slash = [cited(r"[@k]\"), ka()];
    check_line(&slash, r"[@k]\[OK](ka)", &["/0/0", "/0/1"])?;
    // The text and the letters around the lost link are those of the copied one.
    let twin = [
        text("OKOKOKOK"),
        cited("see [[OK](ka)]"),
        ka(),
        text("kakakaka"),
    ];
    let source = "OKOKOKOKsee [[OK](ka)][OK](ka)kakakaka";
    check_line(&twin, source, &["/0/1", "/0/2"])
}

#[test]
fn the_links_beside_one_that_no_spelling_keeps_stay() -> Result<(), Error> {
    let good = || paragraph(&[cited("[@k]"), link("ka")]);
    let bad = paragraph(&[cited("see [@k]"), link("kb")]);
    let source = "\\[@k][OK](ka)\n\nsee [@k][OK](kb)\n\n\\[@k][OK](ka)\n";
    let losses = ["/0/0", "/1/0", "/1/1", "/2/0"].map(|path| (NODE, path));
    check(&[good(), bad, good()], source, &losses)
}

#[test]
fn a_link_stays_beside_joined_code_spans() -> Result<(), Error> {
    let behind = [code("a"), code("a"), text("x"), link("kb")];
    let nodes = [vec![cited("[@k]"), link("ka")], behind.to_vec()].concat();
    let source = r"\[@k][OK](ka)`aa`x[OK](kb)";
    check_line(&nodes, source, &["/0/0", "/0/3"])
}

/// Where the source of a citation stands in something else, it is not taken for the citation.
#[test]
fn a_node_that_holds_the_source_of_a_later_citation_has_no_report() -> Result<(), Error> {
    let image = json!({"type": "image", "src": "i", "alt": "x", "tooltip": "see [@k]!"});
    let titled =
        json!({"type": "link", "href": "z", "tooltip": "see [@k]!", "children": [text("t")]});
    let attributed = json!({"type": "link", "href": "z", "children": [text("t")],
        "attrs": {"keyValues": [["title", "[@k](u)"]]}});
    for (node, raw) in [
        (titled, "see [@k]!"),
        (image, "see [@k]!"),
        (attributed, "[@k](u)"),
    ] {
        let line = paragraph(&[node, text(" "), cited(raw)]);
        let (source, losses) = write(&[line, definition()])?;
        assert_eq!(losses, ["/0/2"], "{source}");
    }
    let line = paragraph(&[text("see "), cited("[r]: x")]);
    assert_eq!(write(&[line, definition()])?.1, ["/0/1"]);
    Ok(())
}

/// The first reference reads back in another form. The target of the second one is no part of it.
#[test]
fn a_reference_that_changes_its_form_keeps_its_own_report() -> Result<(), Error> {
    let two = [reference("shortcut", "r"), reference("collapsed", "r")];
    let blocks = [
        paragraph(&[cited("[x](kz)")]),
        paragraph(&two),
        definition(),
    ];
    let losses = [(NODE, "/0/0"), (FIELD, "/1/0/refForm"), (NODE, "/1/1")];
    check(&blocks, "[x](kz)\n\n[r][r][]\n\n[r]: u\n", &losses)
}

/// The other citation gives a reference with the label that the first one takes in.
#[test]
fn a_reference_of_another_citation_changes_nothing() -> Result<(), Error> {
    let line = paragraph(&[cited("![r]"), link("ka")]);
    let blocks = [
        line,
        paragraph(&[text("a "), cited("![x][r]")]),
        definition(),
    ];
    let source = "!\\[r][OK](ka)\n\na ![x][r]\n\n[r]: u\n";
    check(&blocks, source, &[(NODE, "/0/0"), (NODE, "/1/1")])
}

/// Behind the backslash the label in the citation gives a reference, which costs no other link.
#[test]
fn a_label_in_an_escaped_citation_costs_no_later_link() -> Result<(), Error> {
    let first = paragraph(&[cited("[[r]]"), link("ka"), link("kb")]);
    let blocks = [
        first,
        paragraph(&[reference("collapsed", "r")]),
        definition(),
    ];
    let source = "\\[[r]][OK](ka)[OK](kb)\n\n[r][]\n\n[r]: u\n";
    check(&blocks, source, &[(NODE, "/0/0")])?;
    let held = span(&[link("kc"), code("c")]);
    let line = [cited("[@k, [r]]"), link("ka"), link("kb"), held];
    let source = "\\[@k, [r]][OK](ka)[OK](kb)[[OK](kc)`c`]{.s}\n\n[r]: u\n";
    check(&[paragraph(&line), definition()], source, &[(NODE, "/0/0")])?;
    let line = [cited("[@k, [r]]"), reference("shortcut", "r")];
    let source = "\\[@k, [r]][r]\n\n[r]: u\n";
    check(&[paragraph(&line), definition()], source, &[(NODE, "/0/0")])
}

/// The backslash is one of the citation itself, and the reference stands behind that group.
#[test]
fn a_citation_with_its_own_backslash_costs_no_link() -> Result<(), Error> {
    for raw in [
        "\\[a] [z][r]",
        "\\[r] [z][r]",
        "\\[r] ![z][r]",
        "\\[r] [r][]",
    ] {
        let blocks = [
            paragraph(&[link("ka")]),
            paragraph(&[cited(raw)]),
            definition(),
        ];
        let source = format!("[OK](ka)\n\n{raw}\n\n[r]: u\n");
        check(&blocks, &source, &[(NODE, "/1/0")])?;
    }
    Ok(())
}

/// What a citation takes in is not only links.
#[test]
fn a_span_behind_a_citation_stays() -> Result<(), Error> {
    let image = json!({"type": "image", "src": "ka", "alt": "OK"});
    let line = [cited("[r]"), span(&[code("c"), image]), cited("[x][r]")];
    let source = "\\[r][`c`![OK](ka)]{.s}[x][r]\n\n[r]: u\n";
    check(
        &[paragraph(&line), definition()],
        source,
        &[(NODE, "/0/0"), (NODE, "/0/2")],
    )
}

/// The text would give the citation a label and be gone without a report.
#[test]
fn a_text_that_spells_a_label_behind_a_citation_stays_text() -> Result<(), Error> {
    for raw in ["[r]", "[@k]", "[@k, [r]]"] {
        let line = paragraph(&[cited(raw), text("[r]")]);
        let source = format!("{raw}\\[r]\n\n[r]: u\n");
        check(&[line, definition()], &source, &[(NODE, "/0/0")])?;
    }
    Ok(())
}

#[test]
fn a_reference_behind_a_citation_keeps_its_form() -> Result<(), Error> {
    let line = paragraph(&[cited("[r]"), reference("collapsed", "r")]);
    check(
        &[line, definition()],
        "\\[r][r][]\n\n[r]: u\n",
        &[(NODE, "/0/0")],
    )
}

#[test]
fn an_autolink_that_starts_like_a_later_citation_has_no_report() -> Result<(), Error> {
    let autolink = json!({"type": "autolink", "href": "https://e.x"});
    let line = [autolink, text(" "), cited("<https:")];
    check_line(&line, "<https://e.x> <https:", &["/0/2"])
}

/// The backslash goes in front of the citation only, though a link beside it has the same label.
#[test]
fn an_escaped_citation_keeps_the_rest_of_its_source() -> Result<(), Error> {
    let raw = "[@k, [OK](ka)]";
    let line = [
        named("a", "z"),
        cited(raw),
        link("ka"),
        named("ka", "m"),
        text(" @k"),
    ];
    let source = r"[z](a)\[@k, [OK](ka)][OK](ka)[m](ka) \@k";
    check_line(&line, source, &["/0/1"])
}

/// A copied source that opens a comment, or takes a backslash, does not move the places behind it.
#[test]
fn a_later_paragraph_has_no_report() -> Result<(), Error> {
    for (raw, kept, behind) in [
        ("%% [OK](ka)", link("ka"), link("ka")),
        ("[r]: x", link("kb"), reference("shortcut", "r")),
    ] {
        let first = paragraph(&[cited(raw), kept]);
        let (source, losses) = write(&[first, paragraph(&[behind]), definition()])?;
        assert!(
            losses.iter().all(|path| path.starts_with("/0")),
            "{source}{losses:?}"
        );
    }
    Ok(())
}

#[test]
fn a_reported_attribute_moves_no_place() -> Result<(), Error> {
    let lossy = json!({"type": "text", "value": "q", "attrs": {"classes": ["zed"]}});
    let line = [
        named("ka", "one"),
        text(" "),
        cited("[@k, [OK](ka)]"),
        text(" zed "),
        named("ka", "two"),
    ];
    let source = "q\n\n[one](ka) [@k, [OK](ka)] zed [two](ka)\n";
    let losses = [(FIELD, "/0/0/attrs"), (NODE, "/1/2")];
    check(&[paragraph(&[lossy]), paragraph(&line)], source, &losses)
}
