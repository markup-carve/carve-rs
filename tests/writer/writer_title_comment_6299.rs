//! A line comment that ends a title or a label in a backslash: a space keeps the backslash from escaping the closer
//! (C2-W-059, C2-W-040).
use crate::tree_losses::{block, check, comment, text};
use carve::api::{Carve, Error, FormatOptions};
use serde_json::json;

#[test]
fn fmt_spaces_the_comment_of_a_title_that_ends_in_a_backslash() -> Result<(), Error> {
    for (source, expected) in [
        (
            "::: tip \"a %%b\\ \"\nx\n:::\n",
            "::: tip \"a %% b\\ \"\nx\n:::\n",
        ),
        (
            "::: \"%%b\\\\\\ \"\nx\n:::\n",
            "::: \"%% b\\\\\\ \"\nx\n:::\n",
        ),
        // An even run escapes nothing.
        (
            "::: tip \"a %%b\\\\\"\nx\n:::\n",
            "::: tip \"a %% b\\\\\"\nx\n:::\n",
        ),
        (
            "> ::: tip \"/a/ %%b\\ \"\n> x\n> :::\n",
            "> ::: tip \"/a/ %% b\\ \"\n> x\n> :::\n",
        ),
        ("::toc[a %%b\\ ]\n", "::toc[a %% b\\ ]\n"),
    ] {
        for input in [source, expected] {
            let written = Carve::new().format(input, &FormatOptions::default())?;
            assert_eq!(written, expected, "{input}");
        }
    }
    Ok(())
}

#[test]
fn a_supplied_title_reads_back() -> Result<(), Error> {
    let mut tip = block(
        "admonition",
        &json!([block("paragraph", &json!([text("x")]))]),
    );
    tip["kind"] = "tip".into();
    tip["title"] = json!([comment("line", "b\\")]);
    check(&[tip], "::: tip \"%% b\\ \"\nx\n:::\n", &[])
}
