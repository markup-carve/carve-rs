//! C2-N-063: the losses of a render do not depend on whether an extension is enabled (carve-rs#6321).

use carve::api::{Carve, IncludeAnswer, Input, RenderOptions, StandardExtension};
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
    ("deep", "==== D\n"),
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
            .find(|(name, _)| *name == request.path)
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
        with(|o| o.heading_shift = 5),
    ]
}

fn losses<'a>(host: &Carve, source: impl Into<Input<'a>>, options: &RenderOptions) -> Vec<Value> {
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
                let want = losses(&plain, source.as_str(), options);
                compared += 1;
                for (extension, host) in hosts.iter().enumerate() {
                    let got = losses(host, source.as_str(), options);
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

#[test]
fn malformed_bytes_keep_the_places() {
    let source: &[u8] = b"a \xff b `q`{=latex}\n\n{{ link }}\n\n{{ gone }}\n";
    for options in options() {
        let want = losses(&Carve::new(), source, &options);
        assert!(
            want.iter().all(|entry| entry["range"].is_object()),
            "{want:?}"
        );
        assert_eq!(losses(&wiki(), source, &options), want);
    }
}

#[test]
fn a_raw_node_of_a_snippet_copy_stands_at_its_definition() {
    let source = "`b` {{ $s }}\n\n{$s}: [n](javascript:n) `w`{=latex} [t]{data-carve-raw=y}\n";
    let at = source.find("`w`").unwrap();
    for host in [Carve::new(), wiki()] {
        let got = losses(&host, source, &options()[0]);
        assert_eq!(got.len(), 3);
        let raw = got
            .iter()
            .find(|entry| entry["code"] == "raw-format-dropped")
            .unwrap();
        assert_eq!(raw["range"]["startOffset"], at);
        let got = losses(&host, source, &options()[2]);
        let raw = got
            .iter()
            .find(|entry| entry["message"].as_str().unwrap().ends_with("raw_inline."))
            .unwrap();
        assert_eq!(raw["range"]["startOffset"], at);
    }
}

/// A claimed container holds its content in the slots and in the fallback; the file and range are those of the side
/// that is written. The fallback of an extension without a renderer is a loss of that extension itself.
#[test]
fn a_claimed_container_keeps_the_places() {
    let place = |entries: Vec<Value>| -> Vec<Value> {
        let field = |entry: &Value| {
            json!([
                entry["code"],
                entry["file"],
                entry["range"],
                entry["includedBy"]
            ])
        };
        entries
            .iter()
            .filter(|entry| entry["code"] != "extension-fallback-rendered")
            .map(field)
            .collect()
    };
    for renderer in [false, true] {
        let mut details = Carve::new();
        details
            .enable_standard(StandardExtension::Details, renderer)
            .unwrap();
        for (name, _) in FILES.iter().filter(|(name, _)| *name != "attribute") {
            let source = format!("a\n\n::: details S\n{{{{ {name} }}}}\n:::\n");
            for at in [0, 1, 3] {
                let options = &options()[at];
                assert_eq!(
                    place(losses(&details, source.as_str(), options)),
                    place(losses(&Carve::new(), source.as_str(), options)),
                    "{name} options {at} renderer {renderer}"
                );
            }
        }
    }
}
