use carve::api::ImportOptions;

fn normalized(input: &str) -> Vec<(Option<String>, usize, usize)> {
    carve::api::import_document(input, &ImportOptions::default())
        .unwrap()
        .diagnostics
        .iter()
        .filter(|e| e.code == "import-whitespace-normalized")
        .map(|e| {
            let range = e.range.as_ref().unwrap();
            (e.foreign_type.clone(), range.start_offset, range.end_offset)
        })
        .collect()
}

fn text(start: usize, end: usize) -> Vec<(Option<String>, usize, usize)> {
    vec![(Some("#text".into()), start, end)]
}

#[test]
fn carve_7347_line_ending_loss_names_the_changed_text_node() {
    let input = "<em>a\nb</em> c \nd";
    let result = carve::api::import_document(input, &ImportOptions::default()).unwrap();
    assert_eq!(result.source, "/a\nb/ c\nd\n");
    assert_eq!(normalized(input), text(12, 17));
}

#[test]
fn carve_rs_5277_paragraph_loss_names_its_text_node() {
    let input = "<p>a \nb</p>";
    let result = carve::api::import_document(input, &ImportOptions::default()).unwrap();
    assert_eq!(result.source, "a\nb\n");
    assert_eq!(normalized(input), text(3, 7));
}

#[test]
fn leading_text_of_an_unwrapped_element_keeps_its_source() {
    let input = "<p>x<br><picture> a</picture>b</p>";
    let start = input.find(" a").unwrap();
    assert_eq!(normalized(input), text(start, start + 2));
}

#[test]
fn changed_text_range_holds_across_1000_variants() {
    let formats = ["em", "strong", "s", "mark", "span"];
    let containers = [
        ("", ""),
        ("<p>", "</p>"),
        ("<div>", "</div>"),
        ("<blockquote><p>", "</p></blockquote>"),
    ];
    for index in 0..1000 {
        let tag = formats[index % formats.len()];
        let (open, close) = containers[(index / 5) % containers.len()];
        let shift = "x".repeat((index / 20) % 10);
        let tail = format!(" c{} \nd{}", index / 200, index % 5);
        let input = format!("{open}{shift}<{tag}>a\nb</{tag}>{tail}{close}");
        let start = input.find(&tail).unwrap();
        assert_eq!(
            normalized(&input),
            text(start, start + tail.len()),
            "{input}"
        );
    }
}
