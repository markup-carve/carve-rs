//! C2-W-057 (carve#8802): an item, a description or a term without content is its marker and an empty line comment, and
//! only that node and what it held are lost.
use crate::tree_losses::{FIELD, NODE, block, check, comment, extension, soft, text};
use carve::api::{Carve, Error, FormatOptions};
use serde_json::{Value, json};

type Losses<'a> = &'a [(&'a str, &'a str)];

fn paragraph(content: &Value) -> Value {
    block("paragraph", content)
}

fn heading(content: &Value) -> Value {
    json!({"type": "heading", "level": 1, "children": content})
}

fn item(blocks: &Value) -> Value {
    block("list_item", blocks)
}

fn a() -> Value {
    paragraph(&json!([text("a")]))
}

fn full() -> Value {
    item(&json!([a()]))
}

fn list(items: &Value) -> Value {
    json!({"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "tight", "children": items})
}

fn definitions(entries: &Value) -> Value {
    block("definition_list", entries)
}

fn term(content: &Value) -> Value {
    block("definition_term", content)
}

fn description(blocks: &Value) -> Value {
    block("definition_description", blocks)
}

/// [`check`] of one block whose source `fmt` keeps.
fn check_stable(blocks: &[Value], source: &str, losses: Losses<'_>) -> Result<(), Error> {
    check(blocks, source, losses)?;
    assert_eq!(
        Carve::new().format(source, &FormatOptions::default())?,
        source
    );
    Ok(())
}

/// Each way to hold nothing, with the paths below the body that are lost.
fn empty() -> Vec<(Value, Vec<&'static str>)> {
    vec![
        (json!([]), vec![]),
        (json!([paragraph(&json!([]))]), vec!["/0"]),
        (json!([heading(&json!([]))]), vec!["/0"]),
        (json!([heading(&json!([soft()]))]), vec!["/0"]),
        (json!([paragraph(&json!([soft()]))]), vec!["/0/0"]),
        (json!([paragraph(&json!([text(" ")]))]), vec!["/0"]),
    ]
}

#[test]
fn an_empty_item_or_description_is_a_comment() -> Result<(), Error> {
    for (content, held) in empty() {
        let at = |path: &str| -> Vec<(&'static str, String)> {
            let below = held.iter().map(|below| (NODE, format!("{path}{below}")));
            std::iter::once((NODE, path.to_string()))
                .chain(below)
                .collect()
        };
        let check_at = |block: Value, source: &str, path: &str| {
            let losses = at(path);
            let losses: Vec<_> = losses.iter().map(|(code, path)| (*code, &**path)).collect();
            check_stable(&[block], source, &losses)
        };
        let empty = item(&content);
        check_at(list(&json!([empty, full()])), "- %%\n- a\n", "/0/0")?;
        check_at(
            list(&json!([full(), empty, full()])),
            "- a\n- %%\n- a\n",
            "/0/1",
        )?;
        check_at(list(&json!([empty])), "- %%\n", "/0/0")?;
        let entries = json!([
            term(&json!([text("t")])),
            description(&content),
            term(&json!([text("u")]))
        ]);
        check_at(definitions(&entries), ":: t\n: %%\n:: u\n", "/0/1")?;
    }
    Ok(())
}

#[test]
fn the_loss_of_an_empty_term_covers_what_it_held() -> Result<(), Error> {
    for content in [json!([]), json!([text("")]), json!([soft()])] {
        let entries = json!([term(&content), description(&json!([a()]))]);
        check_stable(&[definitions(&entries)], ":: %%\n: a\n", &[(NODE, "/0/0")])?;
    }
    Ok(())
}

#[test]
fn an_empty_item_keeps_its_marker_and_the_blocks_around_it() -> Result<(), Error> {
    let mut ordered = list(&json!([item(&json!([])), full()]));
    ordered["marker"] = json!({"kind": "ordered", "style": "1", "delimiter": ".", "start": 2});
    check_stable(&[ordered], "{start=2}\n. %%\n. a\n", &[(NODE, "/0/0")])?;
    let mut task = item(&json!([]));
    task["task"] = json!({"mark": "x"});
    let task = list(&json!([task, full()]));
    check_stable(&[task], "- [x] %%\n- a\n", &[(NODE, "/0/0")])?;
    let nested = item(&json!([a(), list(&json!([item(&json!([]))]))]));
    let quote = block("block_quote", &json!([list(&json!([nested, full()]))]));
    check_stable(
        &[quote],
        "> - a\n>   - %%\n> - a\n",
        &[(NODE, "/0/0/0/1/0")],
    )?;
    let mut loose = list(&json!([full(), item(&json!([])), full()]));
    loose["spacing"] = json!("loose");
    check_stable(&[loose], "- a\n\n- %%\n\n- a\n", &[(NODE, "/0/1")])
}

#[test]
fn an_empty_heading_beside_a_block_is_left_out() -> Result<(), Error> {
    let blocks = json!([heading(&json!([])), a()]);
    check_stable(&[block("block_quote", &blocks)], "> a\n", &[(NODE, "/0/0")])?;
    check_stable(
        &[list(&json!([item(&blocks)]))],
        "- a\n",
        &[(NODE, "/0/0/0")],
    )?;
    let written = item(&json!([comment("line", "")]));
    check_stable(&[list(&json!([written]))], "- %%\n", &[])
}

#[test]
fn an_empty_body_names_what_it_held() -> Result<(), Error> {
    let mut blank = text(" ");
    blank["attrs"] = json!({"id": "b"});
    let held = item(&json!([paragraph(&json!([blank]))]));
    check_stable(
        &[list(&json!([held, full()]))],
        "- %%\n- a\n",
        &[(NODE, "/0/0"), (NODE, "/0/0/0"), (FIELD, "/0/0/0/0/attrs")],
    )?;
    let held = item(&json!([paragraph(&json!([extension(
        &json!([]),
        &json!([soft()])
    )]))]));
    check_stable(
        &[list(&json!([held, full()]))],
        "- %%\n- a\n",
        &[
            (NODE, "/0/0"),
            (NODE, "/0/0/0/0"),
            (NODE, "/0/0/0/0/fallback/0"),
        ],
    )
}

#[test]
fn a_fallback_that_empties_an_item_leaves_the_other_sources() -> Result<(), Error> {
    let sourced = |name: &str, body: &str, fallback: Value| {
        item(&json!([paragraph(&json!([{
            "type": "inline_extension", "name": "x.y", "version": "1", "children": [], "fallback": fallback,
            "source": {"form": "inline", "name": name, "body": body},
        }]))]))
    };
    let losses = &[
        (NODE, "/0/0"),
        (NODE, "/0/0/0/0"),
        (NODE, "/0/0/0/0/fallback/0"),
    ];
    for fallback in [json!([text("hello")]), json!([soft()])] {
        let refused = sourced("kbd", "a]", json!([soft()]));
        let blocks = [list(&json!([refused, sourced("wiki", "a", fallback)]))];
        check_stable(&blocks, "- %%\n- :wiki[a]\n", losses)?;
    }
    let block = |body: &str| {
        item(&json!([{
            "type": "block_extension", "name": "x.y", "version": "1", "children": [],
            "fallback": [paragraph(&json!([soft()]))], "source": {"form": "div", "name": "foo", "body": body},
        }]))
    };
    let losses = &[
        (NODE, "/0/0"),
        (NODE, "/0/0/0"),
        (NODE, "/0/0/0/fallback/0/0"),
    ];
    let blocks = [list(&json!([block(":::\nq\n"), block("q\n")]))];
    check_stable(&blocks, "- %%\n- ::: foo\n  q\n  :::\n", losses)
}

/// A loss in the fallback of a block extension does not show that its source was refused.
#[test]
fn an_empty_item_leaves_the_source_of_an_extension_with_a_lost_field() -> Result<(), Error> {
    let mut entry = term(&json!([text("t")]));
    entry["attrs"] = json!({"id": "t"});
    let kept = json!({
        "type": "block_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": [definitions(&json!([entry]))], "source": {"form": "div", "name": "foo", "body": "q\n"},
    });
    let refused = json!([paragraph(&json!([{
        "type": "inline_extension", "name": "x.y", "version": "1", "children": [], "fallback": [soft()],
        "source": {"form": "inline", "name": "kbd", "body": "a]"},
    }]))]);
    let blocks = [kept, list(&json!([item(&refused), full()]))];
    let losses = &[
        (FIELD, "/0/fallback/0/0/attrs"),
        (NODE, "/1/0"),
        (NODE, "/1/0/0/0"),
        (NODE, "/1/0/0/0/fallback/0"),
    ];
    check_stable(&blocks, "::: foo\nq\n:::\n\n- %%\n- a\n", losses)
}
