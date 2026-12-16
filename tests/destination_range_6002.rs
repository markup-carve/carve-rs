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
