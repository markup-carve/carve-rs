use carve::api::{Carve, FormatOptions};

#[test]
fn quoted_brace_candidates_match_reference() {
    let cases = [
        (
            concat!(r"> {>*}{-\*/{-{/`", "\n", r">\-}-}/{/\", "\n"),
            concat!(r"> {>\*}{-\*{/{-{/`", "\n", r"> >\-}-}/}{/\", "\n"),
        ),
        (
            concat!(r"> {/{-\*/{-*{/`", "\n", r" > -}>-}-}/\", "\n"),
            concat!(r"> {/{-\*/{-\*{/`", "\n", r"> -}>-}\-}/\", "\n"),
        ),
        (
            concat!(r"- {/{-\/*/{-*{{*`", "\n", r"  >`-}-}/\", "\n"),
            concat!(r"- {\/{-\/*\/\{-*{{*`", "\n", r"  >`-}\-}\/\", "\n"),
        ),
        (
            concat!(r"> /{-\*{-*{/`", "\n", r" > >-}-}/\", "\n"),
            concat!(r"> {/{-\*{-\*{/`", "\n", r"> >-}-}/}\", "\n"),
        ),
        (
            concat!(r"- {/{-\*/\{-{**{/`", "\n", r"  >`-}-}/\", "\n"),
            concat!(r"- {/{-\*/\{-{**{/`", "\n", r"  >`-}\-}/\", "\n"),
        ),
    ];
    let host = Carve::new();
    let mut differences = Vec::new();
    for (index, (input, expected)) in cases.into_iter().enumerate() {
        let actual = host.format(input, &FormatOptions::default()).expect("fmt");
        if actual != expected {
            differences.push((index + 1, actual, expected));
        }
    }
    assert!(differences.is_empty(), "{differences:#?}");
}
