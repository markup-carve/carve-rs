//! C2-W-125 case six: text that joins a sign, and text behind the closed label of a reference.
use carve::api::{Carve, Error, FormatOptions};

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

#[test]
fn many_joined_dash_runs_settle_in_one_round() -> Result<(), Error> {
    let source = r"x ----\> y =-- ".repeat(60);
    check(source.trim_end(), source.trim_end())
}
