use carve::api::{Carve, FormatOptions};
use carve::{RenderOptions, render};

#[test]
fn terminal_runs_match_the_final_attribute_line() {
    let carve = Carve::new();
    let opts = FormatOptions::default();
    let render_opts = RenderOptions::default();
    for prefix in ["", "> ", "> > ", "- ", "  "] {
        let next = if prefix == "- " { "  " } else { prefix };
        let start = format!("{prefix}{{#old .first k=old}}\n{next}");
        for head in ["::: note", "::: toc", "::: card", "```js", "```"] {
            let body = format!("\n{next}x\n{next}{}\n", &head[..3]);
            for meta in ["", " \"Title\"", " [group]", " \"T{x}\" [a{b}]"] {
                for gap in ["", " "] {
                    for attrs in ["{.x}", "{#new}", "{k=v}{.x}", "{:de}", "{title=\"a } b\"}"] {
                        let input = format!("{start}{head}{meta}{gap}{attrs}{body}");
                        let above = format!("{start}{attrs}\n{next}{head}{meta}{body}");
                        assert_eq!(
                            render(&input, &render_opts),
                            render(&above, &render_opts),
                            "{input}"
                        );
                        let fmt = |s: &str| carve.format(s, &opts).expect("representable fence");
                        assert_eq!(fmt(&input), fmt(&above), "{input}");
                    }
                }
            }
        }
    }
}

#[test]
fn lint_keeps_placement_warnings_and_only_reads_attached_attributes() {
    use carve::lint::{LintOptions, lint};
    for (source, code, present) in [
        (
            ":::: figure\n::: figure {.x}\nx\n:::\n::::",
            "figure-group-nested",
            true,
        ),
        (
            "> ::: footnotes{.x}\n> :::",
            "footnotes-placement-in-container",
            true,
        ),
        (
            "{.a}\n%% comment\n::: note {kbd=x}\na\n:::",
            "semantic-attribute-outside-span",
            true,
        ),
        (
            "{.a}\n%%%\n{kbd=x}\n%%%",
            "semantic-attribute-outside-span",
            false,
        ),
        ("{.a}\n:::{kbd=x}", "semantic-attribute-outside-span", false),
    ] {
        let findings = lint(source, &LintOptions::default());
        assert_eq!(findings.iter().any(|d| d.code == code), present, "{source}");
    }
}
