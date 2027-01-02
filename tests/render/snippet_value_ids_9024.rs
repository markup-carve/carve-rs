//! C2-H-024, C2-A-039: an id in the value of a snippet definition reserves nothing and is no anchor.
use carve::api::{Carve, Error, RenderOptions};
use carve::include::{Cause, IncludeAnswer, Includes, Request};
use carve::lint::{LintOptions, lint};
use std::sync::Arc;

fn codes(source: &str) -> Vec<&'static str> {
    lint(source, &LintOptions::default())
        .into_iter()
        .map(|found| found.code)
        .filter(|code| *code != "unused-snippet")
        .collect()
}

/// Each form that can hold an id in a value.
const VALUES: [&str; 7] = [
    "[x]{#ID}",
    "*x*{#ID}",
    "*a [x]{#ID}*",
    "[x](/u){#ID}",
    "![x](/u){#ID}",
    "`x`{#ID}",
    "n^[a [x]{#ID}]",
];

#[test]
fn no_generated_id_makes_room() -> Result<(), Error> {
    let carve = Carve::new();
    for value in VALUES {
        for (id, body, expected) in [
            ("A", "# A", "<section id=\"A\">"),
            ("fn1", "a^[n]", "<li id=\"fn1\">"),
            ("fnref1", "a^[n]", "<a id=\"fnref1\""),
            ("adm-1", "::: note \"T\"\nb\n:::", "id=\"adm-1\">T"),
        ] {
            for end in ["", "\n{{ $v }}\n"] {
                let definition = format!("{{$v}}: {}\n", value.replace("ID", id));
                for source in [
                    format!("{definition}\n{body}\n{end}"),
                    format!("{body}\n\n{definition}{end}"),
                ] {
                    let html = carve.render(&source, &RenderOptions::default())?;
                    assert!(html.contains(expected), "{source}\n{html}");
                    assert!(
                        !html.contains(&format!("id=\"{id}-2\"")),
                        "{source}\n{html}"
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn lint_compares_no_id_and_finds_no_target() {
    for value in VALUES {
        let value = value.replace("ID", "A");
        for (rest, expected) in [
            ("[y]{#A}", &[][..]),
            ("[y](#A) [z]{#A}", &[][..]),
            ("# A", &[][..]),
            ("[y](#A)", &["broken-fragment-link"][..]),
            ("[y]{#A} [z]{#A}", &["duplicate-id"][..]),
        ] {
            let source = format!("{{$v}}: {value}\n\n{rest}\n");
            assert_eq!(codes(&source), expected, "{source}");
        }
    }
}

#[test]
fn an_unresolved_reference_and_an_unused_note_still_reserve() -> Result<(), Error> {
    for source in ["[x][i]{#A}\n\n# A\n", "[^n]: [x]{#A}\n\n# A\n"] {
        let html = Carve::new().render(source, &RenderOptions::default())?;
        assert!(html.contains("<section id=\"A-2\">"), "{source}\n{html}");
    }
    Ok(())
}

#[test]
fn a_definition_of_an_included_file_reserves_nothing() -> Result<(), Error> {
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(Arc::new(|request: &Request<'_>| {
        if request.path == "c.crv" {
            Ok(IncludeAnswer::new("{$v}: [x]{#A}\n\nc\n", "c.crv"))
        } else {
            Err(Cause::NotFound)
        }
    })));
    for source in [
        "{{ c.crv }}\n\n# A\n",
        "- i\n\n  {{ c.crv }}\n\n# A\n",
        "a[^n]\n\n[^n]: {{ c.crv }}\n\n# A\n",
    ] {
        let result = Carve::new().render_with_diagnostics(source, &options)?;
        assert!(
            result.html.contains("<section id=\"A\">"),
            "{source}\n{}",
            result.html
        );
    }
    Ok(())
}
