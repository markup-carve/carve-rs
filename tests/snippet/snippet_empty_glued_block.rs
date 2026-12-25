//! C2-B-236 and C2-I-028: a block glued to a snippet marker holds at least one part.
use carve::options::RenderOptions;

fn html(source: &str) -> String {
    carve::render(source, &RenderOptions::default())
}

#[test]
fn an_empty_glued_block_makes_no_definition() {
    for marker in [
        "{$v}{}",
        "{$v}{  }",
        "{$v .k}{}",
        "{$v}{.k}{}",
        "{$v}{}{.k}",
    ] {
        let line = format!("{marker}: x");
        assert_eq!(html(&line), format!("<p>{line}</p>"));
        assert_eq!(
            html(&format!("{line}\n\nA {{{{ $v }}}}.")),
            format!("<p>{line}</p>\n<p>A {{{{ $v }}}}.</p>")
        );
    }
}

#[test]
fn a_glued_block_with_a_part_keeps_the_definition() {
    for marker in ["{$v}", "{$v}{.k}", "{$v}{ .k }", "{$v .k}{.m}"] {
        assert_eq!(html(&format!("{marker}: x")), "");
    }
}
