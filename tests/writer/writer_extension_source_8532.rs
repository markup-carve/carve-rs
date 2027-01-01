//! C2-X-023, C2-X-049, C2-W-006: an inline extension is written as its source only where that form reads back at its
//! place in the output, and otherwise as its fallback.

use crate::tree_losses::beside_the_list;
use carve::api::{self, Carve, TreeReadOptions, WriteOptions};
use serde_json::{Value, json};

type Failure = Box<dyn std::error::Error>;

fn text(value: &str) -> Value {
    json!({"type": "text", "value": value})
}

fn wiki(fallback: &Value) -> Value {
    json!({"type": "inline_extension", "name": "carve.wiki", "version": "1", "props": {"target": "a"},
        "children": [], "fallback": fallback, "source": {"form": "inline", "name": "wiki", "body": "a"}})
}

/// Writes one paragraph and checks the source and the paths of its losses below that paragraph.
fn check(
    children: &Value,
    extensions: &[&str],
    source: &str,
    losses: &[&str],
) -> Result<(), Failure> {
    let paragraph = json!([{"type": "paragraph", "children": children}]);
    check_blocks(&paragraph, extensions, source, losses)
}

/// Like `check`, for the blocks of a document.
fn check_blocks(
    blocks: &Value,
    extensions: &[&str],
    source: &str,
    losses: &[&str],
) -> Result<(), Failure> {
    let document = json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": "carve.wiki", "version": "1", "required": false, "slots": []}],
        "children": blocks});
    let tree = api::decode_tree(&document.to_string(), &TreeReadOptions::default())?;
    let mut options = WriteOptions::default();
    for name in extensions {
        options.extensions.push(name.parse()?);
    }
    let written = Carve::new().write_with_diagnostics(&tree, &options)?;
    let found = beside_the_list(&written.diagnostics)
        .into_iter()
        .map(|loss| {
            let path = loss.path.as_deref().unwrap_or("");
            let below = path.strip_prefix("/children/0/children/").unwrap_or(path);
            format!("{} {below}", loss.code)
        });
    let found: Vec<String> = found.collect();
    assert_eq!(
        (written.source.as_str(), &found[..]),
        (
            source,
            &losses.iter().map(ToString::to_string).collect::<Vec<_>>()[..]
        )
    );
    Ok(())
}

const LOST: &str = "structure-unspellable 1";

#[test]
fn a_source_behind_a_letter_gives_the_fallback() -> Result<(), Failure> {
    let different = wiki(&json!([text("different")]));
    // CC-8566
    check(
        &json!([text("A"), different, text("B")]),
        &[],
        "AdifferentB\n",
        &[LOST],
    )?;
    // CC-8568
    check(
        &json!([text("A"), wiki(&json!([text("a")]))]),
        &["carve.wiki"],
        "Aa\n",
        &[LOST],
    )?;
    // CC-8567
    check(&json!([text("A:"), different]), &[], "A\\::wiki[a]\n", &[])?;
    check(&json!([text("1"), wiki(&json!([]))]), &[], "1\n", &[LOST])?;
    let strong = json!({"type": "strong", "children": [text("A"), different]});
    check(
        &json!([strong]),
        &[],
        "*Adifferent*\n",
        &["structure-unspellable 0/children/1"],
    )
}

#[test]
fn a_written_fallback_reports_its_own_field() -> Result<(), Failure> {
    // CC-8563
    let german = json!({"type": "text", "value": "different", "lang": "de"});
    let children = json!([text("A"), wiki(&json!([german])), text("B")]);
    let field = "field-unspellable 1/fallback/0/lang";
    check(&children, &[], "AdifferentB\n", &[LOST, field])
}

#[test]
fn each_source_is_tested_beside_the_fallback_before_it() -> Result<(), Failure> {
    let word = wiki(&json!([text("x")]));
    let second = "structure-unspellable 2";
    check(
        &json!([text("A"), word, word]),
        &[],
        "Axx\n",
        &[LOST, second],
    )?;
    let spaced = wiki(&json!([text("x ")]));
    check(
        &json!([text("A"), spaced, word]),
        &[],
        "Ax :wiki[a]\n",
        &[LOST],
    )?;
    check(&json!([word, word]), &[], ":wiki[a]:wiki[a]\n", &[])
}

#[test]
fn a_long_chain_of_glued_sources_gives_every_fallback() -> Result<(), Failure> {
    // C2-I-129: the closing colon of a symbol takes no backslash.
    let symbol = wiki(&json!([{"type": "symbol", "name": "x"}]));
    let mut children = vec![text("A")];
    children.extend(std::iter::repeat_n(symbol, 20));
    let losses: Vec<String> = (1..=20)
        .map(|at| format!("structure-unspellable {at}"))
        .collect();
    let mut losses: Vec<&str> = losses.iter().map(String::as_str).collect();
    // The first symbol stands behind a letter and is text too.
    losses.insert(1, "structure-unspellable 1/fallback/0");
    check(
        &json!(children),
        &[],
        &format!("A{}\n", ":x:".repeat(20)),
        &losses,
    )
}

#[test]
fn another_loss_of_the_paragraph_hides_no_source() -> Result<(), Failure> {
    let blank = "field-unspellable 0/value";
    let link = json!({"type": "link", "href": "/u", "children": [text("q")]});
    let comment = json!({"type": "comment", "form": "braced", "value": " n "});
    let a = wiki(&json!([text("a")]));
    let children = json!([text(" "), link, text("1"), a, comment]);
    check(
        &children,
        &[],
        " [q](/u)1a{%  n  %}\n",
        &[blank, "structure-unspellable 3"],
    )?;
    let children = json!([text(" "), {"type": "link", "href": "/u", "children": [text("x:"), a]}]);
    check(&children, &[], " [x\\::wiki[a]](/u)\n", &[blank])
}

#[test]
fn a_source_sees_the_text_through_comments_and_wrappers() -> Result<(), Failure> {
    let second = "structure-unspellable 2";
    let comment = json!({"type": "comment", "form": "braced", "value": " n "});
    let (x, y) = (wiki(&json!([text("x")])), wiki(&json!([text("y")])));
    // C2-I-026: a braced comment counts as nothing for its neighbors.
    check(
        &json!([text("A"), comment, x]),
        &[],
        "A{%  n  %}x\n",
        &[second],
    )?;
    let small = json!({"type": "small_caps", "children": [x]});
    check(
        &json!([text("A"), small]),
        &[],
        "Ax\n",
        &[LOST, "structure-unspellable 1/children/0"],
    )?;
    // C2-I-129: the colon at the end of a written fallback takes the backslash.
    let colon = wiki(&json!([text("x:")]));
    check(
        &json!([text("A"), colon, y]),
        &[],
        "Ax\\::wiki[a]\n",
        &[LOST],
    )?;
    let symbol = json!({"type": "symbol", "name": "x"});
    check(&json!([symbol, y]), &[], ":x:y\n", &[LOST])
}

#[test]
fn a_repair_of_the_paragraph_closes_no_source() -> Result<(), Failure> {
    let strong = json!({"type": "strong", "children": [text("[")]});
    let span = json!({"type": "span", "attrs": {"classes": ["s"]}, "children": [wiki(&json!([])), text("{.k}]")]});
    check(
        &json!([strong, span]),
        &[],
        "*\\[*[:wiki[a]\\{.k}\\]]{.s}\n",
        &[],
    )
}

#[test]
fn a_written_fallback_is_escaped_like_text_of_the_paragraph() -> Result<(), Failure> {
    let link = json!({"type": "link", "href": "/p", "children": [text("y")]});
    check(
        &json!([text("A"), wiki(&json!([text("!")])), link]),
        &[],
        "A\\![y](/p)\n",
        &[LOST],
    )?;
    let literal = wiki(&json!([text("[x](/url)")]));
    check(&json!([text("A"), literal]), &[], "A\\[x](/url)\n", &[LOST])?;
    check(
        &json!([text("("), literal]),
        &["carve.wiki"],
        "(\\[x](/url)\n",
        &[LOST],
    )
}

#[test]
fn a_line_comment_and_a_ruby_base_close_a_source() -> Result<(), Failure> {
    let other = wiki(&json!([text("other")]));
    let comment = json!({"type": "comment", "form": "line", "value": "note!"});
    let value = "field-unspellable 1/value";
    check(
        &json!([text("A"), comment, other]),
        &[],
        "A %% note!other\n",
        &[
            value,
            "structure-unspellable 2",
            "field-unspellable 2/fallback/0/value",
        ],
    )?;
    let ruby = json!({"type": "ruby", "pairs": [{"type": "ruby_pair", "base": [other], "annotation": [text("y")]}]});
    check(
        &json!([text("A"), ruby]),
        &[],
        "Aother(y)\n",
        &[LOST, "structure-unspellable 1/pairs/0/base/0"],
    )
}

#[test]
fn a_lost_fallback_keeps_the_loss_of_its_extension() -> Result<(), Failure> {
    let german = json!({"type": "text", "value": "x", "lang": "de"});
    let small = wiki(&json!([{"type": "small_caps", "children": [german]}]));
    let losses = [
        LOST,
        "structure-unspellable 1/fallback/0",
        "field-unspellable 1/fallback/0/children/0/lang",
    ];
    check(&json!([text("A"), small]), &[], "Ax\n", &losses)
}

#[test]
fn a_line_comment_ends_with_its_line_and_reaches_into_marks() -> Result<(), Failure> {
    let y = wiki(&json!([text("y")]));
    let comment = |value: &str| json!({"type": "comment", "form": "line", "value": value});
    let strong = |children: Value| json!({"type": "strong", "children": children});
    check(
        &json!([text("A"), comment("note\n"), y]),
        &[],
        "A %% note y\n",
        &[
            "field-unspellable 1/value",
            "structure-unspellable 2",
            "field-unspellable 2/fallback/0/value",
        ],
    )?;
    // C2-I-023: directly after an opener `%%` is text, so the writer puts a space before the comment.
    check(
        &json!([strong(json!([comment(" x "), text(" "), y]))]),
        &[],
        "{* %%  x y*}\n",
        &[
            "structure-unspellable 0",
            "field-unspellable 0/children/0/value",
            "field-unspellable 0/children/1/value",
            "structure-unspellable 0/children/2",
            "field-unspellable 0/children/2/fallback/0/value",
        ],
    )?;
    check(
        &json!([text("A"), comment("x!"), strong(json!([y]))]),
        &[],
        "A %% x!*y*\n",
        &[
            "field-unspellable 1/value",
            "structure-unspellable 2",
            "structure-unspellable 2/children/0",
            "field-unspellable 2/children/0/fallback/0/value",
        ],
    )
}

#[test]
fn a_colon_before_an_empty_mark_takes_the_backslash() -> Result<(), Failure> {
    let empty = json!({"type": "strong", "children": []});
    let y = wiki(&json!([text("y")]));
    check(
        &json!([text("A"), wiki(&json!([text("x:"), empty])), y]),
        &[],
        "Ax\\::wiki[a]\n",
        &[LOST, "structure-unspellable 1/fallback/1"],
    )
}

#[test]
fn a_line_comment_stays_within_its_paragraph_and_line_block() -> Result<(), Failure> {
    let y = wiki(&json!([text("y")]));
    let comment = |value: &str| json!({"type": "comment", "form": "line", "value": value});
    let paragraph = |children: Value| json!({"type": "paragraph", "children": children});
    let value = "field-unspellable 1/value";
    let hard = |children: Value| json!({"type": "div", "attrs": {"classes": ["hardbreaks"]}, "children": children});
    let commented = paragraph(json!([text("A"), comment("x!"), y, text("b")]));
    check_blocks(
        &json!([hard(json!([commented, paragraph(json!([y]))]))]),
        &[],
        "::: \\\nA %% x!yb\n\n:wiki[a]\n:::\n",
        &[
            "field-unspellable 0/children/1/value",
            "structure-unspellable 0/children/2",
            "field-unspellable 0/children/2/fallback/0/value",
            "field-unspellable 0/children/3/value",
        ],
    )?;
    let line = json!({"type": "line", "children": [comment(" x "), text(" "), y]});
    check_blocks(
        &json!([{"type": "line_block", "children": [line]}]),
        &[],
        "::: |\n :wiki[a]\n:::\n",
        &["structure-unspellable 0/children/0"],
    )?;
    // A line ending in the value is written as a space, so the comment goes on.
    for (last, source) in [
        ("%% z!", "A %% x %% z!y\n"),
        ("`a %% b`", "A %% x `a %% b`y\n"),
    ] {
        check(
            &json!([text("A"), comment(&format!("x\n{last}")), y]),
            &[],
            source,
            &[
                value,
                "structure-unspellable 2",
                "field-unspellable 2/fallback/0/value",
            ],
        )?;
    }
    Ok(())
}
