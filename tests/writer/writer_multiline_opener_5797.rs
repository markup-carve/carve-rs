use carve::api::{Carve, FormatOptions};

#[test]
fn a_multiline_inline_does_not_shift_later_opener_lines() {
    let input = "x `a\nb` y\n\\::: n\n\\{.c}\n";
    let expected = "x `a\nb` y\n\\::: n\n{.c}\n";
    let actual = Carve::new()
        .format(input, &FormatOptions::default())
        .expect("format");
    assert_eq!(actual, expected);
}

#[test]
fn generated_multiline_inlines_keep_escapes_only_for_warned_brace_lines() {
    let containers = [
        ("", ""),
        ("> ", "> "),
        ("> > ", "> > "),
        ("- ", "  "),
        ("- > ", "  > "),
    ];
    for i in 0..1000 {
        let (first, rest) = containers[i % containers.len()];
        let inline = if i % 2 == 0 {
            format!("x `a{i}\n{rest}b` y")
        } else {
            format!("x ![a{i}\n{rest}b](/u) y")
        };
        let brace = if i % 2 == 0 { "\\{.c}" } else { "\\{.d} z" };
        let input = format!("{first}{inline}\n{rest}\\::: n\n{rest}{brace}\n");
        let expected = if i % 2 == 0 {
            input.replacen(brace, &brace[1..], 1)
        } else {
            input.clone()
        };
        let actual = Carve::new()
            .format(&input, &FormatOptions::default())
            .expect("format");
        assert_eq!(actual, expected, "variant {i}: {input:?}");
    }
}
