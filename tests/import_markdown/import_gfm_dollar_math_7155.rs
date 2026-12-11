//! carve#7155: opt-in dollar math follows the 0.1 rules. Expected values are
//! carve-js 857cead6 (`gfm-dollar-math-7155.test.ts`).

use carve::api::{Carve, ImportFormat, ImportOptions, RenderOptions};

fn source(input: &str, format: ImportFormat, math: bool) -> String {
    Carve::new()
        .import_document(input, &{
            let mut value = ImportOptions::new(format);
            value.math = math;
            value
        })
        .expect("import")
        .source
}

fn gfm(input: &str) -> String {
    source(input, ImportFormat::Gfm, true)
}

#[test]
fn display_math_dedents_only_after_its_container_prefix() {
    assert_eq!(
        gfm("- a\n\n    $$\n      x\n    $$\n"),
        "- a\n\n  $$`  x`\n"
    );
    assert_eq!(gfm("  $$\n    x\n  $$\n"), "$$`  x`\n");
}

/// carve-rs#5614: a list indent that ends inside a tab leaves the rest of the tab as spaces.
#[test]
fn a_tab_on_a_partial_list_continuation_expands_to_its_columns() {
    assert_eq!(gfm("-  $$\n  \ta\n   $$\n"), "- $$` a`\n");
    assert_eq!(gfm("- $$\n \ta\n  $$\n"), "- $$`  a`\n");
    assert_eq!(gfm("1. $$\n\ta\n   $$\n"), ". $$` a`\n");
}

#[test]
fn reads_the_ticket_reproduction_as_0_1_did() {
    let input = "costs $5 and $6 today\n\ninline $$a+b$$ here\n\ngitlab $`x`$ form\n";
    let expected = "costs $5 and $6 today\n\ninline $$`a+b` here\n\ngitlab $`x` form\n";
    for format in [ImportFormat::Markdown, ImportFormat::Gfm] {
        let result = source(input, format, true);
        assert_eq!(result, expected);
        let html = Carve::new()
            .render(&result, &RenderOptions::default())
            .unwrap();
        assert_eq!(
            html,
            "<p>costs $5 and $6 today</p>\n\
             <p>inline <span class=\"math display\" role=\"math\">\\[a+b\\]</span> here</p>\n\
             <p>gitlab <span class=\"math inline\" role=\"math\">\\(x\\)</span> form</p>"
        );
    }
}

#[test]
fn leaves_every_dollar_literal_with_math_off() {
    for format in [ImportFormat::Markdown, ImportFormat::Gfm] {
        for input in [
            "costs $5 and $6 today",
            "inline $$a+b$$ here",
            "value $a+b$ here",
        ] {
            assert_eq!(
                source(input, format, false),
                format!("{input}\n"),
                "{input}"
            );
        }
    }
}

#[test]
fn needs_a_non_space_body_edge_and_no_digit_after_the_closer() {
    for (input, expected) in [
        ("a $ x$ b", "a $ x$ b\n"),
        ("a $x $ b", "a $x $ b\n"),
        ("$x$5", "$x$5\n"),
        ("$5-$10", "$5-$10\n"),
        ("price $5, tax $3", "price $5, tax $3\n"),
        ("a $x$, b", "a $`x`, b\n"),
        ("$3.50$ ok", "$3.50$ ok\n"),
        ("$5$x$", "$5$x$\n"),
    ] {
        assert_eq!(gfm(input), expected, "{input:?}");
    }
}

#[test]
fn hides_dollars_in_escapes_and_code_spans() {
    for (input, expected) in [
        ("\\$x$ and $y$", "$x$ and $`y`\n"),
        ("$a\\$b$", "$`a\\$b`\n"),
        ("a $` x `$ b", "a $`x` b\n"),
        ("$$`x`$$", "$$`x`\n"),
        ("`$a$`", "`$a$`\n"),
    ] {
        assert_eq!(gfm(input), expected, "{input:?}");
    }
}

#[test]
fn reads_display_math_in_a_paragraph_and_never_across_a_blank_line() {
    for (input, expected) in [
        ("> $$\n> x\n> $$\n", "> $$`x`\n"),
        ("$$\nfoo\n", "$$\nfoo\n"),
        ("$$\nx\n\ny\n$$\n", "$$\nx\n\ny\n$$\n"),
        ("$$\na$b\n$$\n", "$$\na$b\n$$\n"),
    ] {
        assert_eq!(gfm(input), expected, "{input:?}");
    }
}

#[test]
fn math_is_a_markdown_and_gfm_option() {
    for format in [ImportFormat::Html, ImportFormat::Djot] {
        let refused = Carve::new().import_document("x", &{
            let mut value = ImportOptions::new(format);
            value.math = true;
            value
        });
        assert!(refused.is_err());
    }
}
