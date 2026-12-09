use super::*;
use crate::api::{Carve, ImportFormat, ImportOptions};

const LINE: &str = "{*a \\</\\#x\\*}> b*}";

/// carve#7899: `count` strongs around `a </#x*}> b`, `between` apart, imported from HTML.
fn import(count: usize, between: &str) -> Result<(String, usize), Box<dyn std::error::Error>> {
    let strong = "<strong>a &lt;/#x*}&gt; b</strong>";
    let html = format!("<p>{}</p>", vec![strong; count].join(between));
    let before = REPAIR_PARSES.with(std::cell::Cell::get);
    let out = Carve::new().import_document(&html, &ImportOptions::new(ImportFormat::Html))?;
    let losses = out
        .diagnostics
        .iter()
        .filter(|entry| entry.channel != crate::api::DiagnosticChannel::ImportAssessment)
        .count();
    assert_eq!(losses, 0, "{:?}", out.diagnostics);
    Ok((
        out.source,
        REPAIR_PARSES.with(std::cell::Cell::get) - before,
    ))
}

// C2-W-088: one repeated round of the kind rescue repairs every line, so the rounds do not grow with the lines.
#[test]
fn rescue_rounds_do_not_grow_with_the_lines() -> Result<(), Box<dyn std::error::Error>> {
    let (few, few_parses) = import(5, "\n")?;
    let (many, many_parses) = import(200, "\n")?;
    assert_eq!(few, format!("{}\n", [LINE; 5].join("\n")));
    assert_eq!(many, format!("{}\n", [LINE; 200].join("\n")));
    assert_eq!(many_parses, few_parses);
    Ok(())
}

// C2-W-088: on one line the round goes on behind each strong that ends early.
#[test]
fn rescue_rounds_do_not_grow_with_the_strongs_of_a_line() -> Result<(), Box<dyn std::error::Error>>
{
    let (few, few_parses) = import(4, " ")?;
    let (many, many_parses) = import(200, " ")?;
    assert_eq!(few, format!("{}\n", [LINE; 4].join(" ")));
    assert_eq!(many, format!("{}\n", [LINE; 200].join(" ")));
    assert_eq!(many_parses, few_parses);
    Ok(())
}

// C2-W-088 (carve-js#6427): a repeated round of the kind rescue escapes each opener its failed parse reports and
// every potential opener of that kind, such as the next backtick of a run whose first backtick took the backslash.
#[test]
fn rescue_rounds_escape_the_kinds_a_failed_parse_reports() -> Result<(), Box<dyn std::error::Error>>
{
    let cases = [
        (
            r"::: |
```}\`a``a`
",
            r"::: |
\`\`\`}\`a\`\`a\`
:::
",
        ),
        (
            r#"::: |
/{\/]/}\*/*
\`|\`}`\**`}*""*
"#,
            r#"::: |
{/\{/]/}\}\*/*
\`|\`}`\**`}*""*
:::
"#,
        ),
        (
            r#"::: |
/{\/]/}\*/*
\`|\`}`\**`}*"<a:b>*
"#,
            r#"::: |
{/\{/]/}\}\*/*
\`|\`}`\**`}*"<a:b>*
:::
"#,
        ),
        (
            r#"::: |
/{\/]/}\/[/
\`{\`}`\**`}*"{#:#}*
"#,
            r#"::: |
{/\{\/]/}\}\/[/
\`{\`}`\**`}*"{#:#}*
:::
"#,
        ),
    ];
    for (source, written) in cases {
        let out = Carve::new().format(source, &crate::api::FormatOptions::default())?;
        assert_eq!(out, written, "{source:?}");
    }
    Ok(())
}
