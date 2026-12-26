//! C2-A-069, C2-W-117 (carve#8848, carve#8855): a span with a line feed in a line block takes the marks around it, which are lost too.
use crate::tree_losses::{FIELD, NODE, block, check, text};
use carve::api::Error;
use serde_json::{Value, json};

fn line_block(content: &Value) -> Value {
    block("line_block", &json!([block("line", content)]))
}

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn emphasis(content: &Value) -> Value {
    block("emphasis", content)
}

fn check_line(content: &Value, line: &str, losses: &[(&str, &str)]) -> Result<(), Error> {
    check(
        &[line_block(content)],
        &format!("::: |\n{line}\n:::\n"),
        losses,
    )
}

#[test]
fn the_pair_around_a_span_with_a_line_feed_is_lost() -> Result<(), Error> {
    let spans = [
        (code("a\nb"), "`a\nb`"),
        (
            json!({"type": "literal_inline", "value": "a\nb"}),
            "!`a\nb`",
        ),
        (
            json!({"type": "raw_inline", "format": "html", "value": "a\nb"}),
            "`a\nb`{=html}",
        ),
        (
            json!({"type": "comment", "form": "braced", "value": "a\nb"}),
            "{% a\nb %}",
        ),
    ];
    for (span, source) in spans {
        let content = json!([emphasis(&json!([span]))]);
        let losses = [(NODE, "/0/0/0"), (NODE, "/0/0/0/0")];
        check_line(&content, &format!("/{source}/"), &losses)?;
    }
    Ok(())
}

#[test]
fn the_pairs_around_a_span_over_a_blank_line_are_lost() -> Result<(), Error> {
    let literal = json!({"type": "literal_inline", "value": "a\n\nb"});
    let content = json!([block("strong", &json!([emphasis(&json!([literal]))]))]);
    let losses = [(NODE, "/0/0/0"), (NODE, "/0/0/0/0"), (NODE, "/0/0/0/0/0")];
    check_line(&content, "*/!`a\n\nb`/*", &losses)
}

/// CC-8310, CC-9352.
#[test]
fn the_pair_around_math_with_a_line_feed_is_lost() -> Result<(), Error> {
    for value in ["c\nd", "a\n\nb"] {
        let math = json!({"type": "math", "display": false, "value": value});
        let content = json!([emphasis(&json!([math]))]);
        let losses = [(NODE, "/0/0/0"), (NODE, "/0/0/0/0")];
        check_line(&content, &format!("/$`{value}`/"), &losses)?;
        let alone = json!([text("x "), math]);
        check_line(&alone, &format!("x $`{value}`"), &[(NODE, "/0/0/1")])?;
    }
    Ok(())
}

#[test]
fn the_pair_around_math_in_a_paragraph_is_kept() -> Result<(), Error> {
    let math = json!({"type": "math", "display": false, "value": "c\nd"});
    let paragraph = block("paragraph", &json!([emphasis(&json!([math]))]));
    check(&[paragraph], "/$`c\nd`/\n", &[])
}

#[test]
fn the_pair_in_a_ruby_is_lost() -> Result<(), Error> {
    let literal = json!({"type": "literal_inline", "value": "a\n\nb"});
    let pair = json!({"type": "ruby_pair", "base": [emphasis(&json!([literal]))], "annotation": [text("z")]});
    let content = json!([{"type": "ruby", "pairs": [pair]}]);
    let losses = [
        (NODE, "/0/0/0"),
        (NODE, "/0/0/0/pairs/0/base/0"),
        (NODE, "/0/0/0/pairs/0/base/0/0"),
    ];
    check_line(&content, "/!`a\n\nb`/(z)", &losses)
}

#[test]
fn each_of_two_pairs_is_lost() -> Result<(), Error> {
    let inner = emphasis(&json!([text("x "), code("a\nb")]));
    let losses = [(NODE, "/0/0/0"), (NODE, "/0/0/0/0"), (NODE, "/0/0/0/0/1")];
    let content = json!([block("strong", &json!([inner]))]);
    check_line(&content, "*/x `a\nb`/*", &losses)
}

#[test]
fn a_span_alone_and_a_joined_span_lose_no_pair() -> Result<(), Error> {
    let alone = json!([text("x "), code("a\nb")]);
    check_line(&alone, "x `a\nb`", &[(NODE, "/0/0/1")])?;
    let joined = json!([emphasis(&json!([code("a\n\nb")]))]);
    check_line(&joined, "/`a  b`/", &[(FIELD, "/0/0/0/0/value")])
}
