use carve::api::ImportOptions;
use std::fmt::Write;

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

fn line_block(body: &str) -> String {
    format!(r#"<div class="line-block" data-carve-line-block=""><p>{body}</p></div>"#)
}

#[test]
fn carve_7373_line_block_loss_names_the_changed_text_node() {
    let input = line_block("a<picture> b </picture>\nc");
    assert_eq!(normalized(&input), text(62, 65));
}

#[test]
fn changed_text_range_holds_across_1000_line_block_variants() {
    let tags = ["picture", "legend"];
    let spaces = [" ", "  ", "\t", " \t"];
    for index in 0..1000 {
        let tag = tags[index % tags.len()];
        let space = spaces[(index / 2) % spaces.len()];
        let shift = "x".repeat((index / 8) % 5);
        let leading = (index / 40) % 2 == 1;
        let lines = 1 + (index / 80) % 5;
        let mut body = format!("{shift}a");
        let mut expected = Vec::new();
        for line in 0..lines {
            let inner = if leading {
                format!("{space}b{line}")
            } else {
                format!(" b{line}{space}")
            };
            if leading {
                body.push('\n');
            }
            let offset = line_block(&body).len() - "</p></div>".len() + tag.len() + 2;
            write!(body, "<{tag}>{inner}</{tag}>").unwrap();
            if !leading {
                body.push('\n');
            }
            if expected.is_empty() {
                expected = text(offset, offset + inner.len());
            }
        }
        body.push('c');
        let input = line_block(&body);
        assert_eq!(normalized(&input), expected, "{input:?}");
    }
}
