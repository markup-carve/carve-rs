//! carve#7420: the `<p>` of a block snippet use carries the line the use
//! starts on, expanded or not; its copy carries none (C2-H-016, C2-H-214).
use carve::options::RenderOptions;

fn render(source: &str, roundtrip: bool) -> String {
    let opts = {
        let mut value = RenderOptions::default();
        value.source_lines = true;
        value.roundtrip = roundtrip;
        value
    };
    carve::render(source, &opts)
}

#[test]
fn block_use_paragraph_carries_the_use_line() {
    assert_eq!(
        render(
            "{$v .c}: 1\n\nA {{ $v }}.\n\n{{ $v }}\n\n{{ $nope }}\n",
            false
        ),
        "<p data-source-line=\"3\">A <span class=\"c\">1</span>.</p>\n<p class=\"c\" data-source-line=\"5\">1</p>\n<p data-source-line=\"7\">{{ $nope }}</p>",
    );
    assert_eq!(
        render("{$v}: 1\n\n> {{ $v }}\n\n- a\n\n  {{ $v }}\n", false),
        "<blockquote data-source-line=\"3\"><p data-source-line=\"3\">1</p></blockquote>\n<ul data-source-line=\"5\">\n  <li data-source-line=\"5\">a\n    <p data-source-line=\"7\">1</p>\n  </li>\n</ul>",
    );
    assert_eq!(
        render("{$b}: {{ $v }}\n{$v}: 1\n\n{{ $b }}\n", false),
        "<p data-source-line=\"4\">1</p>",
    );
}

#[test]
fn source_line_stands_after_the_snippet_carrier() {
    assert_eq!(
        render("{$v}: 1\n\n{{ $v }}\n", true),
        "<template data-carve-snippets>{$v}: 1</template>\n<p data-carve-snippet=\"1:block:$v\" data-source-line=\"3\">1</p>",
    );
}
