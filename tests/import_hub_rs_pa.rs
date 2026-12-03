//! Markdown and GFM import of line endings (carve-rs#4640), dollar math and a
//! raw block after text in a tight item. Expected sources are those carve-js
//! writes; math is on, read with the 0.1 rules (carve#7155).

use carve::api::json::call;
use serde_json::{Value, json};

fn import(from: &str, source: &str) -> (String, Value) {
    let out: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": from, "source": source,
            "options": {"math": true}})
        .to_string(),
    ))
    .unwrap();
    let ok = out
        .get("ok")
        .cloned()
        .unwrap_or_else(|| panic!("{from} {source:?}: {out}"));
    (
        ok["source"].as_str().unwrap().to_string(),
        ok["diagnostics"].clone(),
    )
}

fn carve(source: &str) -> String {
    let (markdown, _) = import("markdown", source);
    let (gfm, _) = import("gfm", source);
    assert_eq!(markdown, gfm, "{source:?}");
    markdown
}

#[test]
fn a_cr_line_ending_is_a_line_ending_in_a_raw_block() {
    for source in [
        "x\r<div>x</div>\r",
        "x\r\n<div>x</div>\r\n",
        "x\n<div>x</div>\n",
    ] {
        let (written, diagnostics) = import("markdown", source);
        assert_eq!(written, "x\n\n```=html\n<div>x</div>\n```\n", "{source:?}");
        assert_eq!(diagnostics, json!([]), "{source:?}");
    }
    assert_eq!(carve("```\rcode\r```\r"), carve("```\ncode\n```\n"),);
}

#[test]
fn an_unclosed_math_fence_stays_text() {
    let cases = [
        ("$$\n# H\n", "$$\n\n= H\n"),
        ("$$\na\n", "$$\na\n"),
        ("> $$\n> a\n\nx\n", "> $$\n> a\n\nx\n"),
        ("- $$\n  a\n- y\n", "- $$\n  a\n- y\n"),
    ];
    for (source, expected) in cases {
        assert_eq!(carve(source), expected, "{source:?}");
    }
}

#[test]
fn a_dollar_block_is_display_math_in_its_paragraph() {
    let cases = [
        ("x\n$$\na\n$$\n", "x\n$$`a`\n"),
        ("$$\na\n$$$\n", "$$`a`$\n"),
        ("$$\na\n$$ x\nb\n", "$$`a` x\nb\n"),
        ("$$\n\n$$\n", "$$\n\n$$\n"),
        ("> $$\n> a\n>\n> b\n> $$\n", "> $$\n> a\n>\n> b\n> $$\n"),
        ("$$\na\n$$\n$$\nb\n$$\n", "$$`a`\n$$`b`\n"),
        ("- x\n  $$\n  a\n  $$\n- y\n", "- x\n  $$`a`\n- y\n"),
        // carve-js pairs the last two dollars of a `$$$` run.
        ("$$$\na\n$$\nb\n", "$$$`a`\nb\n"),
        // The writer reports the role of these multi-line formulas (carve#7183).
        ("$$ meta\na\n$$\n", "$$` meta\na`\n"),
        // C2-M-117 (carve#7186) drops the indentation of a later line.
        ("  $$\n  a\n   b\n  $$\n", "$$`  a\nb`\n"),
    ];
    for (source, expected) in cases {
        assert_eq!(carve(source), expected, "{source:?}");
    }
}

#[test]
fn dollars_in_code_raw_html_and_text_stay_as_they_are() {
    let cases = [
        ("```\n$$\n```\n", "```\n$$\n```\n"),
        ("<div>\n$$\n</div>\n", "```=html\n<div>\n$$\n</div>\n```\n"),
        ("a $$\nb\n", "a $$\nb\n"),
        ("    $$\n", "```\n$$\n```\n"),
        ("a\n    $$\n", "a\n$$\n"),
    ];
    for (source, expected) in cases {
        assert_eq!(carve(source), expected, "{source:?}");
    }
}

#[test]
fn double_dollars_in_text_are_display_math() {
    assert_eq!(carve("$$x$$\n"), "$$`x`\n");
    assert_eq!(carve("a $$x$$ b\n"), "a $$`x` b\n");
}

#[test]
fn a_raw_block_after_text_in_a_tight_item_stays_a_block() {
    assert_eq!(
        carve("- x\n  <div>\n  a\n  </div>\n- y\n"),
        "- x\n\n  ```=html\n  <div>\n  a\n  </div>\n  ```\n- y\n"
    );
}

#[test]
fn a_comment_of_the_input_is_never_taken_for_a_raw_placeholder() {
    let (written, _) = import("markdown", "x <!--carve-hub-raw-0-->\n\n<div>y</div>\n");
    assert_eq!(
        written,
        "x `<!--carve-hub-raw-0-->`{=html}\n\n```=html\n<div>y</div>\n```\n"
    );
}

#[test]
fn a_long_backtick_fence_and_many_math_fences_stay_linear_and_display() {
    let fence = "`".repeat(20_000);
    for blocks in [5, 5_000] {
        let source = format!("{fence}\nx\n{fence}\n\n{}", "$$\na\n$$\n\n".repeat(blocks));
        let (written, _) = import("markdown", &source);
        assert!(written.len() < source.len() * 2, "{}", written.len());
        assert_eq!(written.matches("$$`a`").count(), blocks, "{blocks}");
    }
}

#[test]
fn a_dollar_line_in_code_does_not_change_a_later_math_fence() {
    assert_eq!(carve("```\n$$\n```\n$$\na\n"), "```\n$$\n```\n\n$$\na\n");
    assert_eq!(
        carve("<div>\n$$\n</div>\n\n$$\na\n$$\n"),
        "```=html\n<div>\n$$\n</div>\n```\n\n$$`a`\n"
    );
}

#[test]
fn display_math_drops_its_edge_line_endings_and_one_padding_space() {
    assert_eq!(carve("x $$\nx $$\n"), "x $$`x `\n");
    assert_eq!(carve("a $$ b\nc $$ d\n"), "a $$`b\nc` d\n");
}

#[test]
fn a_fence_line_after_a_dollar_line_opens_its_block() {
    assert_eq!(carve("$$\n```\n$$\nz\n"), "$$\n\n```\n$$\nz\n```\n");
    assert_eq!(
        carve("$$\n<div>\n$$\nz\n"),
        "$$\n\n```=html\n<div>\n$$\nz\n```\n"
    );
    assert_eq!(
        carve("> $$\n> ```\n> $$\nz\n"),
        "> $$\n>\n> ```\n> $$\n> ```\n\nz\n"
    );
}

#[test]
fn a_dollar_line_that_starts_a_block_ends_the_paragraph() {
    assert_eq!(carve("$$\n- $$\nx\n"), "$$\n\n- $$\n  x\n");
    assert_eq!(carve("$$\n    $$\nx\n$$\n"), "$$`    `\nx\n$$\n");
}

#[test]
fn a_math_block_after_one_with_raw_html_inside_still_opens() {
    assert_eq!(
        carve("$$\n<div>\n$$\n\n$$ meta\nx\n"),
        "$$\n\n```=html\n<div>\n$$\n```\n\n$$ meta\nx\n"
    );
}

#[test]
fn one_math_fence_among_many_lines_and_a_long_fence_stays_small() {
    let source = format!(
        "{}\nx\n{}\n{}$$\na\n$$\n",
        "`".repeat(5_000),
        "`".repeat(5_000),
        "\n".repeat(50_000)
    );
    let (written, _) = import("markdown", &source);
    assert_eq!(written.matches("$$`a`").count(), 1);
}

#[test]
fn an_unclosed_math_fence_after_a_long_fence_and_many_blocks_still_opens() {
    let source = format!(
        "{fence}\nx\n{fence}\n\n{}$$\n# H\n",
        "$$\na\n$$\n\n".repeat(200),
        fence = "`".repeat(5_000)
    );
    let (written, _) = import("markdown", &source);
    assert!(
        written.ends_with("$$\n\n= H\n"),
        "{}",
        &written[written.len() - 40..]
    );
}
