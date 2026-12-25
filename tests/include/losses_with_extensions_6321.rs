//! C2-N-063: the losses of a render do not depend on whether an extension is enabled (carve-rs#6321).

use carve::api::{Carve, IncludeAnswer, RenderOptions, StandardExtension};
use carve::include::{Cause, Includes, Request};
use carve::options::Profile;
use serde_json::{Value, json};
use std::sync::Arc;

/// What an included file holds.
const FILES: &[(&str, &str)] = &[
    ("raw", "x\n\n```=latex\nq\n```\n"),
    ("inline", "= T\n\nä `q`{=latex} b\n"),
    ("link", "é [a](javascript:x) ![b](javascript:y)\n"),
    ("definition", "[a][k]\n\n[k]: javascript:x\n"),
    (
        "attribute",
        "{data-carve-raw=x}\npara\n\nsome [t]{data-carve-raw=y}\n",
    ),
    ("missing", "x\n\n{{ nowhere }}\n"),
    ("cycle", "x\n\n> {{ cycle }}\n"),
    ("nested", "= N\n\n{{ raw }}\n\n- {{ missing }}\n"),
    ("plain", "== Two\n\ntext[^n]\n\n[^n]: {{ nowhere }}\n"),
    ("nowhere-at-all", ""),
];

const PLACES: &[&str] = &[
    "a\n\n{{ @ }}\n",
    "> {{ @ }}\n\n{{ gone }}\n",
    "- {{ @ }}\n- b\n\n{{ @ }}\n",
    "::: box\n{{ @ }}\n:::\n\n`z`{=latex}\n",
    "[^unused]: {{ lost }}\n\nä[^u] {{ @ }}\n\n{{ @ }}\n\n[^u]: {{ other }}\n",
];

fn includes() -> Includes {
    Includes::new(Arc::new(|request: &Request<'_>| {
        FILES
            .iter()
            .find(|(name, text)| *name == request.path && !text.is_empty())
            .map(|(name, text)| IncludeAnswer::new(text.as_bytes().to_vec(), (*name).to_string()))
            .ok_or(Cause::NotFound)
    }))
}

fn options() -> Vec<RenderOptions> {
    let with = |change: fn(&mut RenderOptions)| {
        let mut options = RenderOptions::default();
        options.includes = Some(includes());
        change(&mut options);
        options
    };
    vec![
        with(|_| {}),
        with(|o| o.roundtrip = true),
        with(|o| o.profile = Profile::Comment),
        with(|o| o.heading_shift = 6),
    ]
}

fn losses(host: &Carve, source: &str, options: &RenderOptions) -> Vec<Value> {
    let rendered = host.render_with_diagnostics(source, options).unwrap();
    rendered
        .diagnostics
        .iter()
        .map(|entry| serde_json::to_value(entry).unwrap())
        .filter(|entry| entry["channel"] == "render-loss")
        .collect()
}

fn with(extension: StandardExtension) -> Carve {
    let mut host = Carve::new();
    host.enable_standard(extension, false).unwrap();
    host
}

fn wiki() -> Carve {
    with(StandardExtension::Wiki)
}

#[test]
fn an_enabled_extension_changes_no_loss() {
    let plain = Carve::new();
    // The first claims nodes, the second transforms the document.
    let hosts = [wiki(), with(StandardExtension::CodeCallouts)];
    let mut compared = 0;
    let mut different = Vec::new();
    for place in PLACES {
        for (name, _) in FILES {
            let source = place.replace('@', name);
            for (at, options) in options().iter().enumerate() {
                let want = losses(&plain, &source, options);
                compared += 1;
                for (extension, host) in hosts.iter().enumerate() {
                    let got = losses(host, &source, options);
                    if want != got {
                        different.push(format!(
                            "{source:?} options {at} extension {extension}\n  {want:?}\n  {got:?}"
                        ));
                    }
                }
            }
        }
    }
    assert_eq!(compared, 200);
    assert!(
        different.is_empty(),
        "{} differ:\n{}",
        different.len(),
        different.join("\n")
    );
}

#[test]
fn an_unresolved_include_names_its_path_and_range() {
    let options = &options()[0];
    for host in [Carve::new(), wiki()] {
        let got = losses(&host, "a\n\n{{ child.crv }}\n", options);
        assert_eq!(got.len(), 1);
        assert_eq!(
            got[0]["message"],
            "Include \"child.crv\" could not be resolved."
        );
        assert_eq!(got[0]["range"], json!({"startOffset": 3, "endOffset": 18}));
    }
}

/// A definition that no reference reaches is not written, so it has no loss to name.
#[test]
fn a_loss_names_the_include_the_render_wrote() {
    let source = "x[^b]\n\n[^a]: {{ unused }}\n\n[^b]: {{ used }}\n\n{{ body }}\n";
    for host in [Carve::new(), wiki()] {
        let messages: Vec<_> = losses(&host, source, &options()[0])
            .iter()
            .map(|entry| entry["message"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            messages,
            [
                "Include \"body\" could not be resolved.",
                "Include \"used\" could not be resolved."
            ]
        );
    }
}
