use carve::{options::RenderOptions, render_with_diagnostics};

#[test]
fn denied_destination_uses_the_authored_bytes() {
    for (input, expected) in [
        ("[a](file:(b))", "file:(b)"),
        ("![a](file:b(c(d)) 'title')", "file:b(c(d))"),
        ("[a](file:a](x))", "file:a](x)"),
        (r"[a](file:a\)b)", r"file:a\)b"),
        (r"![a](file:a\(b)", r"file:a\(b"),
        (r#"> [é](file:a\\b "title")"#, r"file:a\\b"),
        (r"| [a](file:a\|b) |", r"file:a\|b"),
        (r"![a\](file:a\(b\))](file:a(b))", "file:a(b)"),
        (r"![![a](file:a\(b\))](file:a(b))", "file:a(b)"),
        ("<file:x>", "file:x"),
    ] {
        let result = render_with_diagnostics(input, &RenderOptions::default());
        let loss = result
            .diagnostics
            .iter()
            .find(|d| d.code == "destination-denied")
            .expect("one denied destination");
        let pos = loss.pos.expect("source range");
        assert_eq!(&input[pos.start()..pos.end()], expected, "{input}");
    }
}

#[test]
fn nested_image_and_link_have_distinct_ranges() {
    let source = r"[![a](file:a\(b\))](file:a(b))";
    let result = render_with_diagnostics(source, &RenderOptions::default());
    let ranges: Vec<_> = result
        .diagnostics
        .iter()
        .filter_map(|d| d.pos)
        .map(|p| p.start()..p.end())
        .collect();
    assert_eq!(ranges, [20..29, 6..17]);
}

#[test]
fn apparent_tails_in_a_long_code_label() {
    let label = format!("[`{}`]", "](file:".repeat(2000));
    let input = format!("{label}(file:x)");
    let result = render_with_diagnostics(&input, &RenderOptions::default());
    assert_eq!(
        result.diagnostics[0].pos.expect("range").start(),
        label.len() + 1
    );
}

#[test]
fn expanded_link_labels_keep_their_authored_ranges() {
    for (input, start) in [
        ("{$v}: [![x](file:z)](file:z)\n\n{{ $v }}", 21),
        ("{$v}: bar\n\n[![a](foo){{ $v }}](file:x)", 31),
        ("{$v}: bar\n\n[![a](file:x){{ $v }}](file:x)", 34),
    ] {
        let result = render_with_diagnostics(input, &RenderOptions::default());
        let pos = result.diagnostics[0].pos.expect("outer range");
        assert_eq!(pos.start()..pos.end(), start..start + 6, "{input}");
    }
}

#[test]
fn a_reference_does_not_target_the_image_label() {
    let input = "[![file:x](u)][r]\n\n[r]: file:x";
    let result = render_with_diagnostics(input, &RenderOptions::default());
    let pos = result.diagnostics[0].pos.expect("range");
    assert_ne!(pos.start()..pos.end(), 3..9);
}
