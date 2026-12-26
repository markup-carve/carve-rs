//! C2-W-117 (carve#8831): the first block that is written takes the place behind the marker of an item or a description,
//! and only the blank blocks before it are lost.
use crate::tree_losses::{FIELD, NODE, block, check, soft, text};
use carve::api::{Carve, Error, FormatOptions};
use serde_json::{Value, json};

fn paragraph(content: &Value) -> Value {
    block("paragraph", content)
}

fn b() -> Value {
    paragraph(&json!([text("b")]))
}

fn z() -> Value {
    paragraph(&json!([text("z")]))
}

fn pair() -> Value {
    paragraph(&json!([block("strong", &json!([]))]))
}

fn heading(content: &Value) -> Value {
    json!({"type": "heading", "level": 2, "children": content})
}

fn extension(fallback: &Value) -> Value {
    json!({"type": "block_extension", "name": "x.y", "version": "1", "children": [], "fallback": fallback})
}

fn item(blocks: &[Value]) -> Value {
    block("list_item", &json!(blocks))
}

fn list(items: &[Value], spacing: &str) -> Value {
    json!({"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": spacing, "children": items})
}

fn description(blocks: &[Value]) -> Value {
    block("definition_description", &json!(blocks))
}

fn term(value: &str) -> Value {
    block("definition_term", &json!([text(value)]))
}

/// [`check`] of one block whose source `fmt` keeps. The nodes at `lost`, below `body`, are the losses.
fn check_stable(tree: Value, source: &str, body: &str, lost: &[&str]) -> Result<(), Error> {
    let paths: Vec<_> = lost.iter().map(|below| format!("{body}{below}")).collect();
    let losses: Vec<_> = paths
        .iter()
        .map(|path| {
            let code = if path.ends_with("/attrs") {
                FIELD
            } else {
                NODE
            };
            (code, path.as_str())
        })
        .collect();
    check(&[tree], source, &losses)?;
    assert_eq!(
        Carve::new().format(source, &FormatOptions::default())?,
        source
    );
    Ok(())
}

/// Blank blocks that open a body, with the paths below the body that are lost.
fn leads() -> Vec<(Vec<Value>, Vec<&'static str>)> {
    let soft = || paragraph(&json!([soft()]));
    let empty = || heading(&json!([]));
    vec![
        (vec![pair()], vec!["/0", "/0/0"]),
        (vec![soft()], vec!["/0", "/0/0"]),
        (vec![paragraph(&json!([text("")]))], vec!["/0"]),
        (vec![paragraph(&json!([]))], vec!["/0"]),
        (vec![empty()], vec!["/0"]),
        (vec![pair(), soft()], vec!["/0", "/0/0", "/1", "/1/0"]),
        (vec![pair(), empty()], vec!["/0", "/0/0", "/1"]),
        (
            vec![extension(&json!([pair()]))],
            vec!["/0", "/0/fallback/0", "/0/fallback/0/0"],
        ),
    ]
}

#[test]
fn the_body_keeps_its_place() -> Result<(), Error> {
    for (mut body, lost) in leads() {
        body.push(b());
        let entries = json!([
            term("t"),
            description(&body),
            term("u"),
            description(&[z()])
        ]);
        let tree = block("definition_list", &entries);
        check_stable(tree, ":: t\n: b\n:: u\n: z\n", "/0/1", &lost)?;

        let (own, full) = (item(&body), item(&[z()]));
        let tree = list(&[own.clone(), full.clone()], "tight");
        check_stable(tree, "- b\n- z\n", "/0/0", &lost)?;
        let tree = list(&[full.clone(), own.clone()], "tight");
        check_stable(tree, "- z\n- b\n", "/0/1", &lost)?;
        let tree = list(&[full.clone(), own.clone(), full.clone()], "loose");
        check_stable(tree, "- z\n\n- b\n\n- z\n", "/0/1", &lost)?;

        let mut ordered = list(&[own.clone(), full.clone()], "tight");
        ordered["marker"] = json!({"kind": "ordered", "style": "1", "delimiter": ")", "start": 2});
        check_stable(ordered, "2) b\n3) z\n", "/0/0", &lost)?;
        let mut task = own;
        task["task"] = json!({"mark": "x"});
        let tree = list(&[task, full], "tight");
        check_stable(tree, "- [x] b\n- z\n", "/0/0", &lost)?;
    }
    Ok(())
}

#[test]
fn any_block_stands_behind_the_marker() -> Result<(), Error> {
    let nested = |block: Value| list(&[item(&[block])], "tight");
    let followers = [
        (vec![nested(b())], "- - b\n- z\n"),
        (vec![block("block_quote", &json!([b()]))], "- > b\n- z\n"),
        (
            vec![json!({"type": "code_block", "value": "c\n"})],
            "- ```\n  c\n  ```\n- z\n",
        ),
        (vec![heading(&json!([text("b")]))], "- == b\n- z\n"),
        (vec![b(), nested(z())], "- b\n  - z\n- z\n"),
    ];
    for (mut blocks, source) in followers {
        blocks.insert(0, pair());
        let tree = list(&[item(&blocks), item(&[z()])], "tight");
        check_stable(tree, source, "/0/0", &["/0", "/0/0"])?;
    }
    Ok(())
}

#[test]
fn the_losses_below_stand_where_the_supplied_tree_has_them() -> Result<(), Error> {
    let marked = paragraph(&json!([text("c"), block("strong", &json!([]))]));
    let blank = paragraph(&json!([soft()]));
    let inner = list(&[item(&[blank, b()]), item(&[]), item(&[marked])], "tight");
    let tree = list(&[item(&[pair(), b(), inner]), item(&[z()])], "tight");
    let lost = ["/0", "/0/0", "/2/0/0", "/2/0/0/0", "/2/1", "/2/2/0/1"];
    check_stable(tree, "- b\n  - b\n  - %%\n  - c\n- z\n", "/0/0", &lost)
}

#[test]
fn the_fields_of_a_text_in_the_blank_block_are_lost() -> Result<(), Error> {
    let marked = json!({"type": "text", "value": "", "attrs": {"id": "k"}});
    let lead = paragraph(&json!([marked, block("strong", &json!([]))]));
    let tree = list(&[item(&[lead, b()]), item(&[z()])], "tight");
    check_stable(tree, "- b\n- z\n", "/0/0", &["/0", "/0/0/attrs", "/0/1"])
}

#[test]
fn an_extension_gives_the_first_content_of_its_fallback() -> Result<(), Error> {
    let own = extension(&json!([pair(), b()]));
    let tree = list(&[item(&[own]), item(&[z()])], "tight");
    let lost = ["/0", "/0/fallback/0", "/0/fallback/0/0"];
    check_stable(tree, "- b\n- z\n", "/0/0", &lost)
}

#[test]
fn a_section_gives_the_first_content_of_its_blocks() -> Result<(), Error> {
    let section = |blocks: &Value| block("section", blocks);
    let full = item(&[z()]);
    let tree = list(
        &[item(&[section(&json!([pair()])), b()]), full.clone()],
        "tight",
    );
    check_stable(tree, "- b\n- z\n", "/0/0", &["/0", "/0/0", "/0/0/0"])?;
    let tree = list(
        &[item(&[section(&json!([pair(), b()]))]), full.clone()],
        "tight",
    );
    check_stable(tree, "- b\n- z\n", "/0/0", &["/0", "/0/0", "/0/0/0"])?;
    let tree = list(&[item(&[section(&json!([pair()]))]), full], "tight");
    check_stable(tree, "- %%\n- z\n", "/0/0", &["", "/0", "/0/0/0"])
}

#[test]
fn an_extension_whose_source_gives_way_stays_reported() -> Result<(), Error> {
    let body = item(&[paragraph(&json!([])), b()]);
    let mut own = extension(&json!([paragraph(&json!([])), list(&[body], "tight")]));
    own["source"] = json!({"form": "leaf", "name": "demo", "body": "x\n"});
    let lost = ["/0", "/0/fallback/0", "/0/fallback/1/0/0"];
    check_stable(own, "- b\n", "", &lost)
}
