//! C2-W-069, C2-W-117 (carve-rs#6505): a pair whose content holds a mark before a brace takes the form that reads back.
use crate::tree_losses::{FIELD, NODE, block, check, comment, text};
use carve::api::{Carve, Error, FormatOptions};
use serde_json::{Value, json};

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn cited(raw: &str) -> Value {
    let citation = json!({"type": "citation", "key": "j", "namespace": "citation"});
    json!({"type": "citation_group", "raw": raw, "children": [citation]})
}

fn strong(nodes: &[Value]) -> Value {
    block("paragraph", &json!([block("strong", &json!(nodes))]))
}

/// The bare form loses the whole strong, and the braced one reads back.
#[test]
fn a_strong_that_its_bare_form_loses_is_braced() -> Result<(), Error> {
    let nodes = [cited("{% *} %} z"), code("y"), text("*a")];
    let source = "{*{% *} %} z`y`*a*}\n";
    check(&[strong(&nodes)], source, &[(NODE, "/0/0/0")])?;
    assert_eq!(
        Carve::new().format(source, &FormatOptions::default())?,
        source
    );
    Ok(())
}

/// The reader takes each mark here as part of another form, so it ends no pair, and the form of C2-W-069 stays.
#[test]
fn a_raw_mark_inside_another_form_changes_no_form() -> Result<(), Error> {
    for (raw, source) in [
        ("`*}` z", "{*`*}` z`y`*a*}"),
        ("{# *} #} z", "*{# *} #} z`y`\\*a*"),
        ("{#a b=\"*}\"}", "*{#a b=\"*}\"}`y`\\*a*"),
        ("{*z*} z", "*{*z*} z`y`\\*a*"),
    ] {
        let nodes = [cited(raw), code("y"), text("*a")];
        check(
            &[strong(&nodes)],
            &format!("{source}\n"),
            &[(NODE, "/0/0/0")],
        )?;
    }
    for (raw, source) in [
        ("{% *} %} z", "*b {% *} %} z`y`\\*a*"),
        ("`*}` z", "{*b `*}` z`y`*a*}"),
        ("{# *} #} z", "*b {# *} #} z`y`\\*a*"),
    ] {
        let nodes = [text("b "), cited(raw), code("y"), text("*a")];
        check(
            &[strong(&nodes)],
            &format!("{source}\n"),
            &[(NODE, "/0/0/1")],
        )?;
    }
    Ok(())
}

/// Neither form holds the whole content. Braces would end at the mark of the raw value and keep `z ` alone, while the
/// bare closer pairs with that mark and keeps all behind it.
#[test]
fn a_live_raw_mark_leaves_the_pair_bare() -> Result<(), Error> {
    let nodes = [cited("z *} z"), code("y"), text("*a")];
    check(&[strong(&nodes)], "*z *} z`y`\\*a*\n", &[(NODE, "/0/0/0")])
}

/// C2-W-059: the text behind the closer in a comment value.
#[test]
fn a_mark_that_a_comment_value_exposes_keeps_the_strong() -> Result<(), Error> {
    let exposed = comment("braced", "a%} `*}`");
    let tail = [code("y"), text("*a")];
    let first = [std::slice::from_ref(&exposed), &tail[..]].concat();
    check(
        &[strong(&first)],
        "{*{% a%} `*}` %}`y`\\*a*}\n",
        &[(FIELD, "/0/0/0/value")],
    )?;
    let behind = [&[text("b"), exposed], &tail[..]].concat();
    check(
        &[strong(&behind)],
        "*b{% a%} `*}` %}`y`\\*a*\n",
        &[(FIELD, "/0/0/1/value")],
    )
}

/// Each strong keeps its whole content: a comment ends with its line, and a code span that the raw value opens with the
/// backtick of the next one.
#[test]
fn the_pair_takes_the_form_that_holds_its_content() -> Result<(), Error> {
    let soft = || json!({"type": "soft_break"});
    let first = [(NODE, "/0/0/0")];
    let nodes = [cited("x* y %% }"), soft(), text("b")];
    check(&[strong(&nodes)], "{*x* y %% }\nb*}\n", &first)?;
    let nodes = [cited("x**} z %% note"), soft(), text("*b")];
    check(&[strong(&nodes)], "*x**} z %% note\n\\*b*\n", &first)?;
    let nodes = [cited("x**} z `*"), code("y"), text("*b")];
    check(&[strong(&nodes)], "*x**} z `*`y`\\*b*\n", &first)?;
    let ruby = json!({"type": "ruby", "pairs": [{"type": "ruby_pair",
        "base": [text("*")], "annotation": [text("t")]}]});
    let nodes = [text("b"), comment("braced", "a%}x**}b"), ruby];
    let losses = [(FIELD, "/0/0/1/value"), (NODE, "/0/0/2")];
    check(&[strong(&nodes)], "*b{% a%}x**}b %}\\*(t)*\n", &losses)
}

/// The code span of a link can end a span that a raw value opens.
#[test]
fn a_code_span_in_a_link_ends_the_span_of_a_raw_value() -> Result<(), Error> {
    let link = json!({"type": "link", "href": "u", "children": [code("y")]});
    let nodes = [cited("x**} `*"), link, text("*b")];
    let losses = [(NODE, "/0/0/0"), (NODE, "/0/0/1")];
    check(&[strong(&nodes)], "*x**} `*[`y`](u)\\*b*\n", &losses)
}

/// A raw opener that takes the closer of the pair ends no braces early.
#[test]
fn a_raw_opener_keeps_the_braces() -> Result<(), Error> {
    check(
        &[strong(&[cited("a*b {*c")])],
        "{*a*b {*c*}\n",
        &[(NODE, "/0/0/0")],
    )
}
