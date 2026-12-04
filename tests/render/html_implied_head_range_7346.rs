use carve::api::{self, ImportOptions};

fn whitespace_loss(input: &str) -> (String, usize, usize) {
    let imported = api::import_document(input, &ImportOptions::default()).unwrap();
    let losses: Vec<_> = imported
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "import-whitespace-normalized")
        .collect();
    assert_eq!(losses.len(), 1, "{input:?}: {losses:?}");
    let entry = losses[0];
    let range = entry.range.as_ref().unwrap();
    (
        entry.foreign_type.as_deref().unwrap_or("").to_string(),
        range.start_offset,
        range.end_offset,
    )
}

#[test]
fn implied_head_loss_belongs_to_the_text() {
    let input = "<!doctype html><title>x</title> leading <p>x</p>";
    let imported = api::import_document(input, &ImportOptions::default()).unwrap();
    assert_eq!(imported.source, "leading\n\nx\n");
    assert_eq!(whitespace_loss(input), ("#text".into(), 32, 40));
}

#[test]
fn normalized_head_gap_still_locates_the_body_text() {
    for (gap, start, end) in [
        ("\r\n", 33, 41),
        ("\r", 32, 40),
        ("\n", 32, 40),
        ("&#32;", 36, 44),
    ] {
        let input = format!("<!doctype html><title>x</title>{gap}leading <p>x</p>");
        assert_eq!(whitespace_loss(&input), ("#text".into(), start, end));
    }
}

#[test]
fn character_reference_text_keeps_its_entity_start() {
    assert_eq!(whitespace_loss("<p>&#32;</p>"), ("#text".into(), 3, 8));
    assert_eq!(whitespace_loss("<p>&#x78; </p>"), ("#text".into(), 3, 10));
    assert_eq!(
        whitespace_loss("<p>&lt;leading </p>"),
        ("#text".into(), 3, 15)
    );
    assert_eq!(
        whitespace_loss("<p>&notAReal; leading </p>"),
        ("#text".into(), 3, 22)
    );
    assert_eq!(
        whitespace_loss("<!doctype html><title>x</title>&#32;leading <p>x</p>"),
        ("#text".into(), 36, 44)
    );
}

#[test]
fn generated_implied_head_variants_keep_the_text_source() {
    let siblings = [
        "<p>x</p>",
        "<div>x</div>",
        "<h2>x</h2>",
        "<ul><li>x</li></ul>",
        "<section><p>x</p></section>",
    ];
    let wrappers = [
        ("", ""),
        ("<div>", "</div>"),
        ("<section>", "</section>"),
        ("<div><section>", "</section></div>"),
    ];
    for index in 0..1000 {
        let title = format!("title{}", index % 10);
        let label = format!("leading{}", index / 10 % 10);
        let trailing = if index / 100 % 2 == 0 { " " } else { "\t" };
        let sibling = siblings[index / 200];
        let (open, close) = wrappers[index / 20 % wrappers.len()];
        let invisible = if index % 2 == 0 { "" } else { "<!--note-->" };
        let input = format!(
            "<!doctype html><title>{title}</title>{open} {label}{trailing}{invisible}{sibling}{close}"
        );
        let start = input.find(&label).unwrap() - usize::from(!open.is_empty());
        let end = input.find(&label).unwrap() + label.len() + trailing.len();
        assert_eq!(
            whitespace_loss(&input),
            ("#text".into(), start, end),
            "variant {index}"
        );
    }
}

#[test]
fn sibling_inline_shapes_keep_the_edge_source() {
    for input in [
        "<!doctype html><title>x</title> leading <em></em><p>x</p>",
        "<!doctype html><title>x</title> leading <span data-carve-raw=\"html\">hidden</span><p>x</p>",
        "<!doctype html><title>x</title> leading <a role=\"doc-backlink\" href=\"#fn1\">Back</a><p>x</p>",
    ] {
        assert_eq!(whitespace_loss(input), ("#text".into(), 32, 40));
    }
    let input = "<p><picture> leading </picture>tail</p>";
    let start = input.find(" leading ").unwrap();
    assert_eq!(whitespace_loss(input), ("#text".into(), start, start + 9));
    assert_eq!(whitespace_loss("<p> lead<br></p>"), ("#text".into(), 3, 8));
    assert_eq!(
        whitespace_loss("<p>lead<br><!--note--></p>"),
        ("br".into(), 7, 11)
    );
    assert_eq!(whitespace_loss("<p>x<br>\x0c</p>"), ("#text".into(), 8, 9));
}
