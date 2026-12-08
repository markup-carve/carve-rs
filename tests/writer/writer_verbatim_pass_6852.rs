//! C2-W-075, C2-W-088: a kind pass that stops at a tree-spelled reference may already be the final
//! form once the reference's verbatim text is restored. These four braces are carve-js's 8 KB output.

use carve::api::{Carve, FormatOptions};

#[test]
fn cc_2323_kind_round_preserves_the_js_spelling() -> Result<(), Box<dyn std::error::Error>> {
    let source = "[a *[a][]*[x]: /u\n".repeat(455);
    let result = Carve::new().format_with_diagnostics(&source, &FormatOptions::default())?;
    let braces: Vec<(usize, char)> = result
        .source
        .char_indices()
        .filter(|&(_, ch)| matches!(ch, '{' | '}'))
        .collect();
    assert_eq!(braces, [(4815, '{'), (5861, '}'), (7607, '{'), (8167, '}')]);
    assert_eq!(
        result
            .source
            .chars()
            .filter(|&ch| !matches!(ch, '{' | '}'))
            .collect::<String>(),
        source
    );
    assert!(
        result
            .diagnostics
            .iter()
            .all(|loss| loss.code != "writer-refused")
    );
    Ok(())
}

#[test]
fn nested_quote_pass_keeps_its_authored_spelling() -> Result<(), Box<dyn std::error::Error>> {
    for line in ["> > [a[**[a][]**[x]: /u\n", "> > [a}**[a][]**[x]: /u\n"] {
        let source = line.repeat(910);
        let result = Carve::new().format_with_diagnostics(&source, &FormatOptions::default())?;
        assert_eq!(result.source, source);
    }
    Ok(())
}

#[test]
fn cc_2323_long_kind_pass_keeps_authored_spelling() -> Result<(), Box<dyn std::error::Error>> {
    for lines in [682, 1820] {
        let source = "[a *[a][]*[x]: /u\n".repeat(lines);
        let result = Carve::new().format_with_diagnostics(&source, &FormatOptions::default())?;
        assert_eq!(result.source, source);
        assert!(
            result
                .diagnostics
                .iter()
                .all(|d| d.code != "writer-refused")
        );
    }
    Ok(())
}
