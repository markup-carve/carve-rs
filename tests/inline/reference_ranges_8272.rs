//! C2-W-138: a reference use has a tree path and its definition has the destination.

use carve::api::{ByteRange, DiagnosticCode, RecordCode, RenderOptions, render_with_diagnostics};
use carve::options::Profile;

#[test]
fn the_diagnostic_path_stays_at_the_use() {
    for (source, start, path) in [
        ("[a][r]\n\n[r]: file:x\n", 13, "/children/0/children/0/href"),
        ("![a][r]\n\n[r]: file:x\n", 14, "/children/0/children/0/src"),
        ("[r]: file:x\n\n[a][r]\n", 5, "/children/1/children/0/href"),
    ] {
        let result = render_with_diagnostics(source, &RenderOptions::default()).expect("render");
        let [entry] = &*result.diagnostics else {
            panic!("expected exactly one loss for {source:?}");
        };
        assert_eq!(
            entry.code,
            RecordCode::Known(DiagnosticCode::DestinationDenied)
        );
        assert_eq!(entry.path.as_deref(), Some(path));
        assert_eq!(entry.range, Some(ByteRange::new(start, start + 6)));
    }
}

#[test]
fn repeated_uses_point_to_the_first_definition_as_authored() {
    let source = "é\0\r\n\r\n{.link}\r\n[file:x]: file:a\\(x\\) \"file:x\"\r\n\r\n[a][file:x] [b][file:x]\r\n\r\n[file:x]: file:y\r\n";
    let dest = "file:a\\(x\\)";
    let at = source.find(dest).expect("definition");
    let range = ByteRange::new(at, at + dest.len());
    for profile in [Profile::default(), Profile::Comment] {
        let mut opts = RenderOptions::default();
        opts.profile = profile;
        let result = render_with_diagnostics(source, &opts).expect("render");
        let ranges: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|entry| entry.code == RecordCode::Known(DiagnosticCode::DestinationDenied))
            .map(|entry| entry.range)
            .collect();
        assert_eq!(ranges, [Some(range), Some(range)]);
    }
}

#[test]
fn snippet_uses_and_bare_carriage_returns_keep_the_definition_span() {
    for (source, dest) in [
        ("{$v}: [y][r]\n\nx {{ $v }}\n\n[r]: file:x\n", "file:x"),
        ("[a][r]\n\n[r]: file:a\rb\r\n", "file:a\rb"),
        ("[a][r]\n\n[r]: file:x\r", "file:x\r"),
    ] {
        let start = source.find(dest).expect("spelling");
        let result = render_with_diagnostics(source, &RenderOptions::default()).expect("render");
        let entry = result
            .diagnostics
            .iter()
            .find(|d| d.code == RecordCode::Known(DiagnosticCode::DestinationDenied))
            .expect("loss");
        assert_eq!(entry.range, Some(ByteRange::new(start, start + dest.len())));
    }
}

#[test]
fn included_destination_offsets_are_local_to_the_included_file() {
    use carve::api::{DiagnosticCode, IncludeAnswer, Includes, RecordCode, Request};
    use std::sync::Arc;

    let resolver =
        Arc::new(|_: &Request<'_>| Ok(IncludeAnswer::new("[a][r]\n\n[r]: file:€\n", "c.crv")));
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(resolver));
    for source in [b"{{ c.crv }}\n\n\xff".as_slice(), b"{{ c.crv }}\n"] {
        let result = render_with_diagnostics(source, &options).expect("render");
        let entry = result
            .diagnostics
            .iter()
            .find(|d| d.code == RecordCode::Known(DiagnosticCode::DestinationDenied))
            .expect("loss");
        assert_eq!(entry.file.as_deref(), Some("c.crv"));
        assert_eq!(entry.range, Some(ByteRange::new(13, 21)));
    }
}

#[test]
fn the_include_chain_uses_the_original_bytes_of_the_caller() {
    use carve::api::{IncludeAnswer, IncludedBy, Includes, Request};
    use std::sync::Arc;

    let resolver =
        Arc::new(|_: &Request<'_>| Ok(IncludeAnswer::new("[a][r]\n\n[r]: file:€\n", "c.crv")));
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(resolver));
    let result = render_with_diagnostics(b"\xff\n\n{{ c.crv }}\n", &options).expect("render");
    let [entry] = &*result.diagnostics else {
        panic!("expected exactly one loss");
    };
    assert_eq!(entry.range, Some(ByteRange::new(13, 21)));
    assert_eq!(
        entry.included_by,
        [IncludedBy::new(None, ByteRange::new(3, 14))]
    );
}

#[test]
fn different_line_selections_reach_the_same_destination() {
    use carve::api::{IncludeAnswer, IncludedBy, Includes, Request};
    use std::sync::Arc;

    let resolver = Arc::new(|_: &Request<'_>| {
        Ok(IncludeAnswer::new(
            "[a][r]\n\n[r]: file:x\n  \"T\"\n",
            "c.crv",
        ))
    });
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(resolver));
    for (first, count) in [("{{ c.crv @lines:1-3 }}", 2), ("{{ c.crv @lines:3-3 }}", 1)] {
        let source = format!("{first}\n\n{{{{ c.crv }}}}\n");
        let result = render_with_diagnostics(source.as_str(), &options).expect("render");
        let entries: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|entry| entry.code == RecordCode::Known(DiagnosticCode::DestinationDenied))
            .collect();
        assert_eq!(entries.len(), count);
        for entry in entries {
            assert_eq!(entry.range, Some(ByteRange::new(13, 19)));
            assert_eq!(
                entry.included_by,
                [IncludedBy::new(None, ByteRange::new(0, first.len()))]
            );
        }
    }
}

#[test]
fn the_first_reach_can_be_shadowed_in_its_own_scope() {
    use carve::api::{IncludeAnswer, IncludedBy, Includes, Request};
    use std::sync::Arc;

    let resolver = Arc::new(|_: &Request<'_>| {
        Ok(IncludeAnswer::new(
            "[r]: /safe\n\n[a][r]\n\n[r]: file:x\n  \"T\"\n",
            "c.crv",
        ))
    });
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(resolver));
    let source = "{{ c.crv }}\n\n{{ c.crv @lines:3-5 }}\n";
    let result = render_with_diagnostics(source, &options).expect("render");
    let entry = result
        .diagnostics
        .iter()
        .find(|entry| entry.code == RecordCode::Known(DiagnosticCode::DestinationDenied))
        .expect("denied destination in the second selection");
    assert_eq!(entry.range, Some(ByteRange::new(25, 31)));
    assert_eq!(
        entry.included_by,
        [IncludedBy::new(None, ByteRange::new(0, 11))]
    );
}
