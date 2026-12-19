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
