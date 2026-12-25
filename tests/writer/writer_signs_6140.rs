//! C2-W-125 case six: text that joins a sign, and text behind the closed label of a reference.
use carve::api::{Carve, Error, FormatOptions, ParseOptions, WriteOptions};

fn check(source: &str, expected: &str) -> Result<(), Error> {
    let carve = Carve::new();
    let formatted = carve.format(source, &FormatOptions::default())?;
    assert_eq!(formatted, format!("{expected}\n"), "{source}");
    let again = carve.format(&formatted, &FormatOptions::default())?;
    assert_eq!(again, formatted, "second pass of {source}");
    Ok(())
}

#[test]
fn an_arrow_behind_an_escaped_sign_needs_no_escape_of_its_own() -> Result<(), Error> {
    check(r"<=\===>\]", r"<=\===>]")?;
    check(r">=\===>\.", r">=\===>.")?;
    check(r"<=\==>\]", r"<=\==>]")
}

#[test]
fn a_brace_before_a_joined_sign_stays_bare() -> Result<(), Error> {
    check(r"x { <=\===\]", r"x { <=\===]")
}

#[test]
fn a_joined_dash_run_leaves_the_text_note_bare() -> Result<(), Error> {
    check(r"^[a ----\>", r"^[a ----\>")?;
    check(r"^[a <=\===>\.", r"^[a <=\===>.")
}

#[test]
fn text_behind_a_closed_reference_takes_no_escape() -> Result<(), Error> {
    for tail in ["!", ".", "?", "|", ":", "x"] {
        let source = format!(r"^[\[[^[]][]{tail}");
        check(&source, &source)?;
    }
    // An attribute block would belong to the reference.
    check(r"^[\[[^[]][]\{a}", r"^[\[[^[]][]\{a}")
}

/// The tree writer has no authored text to fall back on.
fn check_tree(source: &str) -> Result<(), Error> {
    let carve = Carve::new();
    let tree = carve.parse(source, &ParseOptions::default())?;
    let result = carve.write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, format!("{source}\n"), "{source}");
    assert!(result.diagnostics.is_empty(), "{source}");
    Ok(())
}

#[test]
fn text_that_merges_with_the_next_arrow_takes_its_own_escape() -> Result<(), Error> {
    check_tree(r"<=\===>\====>")?;
    check_tree(r"<=\===>\====>\====>")
}

#[test]
fn a_sign_inside_the_text_before_a_sign_is_no_merge() -> Result<(), Error> {
    let source = r"a <=\====>+\!=--";
    check(source, source)?;
    check_tree(source)
}

#[test]
fn an_escape_before_an_arrow_stays_beside_a_merge_behind_it() -> Result<(), Error> {
    check_tree(r"x \---->\--->")
}

#[test]
fn a_joined_sign_keeps_the_repairs_beside_it() -> Result<(), Error> {
    check_tree(r"x \----\> >=\!")?;
    check_tree(r"x \----\> y <=\===")?;
    check_tree(r"x >=\!\----\>")?;
    check_tree(r"<=\===>\====> --\-")
}

#[test]
fn a_node_behind_a_closed_reference_keeps_its_escape() -> Result<(), Error> {
    check_tree(r"^\[[[^[]][]\*x*]")?;
    check_tree(r"^\[[[^[]][]\*x* --]")?;
    // Two lists of three nodes each.
    check_tree("- ^\\[[[^[]][]\\!] --x\n- x -- ^\\[[[^[]][]\\*x*]")
}

#[test]
fn every_joined_dash_run_takes_its_escape() -> Result<(), Error> {
    check_tree(r"x ----\> ".repeat(60).trim_end())
}
