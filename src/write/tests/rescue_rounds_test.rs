use super::same_text::assert_same_text;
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

// C2-W-088: the plain fallback repairs every line at once, so the parses do not grow with the lines.
#[test]
fn rescue_rounds_do_not_grow_with_the_lines() -> Result<(), Box<dyn std::error::Error>> {
    let (few, few_parses) = import(5, "\n")?;
    let (many, many_parses) = import(200, "\n")?;
    assert_same_text(&few, &format!("{}\n", [LINE; 5].join("\n")));
    assert_same_text(&many, &format!("{}\n", [LINE; 200].join("\n")));
    assert_eq!(many_parses, few_parses);
    Ok(())
}

// C2-W-088: nor with the strongs of one line.
#[test]
fn rescue_rounds_do_not_grow_with_the_strongs_of_a_line() -> Result<(), Box<dyn std::error::Error>>
{
    let (few, few_parses) = import(4, " ")?;
    let (many, many_parses) = import(200, " ")?;
    assert_same_text(&few, &format!("{}\n", [LINE; 4].join(" ")));
    assert_same_text(&many, &format!("{}\n", [LINE; 200].join(" ")));
    assert_eq!(many_parses, few_parses);
    Ok(())
}

// C2-W-088 (carve#8757): an authored line block that reads back keeps its bytes, before the plain fallback.
#[test]
fn an_authored_line_block_needs_no_rescue() -> Result<(), Box<dyn std::error::Error>> {
    let cases = [
        r"::: |
```}\`a``a`
",
        r#"::: |
/{\/]/}\*/*
\`|\`}`\**`}*""*
"#,
        r#"::: |
/{\/]/}\*/*
\`|\`}`\**`}*"<a:b>*
"#,
        r#"::: |
/{\/]/}\/[/
\`{\`}`\**`}*"{#:#}*
"#,
    ];
    for source in cases {
        let out = Carve::new().format(source, &crate::api::FormatOptions::default())?;
        assert_eq!(out, format!("{source}:::\n"), "{source:?}");
    }
    Ok(())
}
