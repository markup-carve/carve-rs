//! A plus ends a body that opened left of the content column of its item (C2-B-256), and a
//! blank region line is an empty body line (C2-B-252).
use carve::include::{Cause, Includes, Request};
use carve::lint::{LintOptions, lint, plus_fixes};
use carve::options::RenderOptions;

fn html(source: &str) -> String {
    carve::render(source, &RenderOptions::default())
}

fn plus_free(source: &str) -> String {
    let mut text = source.to_string();
    for (start, end, replacement) in plus_fixes(source).into_iter().rev() {
        text.replace_range(start..end, &replacement);
    }
    text
}

fn unclosed(source: &str) -> Vec<String> {
    lint(source, &LintOptions::default())
        .into_iter()
        .filter(|d| d.code.starts_with("unclosed-"))
        .map(|d| d.message)
        .collect()
}

#[test]
fn a_plus_ends_or_keeps_the_body_above_it() {
    for (source, free, expected) in [
        // CC-8498
        (
            "> a\n+\n- ***\n%% x\n ```\n+\nx\n",
            "> a\n>\n> - ***\n> %% x\n>  ```\n>   ```\n>\n>   x\n",
            "<blockquote>\n  <p>a</p>\n  <ul>\n    <li>\n      <hr>\n      <pre><code></code></pre>\n      <p>x</p>\n    </li>\n  </ul>\n</blockquote>",
        ),
        // CC-8499
        (
            "- a\n\n ```\n y\n+\nx\n",
            "- a\n\n ```\n y\n  ```\n\n  x\n",
            "<ul>\n  <li>a\n    <pre><code>y\n</code></pre>\n    <p>x</p>\n  </li>\n</ul>",
        ),
        // CC-8500, EQ-83
        (
            "1. a\n\n  %%%%\n+\nx\n",
            "1. a\n\n  %%%%\n   %%%%\n\n   x\n",
            "<ol>\n  <li>a\n    <p>x</p>\n  </li>\n</ol>",
        ),
        // EQ-82
        (
            "- a\n\n ```\n+\nx\n",
            "- a\n\n ```\n  ```\n\n  x\n",
            "<ul>\n  <li>a\n    <pre><code></code></pre>\n    <p>x</p>\n  </li>\n</ul>",
        ),
        (
            "- a\n\n ```\r\n+\r\nx\r\n",
            "- a\n\n ```\r\n  ```\r\n\r\n  x\r\n",
            "<ul>\n  <li>a\n    <pre><code></code></pre>\n    <p>x</p>\n  </li>\n</ul>",
        ),
        (
            "- a\n\n ```=html\n <b>\n+\nx\n",
            "- a\n\n ```=html\n <b>\n  ```\n\n  x\n",
            "<ul>\n  <li>a\n    <pre><code class=\"language-html\">&lt;b&gt;\n</code></pre>\n    <p>x</p>\n  </li>\n</ul>",
        ),
        // The plus stands between the closed block and the caption line.
        (
            "- a\n\n ```\n+\n^ c\n",
            "- a\n\n ```\n  ```\n\n  ^ c\n",
            "<ul>\n  <li>a\n    <pre><code></code></pre>\n    <p>^ c</p>\n  </li>\n</ul>",
        ),
        // At the content column (EQ-84), right of it and in a quote the body goes on.
        (
            "- a\n\n  ```\n+\nx\n",
            "- a\n\n  ```\n\n  x\n",
            "<ul>\n  <li>a\n    <pre><code>\nx\n</code></pre>\n  </li>\n</ul>",
        ),
        (
            "- a\n\n   ```\n+\nx\n",
            "- a\n\n   ```\n\n  x\n",
            "<ul>\n  <li>a\n    <pre><code>\nx\n</code></pre>\n  </li>\n</ul>",
        ),
        (
            "> ```\n+\nx\n",
            "> ```\n>\n> x\n",
            "<blockquote>\n  <pre><code>\nx\n</code></pre>\n</blockquote>",
        ),
        // A line block is stripped by the content column (C2-B-130).
        (
            "- a\n\n ::: |\n+\nx\n",
            "- a\n\n ::: |\n\n  x\n",
            "<ul>\n  <li>a\n    <div class=\"line-block\">\n      <p>x</p>\n    </div>\n  </li>\n</ul>",
        ),
    ] {
        assert_eq!(plus_free(source), free, "{source:?}");
        assert_eq!(html(source), expected, "{source:?}");
        assert_eq!(html(free), expected, "{free:?}");
    }
}

/// CC-8462: the code is that of the plus-free form (C2-B-253).
#[test]
fn a_blank_region_line_is_an_empty_code_line() {
    for (source, free, code) in [
        (
            "- a\n+\n```\n    \nx\n```\n",
            "- a\n\n  ```\n\n  x\n  ```\n",
            "\nx\n",
        ),
        (
            "- a\n+\n> ```\n>    \n> x\n",
            "- a\n\n  > ```\n  >    \n  > x\n",
            "   \nx\n",
        ),
    ] {
        assert_eq!(plus_free(source), free);
        assert_eq!(html(source), html(free));
        let block = format!("<pre><code>{code}</code></pre>");
        assert!(html(source).contains(&block), "{source:?}");
    }
}

/// CC-8509, CC-8510.
#[test]
fn the_report_of_an_ended_body_names_the_plus() {
    for (source, message) in [
        (
            "- a\n\n ```\n y\n+\nx\n",
            "The ``` fence opened here has no closing fence; a continuation marker on line 5 ends it. Add a closing ``` where the code should stop.",
        ),
        (
            "- a\n\n %%%\n+\nx\n",
            "The %%% comment fence opened here has no closing fence; a continuation marker on line 4 ends it. Add a closing %%% where the comment should stop.",
        ),
        // A plus followed by a blank line is text, so the body ends with its item.
        (
            "- a\n\n ```\n y\n+\n\nx\n",
            "The ``` fence opened here has no closing fence; it ends at the end of its container on line 4. Add a closing ``` where the code should stop.",
        ),
    ] {
        assert_eq!(unclosed(source), [message], "{source:?}");
    }
    let several = unclosed("- a\n\n ```\n+\nx\n\n> ```\n\n- b\n\n %%%\n+\ny\n");
    for (message, line) in several.iter().zip(["line 4 ", "line 7.", "line 12 "]) {
        assert!(message.contains(line), "{message}");
    }
    assert_eq!(several.len(), 3);
}

#[test]
fn the_report_counts_the_line_in_the_included_file() {
    for (text, source, ending) in [
        (
            "intro\n- a\n\n %%%\n+\nx\n",
            "{{ b @lines:2-6 }}\n",
            "; a continuation marker on line 5 ends it.",
        ),
        (
            "intro\n> ```\n> y\n\nx\n",
            "{{ b @lines:2-5 }}\n",
            "; it ends at the end of its container on line 3.",
        ),
    ] {
        let resolver = std::sync::Arc::new(move |request: &Request<'_>| {
            if request.path == "b" {
                let bytes = text.as_bytes().to_vec();
                Ok(carve::api::IncludeAnswer::new(bytes, "b".to_string()))
            } else {
                Err(Cause::NotFound)
            }
        });
        let request = serde_json::json!({"call": "lint", "source": source}).to_string();
        let reply = carve::api::json::call_with_includes(&request, Includes::new(resolver));
        assert!(reply.contains(ending), "{reply}");
    }
}

/// C2-B-029: a comment block in a line block is stripped by at most the column of its opener.
#[test]
fn a_comment_in_a_line_block_keeps_spaces_past_its_opener() {
    for (source, value) in [
        ("- ::: |\n %%%\n   x\n %%%\n  :::\n", "  x"),
        ("- ::: |\n  %%%\n   x\n  %%%\n  :::\n", " x"),
        ("> ::: |\n>  %%%\n>    x\n>  %%%\n> :::\n", "  x"),
    ] {
        let tree = carve::tree_json(source, &RenderOptions::default());
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let comment = &tree["children"][0]["children"][0]["children"][0]["children"][0];
        let comment = if comment.is_null() {
            &tree["children"][0]["children"][0]["children"][0]
        } else {
            comment
        };
        assert_eq!(comment["value"], value, "{source:?}");
    }
}

/// carve#8525: a comment block in a line block ends at the plus, and the line block goes on.
#[test]
fn a_plus_ends_the_comment_block_of_a_line_block() {
    let block = |lines: &str| {
        format!(
            "<ul>\n  <li>\n    <div class=\"line-block\">\n      <p>{lines}</p>\n    </div>\n  </li>\n</ul>"
        )
    };
    for (source, free, expected) in [
        // CC-8662
        (
            "- ::: |\n %%%\n+\nx\n  :::\n",
            "- ::: |\n %%%\n  %%%\n\n  x\n    :::\n",
            block("x"),
        ),
        (
            "- ::: |\n %%%% a\n b\n+\nx\ny\n",
            "- ::: |\n %%%% a\n b\n  %%%%\n\n  x\n  y\n",
            block("x<br>\ny"),
        ),
    ] {
        assert_eq!(plus_free(source), free, "{source:?}");
        assert_eq!(html(source), expected, "{source:?}");
        assert_eq!(html(free), expected, "{free:?}");
    }
    // At the content column the comment goes on, as a comment block on its own does (EQ-84).
    let kept = "- ::: |\n  %%%\n+\nx\n";
    assert_eq!(html(kept), html(&plus_free(kept)));
    assert!(!html(kept).contains('x'));
}

/// CC-8663.
#[test]
fn the_report_of_a_comment_in_a_line_block_names_the_plus() {
    assert_eq!(
        unclosed("- ::: |\n %%%\n+\nx\n  :::\n"),
        [
            "The %%% comment fence opened here has no closing fence; a continuation marker on line 3 ends it. Add a closing %%% where the comment should stop."
        ]
    );
}
