//! carve-rs#5627: the export and writer API settled for 0.2.1.

use carve::api::{self, Carve, Error, ParseOptions, RenderOptions, WriteTargetOptions, Writer};
use carve::export::{self, ExportOptions, ExportWriter, Target};

fn tree(source: &str) -> api::Tree {
    api::parse(source, &ParseOptions::default()).unwrap()
}

#[test]
fn every_export_call_returns_the_suppressed_count() {
    let t = tree("a `one`{=latex} and `two`{=typst}\n");
    let mut options = ExportOptions::default();
    options.max_losses = 1;
    for &target in export::EXPORT_TARGETS {
        let exported = export::export_to(target, &t, &options).unwrap();
        assert_eq!(exported.diagnostics.len(), 1, "{target:?}");
        assert_eq!(exported.suppressed_diagnostics, 1, "{target:?}");
    }
    assert_eq!(
        export::to_markdown(&t, &options)
            .unwrap()
            .suppressed_diagnostics,
        1
    );
    assert_eq!(
        export::to_plain_text(&t, &options)
            .unwrap()
            .suppressed_diagnostics,
        1
    );
    assert_eq!(
        export::to_ansi(&t, &options)
            .unwrap()
            .suppressed_diagnostics,
        1
    );
}

#[test]
fn the_default_options_serve_every_target() {
    let t = tree("= T\n\n*b*\n");
    for &target in export::EXPORT_TARGETS {
        assert!(
            export::export_to(target, &t, &ExportOptions::default()).is_ok(),
            "{target:?}"
        );
    }
}

type Case = (&'static str, Target, fn(&mut ExportOptions));

#[test]
fn a_target_only_option_is_refused_on_another_target_whatever_its_value() {
    let t = tree("a\n");
    let cases: [Case; 6] = [
        ("useColors", Target::Markdown, |o| o.use_colors = Some(true)),
        ("useColors", Target::Plain, |o| o.use_colors = Some(false)),
        ("roundtrip", Target::Plain, |o| o.roundtrip = Some(false)),
        ("roundtrip", Target::Ansi, |o| o.roundtrip = Some(true)),
        ("headingShift", Target::Plain, |o| o.heading_shift = Some(0)),
        ("headingShift", Target::Ansi, |o| o.heading_shift = Some(1)),
    ];
    for (name, target, set) in cases {
        let mut options = ExportOptions::default();
        set(&mut options);
        let err = export::export_to(target, &t, &options).unwrap_err();
        assert!(
            matches!(err, Error::Option { .. }),
            "{name} {target:?}: {err}"
        );
        assert!(err.to_string().contains(name), "{name} {target:?}: {err}");
    }
    let mut own = ExportOptions::default();
    own.use_colors = Some(false);
    assert!(!export::to_ansi(&t, &own).unwrap().output.contains('\x1b'));
    let mut own = ExportOptions::default();
    own.heading_shift = Some(0);
    own.roundtrip = Some(false);
    assert!(export::to_markdown(&t, &own).is_ok());
}

#[test]
fn the_export_writer_keeps_its_target_and_writes_through_write_with() {
    let writer = ExportWriter::new(Target::Ansi);
    assert_eq!(writer.export_target(), Target::Ansi);
    assert_eq!(writer.target(), "ansi");
    let t = tree("*b*\n");
    let mut options = ExportOptions::default();
    options.use_colors = Some(false);
    let written = writer
        .write_with(&t, WriteTargetOptions::Export(&options))
        .unwrap();
    assert_eq!(written.output, "b\n");
    assert!(
        writer
            .write_with(&t, WriteTargetOptions::Html(&RenderOptions::default()))
            .is_err()
    );
}

#[test]
fn write_to_dispatches_html_through_the_registered_writer() {
    let t = tree("= H\n");
    let host = Carve::new();
    let direct = api::HtmlWriter::default()
        .write_with(&t, WriteTargetOptions::Html(&RenderOptions::default()))
        .unwrap();
    let via = host
        .write_to("html", &t, &RenderOptions::default())
        .unwrap();
    assert_eq!(via, direct);
}

#[test]
fn the_slices_list_every_target_and_loss_code() {
    let names: Vec<&str> = export::EXPORT_TARGETS.iter().map(|t| t.as_str()).collect();
    assert_eq!(names, ["markdown", "plain", "ansi"]);
    assert!(
        export::EXPORT_LOSS_CODES.contains(&carve::api::DiagnosticCode::MarkdownContainerFlattened)
    );
}

#[test]
fn json_write_refuses_a_markdown_only_option_on_another_export_target() {
    let t = serde_json::json!({"type": "document", "astVersion": "3.0", "children": [
        {"type": "paragraph", "children": [{"type": "text", "value": "a"}]},
    ]});
    let call = |target: &str| -> serde_json::Value {
        let request = serde_json::json!({
            "call": "write", "target": target, "tree": t,
            "options": {"headingShift": 1},
        });
        serde_json::from_str(&api::json::call(&request.to_string())).unwrap()
    };
    assert!(call("markdown")["ok"].is_object());
    for target in ["plain", "ansi"] {
        let reply = call(target);
        assert_eq!(
            reply["error"]["name"], "CarveOptionError",
            "{target}: {reply}"
        );
        assert_eq!(reply["error"]["option"], "headingShift", "{target}");
    }
}

#[test]
fn write_to_drops_the_markdown_round_trip_for_the_other_exports() {
    let t = tree("a\n");
    let host = Carve::new();
    let mut options = ExportOptions::default();
    options.roundtrip = Some(true);
    for target in ["plain", "ansi"] {
        assert!(host.write_to(target, &t, &options).is_ok(), "{target}");
    }
    assert!(export::to_plain_text(&t, &options).is_err());
}
