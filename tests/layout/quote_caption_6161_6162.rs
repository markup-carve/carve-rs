//! The caption of a quote below a plus (C2-B-249), and the comments between the closer of a
//! quote fence and its caption (C2-A-082).
use carve::api::{Carve, FormatOptions};
use carve::lint::plus_fixes;
use carve::options::RenderOptions;

fn html(source: &str) -> String {
    carve::render(source, &RenderOptions::default())
}

fn fmt(source: &str) -> String {
    Carve::new()
        .format(source, &FormatOptions::default())
        .unwrap()
}

fn plus_free(source: &str) -> String {
    let mut text = source.to_string();
    for (start, end, replacement) in plus_fixes(source).into_iter().rev() {
        text.replace_range(start..end, &replacement);
    }
    text
}

#[test]
fn the_caption_of_a_quote_stays_in_the_region_below_a_captioned_block() {
    assert_eq!(
        html("- a\n+\n> | a |\n> ^ i\n^ c\n").trim_end(),
        "<ul>\n  <li>a\n    <figure>\n      <blockquote>\n        <table>\n          <caption>i</caption>\n          <tbody>\n            <tr><td>a</td></tr>\n          </tbody>\n        </table>\n      </blockquote>\n      <figcaption>c</figcaption>\n    </figure>\n  </li>\n</ul>"
    );
    for (source, free) in [
        (
            "- a\n+\n> ```\n> x\n> ```\n> ^ i\n^ c\n",
            "- a\n\n  > ```\n  > x\n  > ```\n  > ^ i\n  ^ c\n",
        ),
        (
            "- a\n+\n> > q\n> ^ i\n^ c\n  d\n",
            "- a\n\n  > > q\n  > ^ i\n  ^ c\n    d\n",
        ),
        (
            "> a\n+\n> | a |\n> ^ i\n^ c\n",
            "> a\n>\n> > | a |\n> > ^ i\n> ^ c\n",
        ),
        (
            "- a\n+\n> - | a |\n>   ^ i\n^ c\n",
            "- a\n\n  > - | a |\n  >   ^ i\n  ^ c\n",
        ),
    ] {
        assert_eq!(plus_free(source), free, "{source:?}");
        assert_eq!(html(source), html(free), "{source:?}");
        assert!(html(source).contains("<figcaption>c"));
    }
}

#[test]
fn a_second_caption_of_the_quote_ends_the_region() {
    let source = "- a\n+\n> | a |\n> ^ i\n^ c\n^ d\n";
    assert_eq!(plus_free(source), "- a\n\n  > | a |\n  > ^ i\n  ^ c\n^ d\n");
    assert!(html(source).trim_end().ends_with("</ul>\n<p>^ d</p>"));
    let source = "- a\n+\n> - x\n^ c\n^ d\n";
    assert_eq!(plus_free(source), "- a\n\n  > - x\n  ^ c\n^ d\n");
}

#[test]
fn a_comment_does_not_end_the_caption_of_the_target() {
    for (source, free) in [
        (
            "- a\n+\n> | a |\n> ^ i\n  ^ c\n%% k\n   d\n",
            "- a\n\n  > | a |\n  > ^ i\n    ^ c\n  %% k\n     d\n",
        ),
        (
            "- a\n+\n| a |\n^ c\n%% k\n  d\n",
            "- a\n\n  | a |\n  ^ c\n  %% k\n    d\n",
        ),
    ] {
        assert_eq!(plus_free(source), free, "{source:?}");
        assert_eq!(html(source), html(free), "{source:?}");
        assert!(!html(source).contains("<p>d</p>"));
    }
}

#[test]
fn a_comment_a_list_would_read_in_is_written_below_the_closer() {
    for source in [
        "::: >\n- x\n:::\n%% k\n^ c\n",
        "::: >\n- x\n:::\n%% k\n%% l\n^ c\n",
        "::: >\n:: t\n: d\n:::\n%% k\n^ c\n",
        "> ::: >\n> - x\n> :::\n> %% k\n> ^ c\n",
        "::: >\nx\n\n%% k\n:::\n^ c\n",
    ] {
        assert_eq!(fmt(source), source, "{source:?}");
    }
    assert_eq!(
        fmt("::: >\n:: t\n: d\n:::\n  %% k\n^ c\n"),
        "::: >\n:: t\n: d\n:::\n%% k\n^ c\n"
    );
}
