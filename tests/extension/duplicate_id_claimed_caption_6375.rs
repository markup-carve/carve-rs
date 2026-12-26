//! C2-A-039: a duplicate id in the caption of a claimed list table, for each type of the input.

use carve::api::{Carve, IncludeAnswer, Input, RenderOptions, extensions};
use carve::include::{Cause, Includes, Request};
use carve::options::Profile;
use std::sync::Arc;

const TABLE: &str = "::: list-table \"C [x]{#dup}\"\n- - a\n:::\n";

fn options(profile: Profile, file: Option<&'static str>) -> RenderOptions {
    let mut options = RenderOptions::default();
    options.profile = profile;
    options.includes = file.map(|text| {
        Includes::new(Arc::new(move |request: &Request<'_>| match request.path {
            "a" => Ok(IncludeAnswer::new(
                text.as_bytes().to_vec(),
                "a".to_string(),
            )),
            _ => Err(Cause::NotFound),
        }))
    });
    options
}

/// The code and the file of each finding.
fn findings<'a>(
    host: &Carve,
    input: impl Into<Input<'a>>,
    options: &RenderOptions,
) -> Vec<(String, Option<String>)> {
    let rendered = host
        .render_with_diagnostics(input, options)
        .expect("source renders");
    rendered
        .diagnostics
        .into_iter()
        .map(|entry| (entry.code.to_string(), entry.file))
        .collect()
}

#[test]
fn text_and_bytes_report_the_same_duplicate() {
    let mut claiming = Carve::new();
    claiming
        .register(extensions::list_table(
            extensions::ListTableOptions::default(),
        ))
        .expect("extension registers");
    let top = format!("[y]{{#dup}}\n\n{TABLE}");
    let nested = format!("[y]{{#dup}}\n\n- z\n\n  {}", TABLE.replace('\n', "\n  "));
    let twice = format!("{TABLE}\n{TABLE}");
    let cases = [
        (top.as_str(), None),
        (nested.as_str(), None),
        (twice.as_str(), None),
        ("[y]{#dup}\n\n{{ a }}\n", Some(TABLE)),
        ("{{ a }}\n\n{{ a }}\n", Some(TABLE)),
    ];
    for profile in [Profile::Full, Profile::Comment, Profile::Minimal] {
        for (source, file) in cases {
            let options = options(profile, file);
            let text = findings(&claiming, source, &options);
            let duplicate = ("duplicate-id".to_string(), file.map(|_| "a".to_string()));
            assert_eq!(text.first(), Some(&duplicate), "{profile:?} {source}");
            assert_eq!(findings(&claiming, source.as_bytes(), &options), text);
            if profile != Profile::Full {
                assert_eq!(findings(&Carve::new(), source, &options), text);
            }
        }
    }
}
