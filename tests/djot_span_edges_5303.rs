//! carve-rs#5303: a Djot span keeps its edge whitespace at a block edge; the
//! carve#7363 trim applies only to a denied-image fallback span and to HTML.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn import(input: &str, from: ImportFormat) -> (String, Vec<String>) {
    let result = Carve::new()
        .import_from(
            input,
            from,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    let codes = result
        .diagnostics
        .iter()
        .map(|e| e.code.to_string())
        .collect();
    (result.source, codes)
}

fn djot(input: &str) -> (String, Vec<String>) {
    import(input, ImportFormat::Djot)
}

#[test]
fn a_span_that_is_the_whole_paragraph_keeps_its_spaces() {
    assert_eq!(djot("[ a ]{.c}\n"), ("[ a ]{.c}\n".into(), vec![]));
}

#[test]
fn an_empty_span_that_starts_a_list_item_keeps_its_space() {
    assert_eq!(djot("- [ ]{.c} a\n"), ("- [ ]{.c} a\n".into(), vec![]));
}

#[test]
fn a_denied_image_fallback_span_is_still_trimmed() {
    let denied = vec!["import-destination-denied".to_string()];
    assert_eq!(
        djot("![\na](javascript:x){title=t}\n"),
        ("[a]{title=t}\n".into(), denied.clone())
    );
    assert_eq!(
        djot("[![\na](javascript:x){title=t}]{.c}\n").0,
        "[[a]{title=t}]{.c}\n"
    );
    assert_eq!(
        djot("[![a\n](javascript:x){title=t}]{.c}\n").0,
        "[[a]{title=t}]{.c}\n"
    );
    assert_eq!(
        djot("[ ![a](javascript:x){title=t} ]{.c}\n"),
        ("[ [a]{title=t} ]{.c}\n".into(), denied)
    );
}

#[test]
fn an_html_span_at_a_block_edge_is_still_trimmed() {
    assert_eq!(
        import("<p><span class=\"c\"> a </span> b</p>", ImportFormat::Html),
        (
            "[a ]{.c} b\n".into(),
            vec!["import-whitespace-normalized".to_string()]
        )
    );
}

#[test]
fn a_thousand_djot_span_variants_keep_their_text() {
    let inner = [
        " a",
        "a ",
        " a ",
        "  a  ",
        " ",
        "\ta\t",
        " a b ",
        " 1 ",
        " `c` ",
        " [ d ]{.e} ",
    ];
    let attrs = ["{.c}", "{#i}", "{k=v}", "{.c .d}"];
    for index in 0..1000 {
        let span = format!("[{}]{}", inner[index % 10], attrs[(index / 10) % 4]);
        let placed = match (index / 200) % 4 {
            0 => span.clone(),
            1 => format!("x {span}"),
            2 => format!("{span} y"),
            _ => format!("{span}{span}"),
        };
        let input = match (index / 40) % 5 {
            0 => placed,
            1 => format!("- {placed}"),
            2 => format!("- [ ] {placed}"),
            3 => format!("> {placed}"),
            _ => format!("1. {placed}"),
        } + "\n";
        let (source, codes) = djot(&input);
        assert!(source.contains(&span), "{input:?} -> {source:?}");
        assert!(
            !codes.iter().any(|c| c == "import-whitespace-normalized"),
            "{input:?}: {codes:?}"
        );
    }
}
