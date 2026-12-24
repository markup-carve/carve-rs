//! Supplied trees whose loss or spelling differed between the engines (carve#8713, carve#8714, carve#8715).
use crate::tree_losses::{FIELD, NODE, block, check, hard, soft, text};
use carve::api::{Carve, Error, FormatOptions};
use serde_json::json;

/// CC-8961, C2-W-040: a title with a line break has no spelling on the opener, whichever break it is.
#[test]
fn a_fence_title_with_a_break_is_left_out() -> Result<(), Error> {
    for title in [
        json!([text("x"), hard()]),
        json!([text("x"), soft()]),
        json!([text("x"), hard(), text("y")]),
    ] {
        let code = json!({"type": "code_block", "syntax": "php", "title": title, "value": "a\n"});
        check(&[code], "```php\na\n```\n", &[(FIELD, "/0/title")])?;
    }
    Ok(())
}

/// C2-W-020: one blank line follows a paragraph whose last nodes write nothing.
#[test]
fn a_break_at_the_end_of_a_paragraph_adds_no_blank_line() -> Result<(), Error> {
    let z = block("paragraph", &json!([text("z")]));
    for (tail, gone) in [
        (vec![soft()], vec!["/0/1"]),
        (vec![soft(), text("")], vec!["/0/1", "/0/2"]),
        (vec![soft(), soft()], vec!["/0/1", "/0/2"]),
    ] {
        let content: Vec<_> = std::iter::once(text("a")).chain(tail).collect();
        let losses: Vec<_> = gone.into_iter().map(|path| (NODE, path)).collect();
        let a = block("paragraph", &json!(content));
        check(&[a, z.clone()], "a\n\nz\n", &losses)?;
    }
    Ok(())
}

/// CC-8963, C2-W-161: the lazy line below a braced comment of two lines takes no plus.
#[test]
fn a_plus_below_a_braced_comment_is_no_attachment() -> Result<(), Error> {
    let source = "[^a]: *a \\----> {% b\n  c %}\n{*\n- (*\n\n  - +\nx\n";
    let written = Carve::new().format_with_diagnostics(source, &FormatOptions::default())?;
    assert_eq!(
        written.source,
        "[^a]: *a \\----> {% b\n  c %}\n{*\n- (*\n\n  - x\n"
    );
    assert!(written.diagnostics.is_empty(), "{:?}", written.diagnostics);
    Ok(())
}
