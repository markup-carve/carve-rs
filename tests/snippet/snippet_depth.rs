//! C2-N-091/093 and C2-H-214: the inline opener limit applies per definition.
use carve::api::{self, RenderOptions};
use std::fmt::Write as _;

fn chain(length: usize, depth: usize, leaf: &str) -> String {
    let mut source = String::new();
    for i in 0..length {
        let next = format!("{{{{ $s{} }}}}", i + 1);
        let body = if i + 1 == length { leaf } else { &next };
        let _ = writeln!(
            source,
            "{{$s{i}}}: {}{body}{}",
            "[".repeat(depth),
            "]{.x}".repeat(depth)
        );
    }
    source
}

fn wrapped(depth: usize, body: &str) -> String {
    format!(
        "{}{body}{}",
        "<span class=\"x\">".repeat(depth),
        "</span>".repeat(depth)
    )
}

#[test]
fn renders_every_admitted_layer() -> Result<(), api::Error> {
    let source = chain(16, 150, "X") + "\nSee {{ $s0 }}\n";
    let html = api::render(&source, &RenderOptions::default())?;
    assert_eq!(html, format!("<p>See {}</p>", wrapped(2400, "X")));
    Ok(())
}

#[test]
fn refuses_only_the_seventeenth_use() -> Result<(), api::Error> {
    let source = chain(17, 200, "X") + "\n{{ $s0 }}\n";
    let result = api::render_with_diagnostics(&source, &RenderOptions::default())?;
    assert_eq!(result.diagnostics.len(), 1);
    assert!(result.diagnostics.iter().all(|d| d.code == "snippet-depth"));
    assert_eq!(
        result.html,
        format!("<p>{}</p>", wrapped(3200, "{{ $s16 }}"))
    );
    Ok(())
}

#[test]
fn resolves_references_below_wrapper_siblings() -> Result<(), api::Error> {
    let source = chain(10, 100, "[X][ref]") + "\n[ref]: /ok\n\nSee {*{{ $s0 }}*} then {{ $s9 }}.\n";
    let html = api::render(&source, &RenderOptions::default())?;
    let link = "<a href=\"/ok\">X</a>";
    assert_eq!(
        html,
        format!(
            "<p>See <strong>{}</strong> then {}.</p>",
            wrapped(1000, link),
            wrapped(100, link)
        )
    );
    Ok(())
}

#[test]
fn resolves_an_included_definition_in_a_caption() -> Result<(), api::Error> {
    let defs = chain(10, 100, "[X][ref]") + "\n[ref]: /included\n";
    let mut options = RenderOptions::default();
    options.includes = Some(api::Includes::new(std::sync::Arc::new(move |r| {
        Ok(api::IncludeAnswer::new(defs.as_bytes(), r.path))
    })));
    let source = "{{ doc.crv }}\n\n|= A |\n| V |\n^ See {{ $s0 }}\n";
    let html = api::render(source, &options)?;
    let link = wrapped(1000, "<a href=\"/included\">X</a>");
    assert!(html.contains(&format!("<caption>See {link}</caption>")));
    Ok(())
}

#[test]
fn restores_the_parent_after_a_deep_cyclic_branch() -> Result<(), api::Error> {
    let source =
        chain(10, 100, "{{ $s0 }} then {{ $end }}") + "{$end}: X\n\nSee {{ $s0 }} and {{ $end }}\n";
    let result = api::render_with_diagnostics(&source, &RenderOptions::default())?;
    assert_eq!(result.diagnostics.len(), 1);
    assert!(result.diagnostics.iter().all(|d| d.code == "snippet-cycle"));
    let branch = wrapped(1000, "{{ $s0 }} then X");
    assert_eq!(result.html, format!("<p>See {branch} and X</p>"));
    Ok(())
}

#[test]
fn owned_visitors_keep_their_public_function_types() {
    use api::ast::{Node, SlotMut};
    type VisitChildren = fn(&Node, &mut dyn FnMut(&Node));
    type VisitSlots = fn(&mut Node, &mut dyn FnMut(SlotMut<'_>));
    let _: VisitChildren = Node::for_each_child;
    let _: VisitSlots = Node::for_each_slot_mut;
}

/// Every bundle whose document transform reads the expanded view (C2-X-053).
fn transforming_host() -> Result<api::Carve, api::Error> {
    use carve::api::extensions;
    let mut carve = api::Carve::new();
    carve.enable_standard(
        "carve.cite".parse()?,
        api::StandardOptions::new().with_renderer(true),
    )?;
    for bundle in [
        extensions::glossary(extensions::GlossaryOptions::default()),
        extensions::list_table(extensions::ListTableOptions::default()),
        extensions::code_callouts(extensions::CodeCalloutsOptions::default()),
        extensions::semantic_span(extensions::SemanticSpanOptions::default()),
    ] {
        carve.register(bundle)?;
    }
    Ok(carve)
}

#[test]
fn a_document_transform_reads_every_admitted_layer() -> Result<(), api::Error> {
    let source = chain(16, 150, "X") + "\nSee {{ $s0 }}\n";
    let html = transforming_host()?.render(&source, &RenderOptions::default())?;
    assert_eq!(html, format!("<p>See {}</p>", wrapped(2400, "X")));
    Ok(())
}

#[test]
fn a_document_transform_reads_a_deep_included_definition() -> Result<(), api::Error> {
    let defs = chain(16, 150, "X");
    let mut options = RenderOptions::default();
    options.includes = Some(api::Includes::new(std::sync::Arc::new(move |r| {
        Ok(api::IncludeAnswer::new(defs.as_bytes(), r.path))
    })));
    let source = "- {{ part.crv }}\n\n> See {{ $s0 }}\n";
    let html = transforming_host()?.render(source, &options)?;
    assert!(html.contains(&wrapped(2400, "X")));
    Ok(())
}

#[test]
fn a_document_transform_reads_a_deep_use_of_deep_definitions() -> Result<(), api::Error> {
    let source =
        chain(2, 125, "X") + "\n" + &"[".repeat(190) + "{{ $s0 }}" + &"]{.x}".repeat(190) + "\n";
    let html = transforming_host()?.render(&source, &RenderOptions::default())?;
    assert_eq!(html, format!("<p>{}</p>", wrapped(440, "X")));
    Ok(())
}

#[test]
fn a_document_transform_needs_no_more_than_the_default_thread_stack() -> std::io::Result<()> {
    let render = || {
        let source = chain(16, 13, "X") + "\nSee {{ $s0 }}\n";
        transforming_host()?.render(&source, &RenderOptions::default())
    };
    let thread = std::thread::Builder::new().stack_size(2 * 1024 * 1024);
    let html = thread.spawn(render)?.join();
    assert!(matches!(html, Ok(Ok(html)) if html == format!("<p>See {}</p>", wrapped(208, "X"))));
    Ok(())
}

#[test]
fn a_document_transform_reads_deep_snippets_in_an_extension_slot() -> Result<(), api::Error> {
    let mut source = String::new();
    for i in 0..10 {
        let next = if i == 9 {
            "X".into()
        } else {
            format!("{{{{ $s{} }}}}", i + 1)
        };
        let body = "[".repeat(40) + &next + &"]{.x}".repeat(40);
        let _ = writeln!(source, "{{$s{i}}}: :index[{body}]");
    }
    source += "\nSee {{ $s0 }}\n";
    let mut carve = transforming_host()?;
    let index = api::StandardOptions::new().with_renderer(true);
    carve.enable_standard("carve.indexTerm".parse()?, index)?;
    let html = carve.render(&source, &RenderOptions::default())?;
    assert!(html.starts_with("<p>See "), "{html}");
    Ok(())
}

#[test]
fn a_deep_transformed_render_keeps_the_limits_of_its_caller() {
    let request = serde_json::json!({
        "call": "renderWithDiagnostics",
        "source": chain(2, 150, "X") + "\nSee {{ $s0 }}\n",
        "options": {"extensions": ["carve.cite"], "renderers": {"carve.cite": "standard"}},
        "host": {"limits": {"snippetDepth": 1}},
    });
    let reply = api::json::call(&request.to_string());
    assert!(reply.contains("snippet-depth"), "{reply}");
}

/// Runs `run` on the stack a thread gets by default.
fn on_default_stack<T: Send>(run: impl FnOnce() -> T + Send) -> std::thread::Result<T> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn_scoped(scope, run)
            .map_err(|e| Box::new(e) as Box<dyn std::any::Any + Send>)?
            .join()
    })
}

/// C2-A-223: the view of CC-8321 is handed out and dropped on the caller's stack.
#[test]
fn a_render_view_holds_every_admitted_layer() {
    // A debug build needs most of the stack to parse 150 levels alone.
    let depth = if cfg!(debug_assertions) { 25 } else { 150 };
    let source = chain(16, depth, "X") + "\nSee {{ $s0 }}\n";
    let origins = on_default_stack(|| {
        let view = api::render_view(&source, &RenderOptions::default())?;
        Ok::<_, api::Error>(view.origins().len())
    });
    assert!(matches!(origins, Ok(Ok(16))), "{origins:?}");
    let request = serde_json::json!({"call": "renderView", "source": source}).to_string();
    let reply = on_default_stack(|| api::json::call(&request)).unwrap_or_default();
    assert!(reply.starts_with("{\"ok\":"));
    // The definitions stay in the view next to their copies.
    assert_eq!(reply.matches("\"type\":\"span\"").count(), 2 * 16 * depth);
}

/// Copies also stand in the metadata of a supplied tree.
#[test]
fn a_render_view_drops_deep_copies_in_metadata() -> Result<(), api::Error> {
    let depth = if cfg!(debug_assertions) { 25 } else { 150 };
    let source = chain(16, depth, "X") + "\n{{ $s0 }} See\n";
    let tree = api::parse(&source, &api::ParseOptions::default())?;
    let encoded = api::encode_tree(&tree);
    let mut reader = serde_json::Deserializer::from_str(&encoded);
    reader.disable_recursion_limit();
    let mut json = <serde_json::Value as serde::Deserialize>::deserialize(&mut reader)
        .map_err(|e| api::Error::option("tree", e.to_string()))?;
    let last = json["children"].as_array_mut().and_then(|c| c.last_mut());
    let Some(paragraph) = last else {
        return Err(api::Error::option("tree", "no paragraph"));
    };
    let copies = paragraph["children"].take();
    paragraph["metadata"] = serde_json::json!({"title": copies});
    paragraph["children"] = serde_json::json!([]);
    let tree = api::decode_tree(&json.to_string(), &api::TreeReadOptions::default())?;
    let view = on_default_stack(|| {
        api::Carve::new()
            .render_view_tree(&tree, &RenderOptions::default())
            .map(drop)
    });
    assert!(matches!(view, Ok(Ok(()))), "{view:?}");
    Ok(())
}

#[test]
fn the_glossary_and_the_index_reach_every_admitted_layer() -> Result<(), api::Error> {
    use carve::api::extensions;
    let mut carve = api::Carve::new();
    carve.register(extensions::glossary(extensions::GlossaryOptions::default()))?;
    carve.register(extensions::index(extensions::IndexOptions::default()))?;
    let tail = "\nSee {{ $s0 }}\n\n::: glossary\n:: HTTP\n: Protocol\n:::\n\n::: index\n:::\n";
    for (length, depth) in [(1, 150), (2, 150), (8, 150), (16, 195)] {
        let source = chain(length, depth, ":term[HTTP] :index[Web]") + tail;
        let html = carve.render(&source, &RenderOptions::default())?;
        assert!(
            html.contains("<a href=\"#gloss-HTTP\" class=\"term\">HTTP</a>"),
            "{length} definitions"
        );
        // C2-N-090: the definition renders nothing, so the copy is the only entry of the index.
        assert!(html.contains("id=\"idx-web-1\""), "{length} definitions");
        assert!(!html.contains("idx-web-2"), "{length} definitions");
    }
    Ok(())
}

/// C2-H-219: the diff compares the expanded trees, whatever the stack of its caller.
#[test]
fn a_diff_holds_every_admitted_layer() {
    // A debug build needs most of the stack to parse 150 levels alone.
    let depth = if cfg!(debug_assertions) { 25 } else { 150 };
    let source = |leaf: &str, end: &str| chain(16, depth, leaf) + "\nSee {{ $s0 }}\n" + end;
    let diff = |after: String| {
        let before = source("X", "");
        on_default_stack(move || {
            let parsed = |source: &str| api::parse(source, &api::ParseOptions::default());
            let (before, after) = (parsed(&before)?, parsed(&after)?);
            api::render_diff(&before, &after, &RenderOptions::default())
        })
    };
    let shown = |body: &str| format!("<p>See {}</p>", wrapped(16 * depth, body));
    let added = diff(source("X", "\nq\n"));
    let expected = shown("X") + "\n<ins class=\"carve-diff\">\n  <p>q</p>\n</ins>";
    assert!(
        matches!(&added, Ok(Ok(html)) if *html == expected),
        "{added:?}"
    );
    let changed = diff(source("Y", ""));
    let html = changed.ok().and_then(Result::ok).unwrap_or_default();
    for (tag, body) in [("del", "X"), ("ins", "Y")] {
        assert!(
            html.contains(&format!("<{tag} class=\"carve-diff\">")),
            "{html}"
        );
        assert!(html.contains(body), "{html}");
    }
}
