use carve::api::{self, ImportOptions};

fn head_range(input: &str) -> Option<(usize, usize)> {
    let imported = api::import_document(input, &ImportOptions::default()).expect("HTML import");
    imported
        .diagnostics
        .iter()
        .find(|entry| {
            entry.code == "import-element-dropped" && entry.foreign_type.as_deref() == Some("head")
        })
        .and_then(|entry| entry.range.as_ref())
        .map(|range| (range.start_offset, range.end_offset))
}

#[test]
fn implied_head_starts_at_the_title_token() {
    assert_eq!(head_range("<html><title onclick=x>"), Some((6, 23)));
}

#[test]
fn head_popped_by_text_ends_after_whitespace_it_kept() {
    let suffixes = ["a", " x", "  xyz<p>y</p>", "a</em>"];
    let ends = [31, 32, 33, 31];
    for (suffix, end) in suffixes.into_iter().zip(ends) {
        let input = format!("<!DOCTYPE html><head onclick=2>{suffix}");
        assert_eq!(head_range(&input), Some((15, end)), "{input}");
    }
    for whitespace in ["", " ", "  ", "\t", "\r\n", "\u{000c}"] {
        for text in ["x", "xyz", "x<p>y</p>", "é"] {
            let input = format!("<!DOCTYPE html><head onclick=2>{whitespace}{text}");
            assert_eq!(
                head_range(&input),
                Some((15, 31 + whitespace.len())),
                "{input:?}"
            );
        }
    }
}

#[test]
fn explicit_ancestor_close_precedes_later_siblings() {
    let prefixes = ["<html>", "<html lang=en>", "<!doctype html><html>"];
    let tags = ["title", "style", "template", "noframes"];
    let siblings = ["", "<p>z</p>", "<div>z</div>"];
    for prefix in prefixes {
        for tag in tags {
            for sibling in siblings {
                let head = format!("{prefix}<{tag}>x</{tag}>");
                let input = format!("{head}</html>{sibling}");
                assert_eq!(
                    head_range(&input),
                    Some((prefix.len(), head.len())),
                    "{input}"
                );
            }
        }
    }
}

#[test]
fn reordered_source_sibling_cannot_reverse_the_range() {
    assert_eq!(head_range("<html></head> <title>x</title>"), Some((14, 30)));
}

#[test]
fn late_head_child_extends_past_an_intervening_sibling() {
    assert_eq!(
        head_range("<html><style>a</style></head> <style>b</style>"),
        Some((6, 46))
    );
}

#[test]
fn explicit_close_of_an_implied_head_ends_with_its_tag() {
    assert_eq!(
        head_range("<html><title>x</title></head><p>z"),
        Some((6, 29))
    );
}

#[test]
fn implied_head_starts_and_ends_across_648_source_shapes() {
    let tags = ["title", "style", "template", "noframes"];
    let prefixes = ["<html>", "<html lang=en>", "<!doctype html><html>"];
    let gaps = ["", " ", "\t"];
    let contents = ["x", "é", "x\ny"];
    let siblings = [
        "",
        "<p>x</p>",
        "<div>x</div>",
        "<body><p>x</p></body>",
        "<section>x</section>",
        "<h2>x</h2>",
    ];
    for index in 0..648 {
        let tag = tags[index / 162];
        let prefix = prefixes[index / 54 % 3];
        let gap = gaps[index / 18 % 3];
        let content = contents[index / 6 % 3];
        let sibling = siblings[index % 6];
        let before = format!("{prefix}{gap}");
        let head = format!("{before}<{tag}>{content}</{tag}>");
        let input = format!("{head}{sibling}");
        assert_eq!(
            head_range(&input),
            Some((before.len(), head.len())),
            "variant {index}: {input}"
        );
    }
}
