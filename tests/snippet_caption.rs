//! C2-N-073/074 and C2-N-093, CC-8322.
use carve::api::{self, RenderOptions};
use std::sync::Arc;

fn options() -> RenderOptions {
    let mut options = RenderOptions::default();
    options.includes = Some(api::Includes::new(Arc::new(|r| {
        let text = match r.path {
            "part.crv" => "{{ file.js @code:js }}\n^ {{ $missing }}\n",
            "data.csv" => "a,b\nx,y\n",
            _ => "x\n",
        };
        Ok(api::IncludeAnswer::new(text.as_bytes(), r.path))
    })));
    options
}

#[test]
fn refusal_points_to_the_authored_caption() -> Result<(), api::Error> {
    let input = "{{ file.js @code:js }}\n^ {{ $missing }}\n";
    let out = api::render_with_diagnostics(input, &options())?;
    assert_eq!(
        out.html,
        "<figure>\n  <pre><code class=\"language-js\">x\n</code></pre>\n  <figcaption>{{ $missing }}</figcaption>\n</figure>"
    );
    assert_eq!(out.diagnostics.len(), 1);
    let warning = &out.diagnostics[0];
    assert_eq!(warning.code, "snippet-unresolved");
    assert_eq!(warning.file, None);
    assert_eq!(
        warning
            .range
            .as_ref()
            .map(|r| (r.start_offset, r.end_offset)),
        Some((25, 39))
    );
    assert_eq!(
        warning.path.as_deref(),
        Some("/children/0/caption/children/0/children/0")
    );
    Ok(())
}

#[test]
fn nested_include_keeps_the_file_that_wrote_the_caption() -> Result<(), api::Error> {
    let out = api::render_with_diagnostics("{{ part.crv }}\n", &options())?;
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].file.as_deref(), Some("part.crv"));
    Ok(())
}

#[test]
fn repeated_table_caption_uses_keep_distinct_ranges() -> Result<(), api::Error> {
    let input = "{{ data.csv @code:csv }}\n^ [{{ $a }}]{.x} and {{ $a }}\n";
    let out = api::render_with_diagnostics(input, &options())?;
    let offsets: Vec<_> = out
        .diagnostics
        .iter()
        .map(|d| d.range.as_ref().map(|r| r.start_offset))
        .collect();
    assert_eq!(offsets, vec![input.find("{{ $a"), input.rfind("{{ $a")]);
    Ok(())
}

#[test]
fn view_keeps_the_expanded_fallback_for_transforms() -> Result<(), api::Error> {
    let source = "{$s}: Text\n\n{{ file.js @code:js }}\n^ {{ $s }} and {{ $missing }}\n";
    let view = api::render_view(source, &options())?;
    let encoded = serde_json::to_string(&view).expect("serializable render view");
    assert_eq!(encoded.matches("\"value\":\"Text\"").count(), 3);
    assert_eq!(encoded.matches("\"value\":\"{{ $missing }}\"").count(), 2);
    Ok(())
}

#[test]
fn supplied_tree_renders_a_deep_caption_without_copying_the_expanded_tree() -> Result<(), api::Error>
{
    use std::fmt::Write as _;
    let mut source = String::new();
    for i in 0..16 {
        let next = format!("{{{{ $s{} }}}}", i + 1);
        let body = if i == 15 { "X" } else { &next };
        let _ = writeln!(
            source,
            "{{$s{i}}}: {}{body}{}",
            "[".repeat(150),
            "]{.x}".repeat(150)
        );
    }
    source.push_str("\n{{ file.js @code:js }}\n^ {{ $s0 }}\n");
    let opts = options();
    let tree = api::parse(&source, &opts.parse_options())?;
    let out = api::render_tree_with_diagnostics(&tree, &opts)?;
    assert!(out.diagnostics.is_empty());
    assert_eq!(out.html.matches("<span").count(), 2400);
    Ok(())
}

#[test]
fn claimed_fence_uses_the_authored_caption() -> Result<(), api::Error> {
    let mut host = api::Carve::new();
    host.register(api::extensions::mermaid(
        api::extensions::PresetOptions::default(),
    ))?;
    let input = "{{ f.mermaid @code:mermaid }}\n^ {{ $missing }}\n";
    let out = host.render_with_diagnostics(input, &options())?;
    let missing: Vec<_> = out
        .diagnostics
        .iter()
        .filter(|d| d.code == "snippet-unresolved")
        .collect();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].file, None);
    assert_eq!(
        missing[0].range.as_ref().map(|r| r.start_offset),
        input.find("{{ $missing")
    );
    Ok(())
}

#[test]
fn supplied_caption_refusal_keeps_its_authored_index() -> Result<(), api::Error> {
    let input = "{$v}: *a* `b` c\n\n{{ file.js @code:js }}\n^ {{ $v }} and {{ $missing }}\n";
    let opts = options();
    let tree = api::parse(input, &opts.parse_options())?;
    let out = api::render_tree_with_diagnostics(&tree, &opts)?;
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(
        out.diagnostics[0].path.as_deref(),
        Some("/children/1/caption/children/0/children/2")
    );
    Ok(())
}
