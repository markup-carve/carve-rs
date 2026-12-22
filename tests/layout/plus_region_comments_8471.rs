//! Comment lines and held blank lines in a plus region, and a comment line that closes a quote.
use carve::options::RenderOptions;

fn html(source: &str) -> String {
    carve::render(source, &RenderOptions::default())
}

fn tree(source: &str) -> serde_json::Value {
    fn strip(v: &mut serde_json::Value) {
        if let Some(map) = v.as_object_mut() {
            map.retain(|key, _| !matches!(key.as_str(), "pos" | "segments" | "srcByteLength"));
            map.values_mut().for_each(strip);
        } else if let Some(items) = v.as_array_mut() {
            items.iter_mut().for_each(strip);
        }
    }
    let text = carve::tree_json(source, &RenderOptions::default());
    let mut value = serde_json::from_str(&text).unwrap_or_default();
    strip(&mut value);
    value
}

/// C2-B-137, C2-B-249: the region reads a comment line as the plus-free form does.
#[test]
fn a_comment_line_keeps_the_target_open() {
    for (attached, plain) in [
        ("- +\n| a |\n%% c\n^ cap\n", "- | a |\n  %% c\n  ^ cap\n"),
        ("- +\n| a |\n%% c\n| b |\n", "- | a |\n  %% c\n  | b |\n"),
        ("- +\n:: x\n%% c\n: y\n", "- :: x\n  %% c\n  : y\n"),
        ("- +\n# h\n%% c\n more\n", "- # h\n  %% c\n   more\n"),
        ("- +\n1. ***\n%% c\n2. k\n", "- 1. ***\n  %% c\n  2. k\n"),
        ("- +\n> ```\n%% k\n^ c\n", "- > ```\n  %% k\n  ^ c\n"),
        (
            "> a\n+\n:: x\n%% c\n%% d\n: y\n",
            "> a\n>\n> :: x\n> %% c\n> %% d\n> : y\n",
        ),
    ] {
        assert_eq!(tree(attached), tree(plain), "{attached}");
    }
    assert!(html("- +\n| a |\n%% c\n^ cap\n").contains("<caption>cap</caption>"));
    assert!(html("- +\n:: x\n%% c\n: y\n").contains("<dd>y</dd>"));
}

#[test]
fn a_region_marker_still_ends_the_region() {
    let out = html("- +\n| a |\n%% #region r\n^ cap\n");
    assert!(out.ends_with("</ul>\n<p>^ cap</p>"), "{out}");
}

/// C2-B-137, C2-B-147 (carve#8474).
#[test]
fn a_comment_line_that_closes_a_quote_keeps_its_caption() {
    let figure = "<figure>\n  <blockquote>\n    <pre><code></code></pre>\n  </blockquote>\n  <figcaption>c</figcaption>\n</figure>";
    assert_eq!(html("> ```\n%% k\n^ c\n"), figure);
    assert_eq!(html("> ```\n%% k\n%% l\n^ c\n"), figure);
    for source in ["> %%%\n%% k\n^ c\n", "- > ```\n%% k\n  ^ c\n"] {
        assert!(
            html(source).contains("<figcaption>c</figcaption>"),
            "{source}"
        );
    }
    for source in ["> ```\n%% k\n\n^ c\n", "- ```\n%% k\n^ c\n"] {
        assert!(!html(source).contains("figcaption"), "{source}");
    }
}

/// C2-B-052, C2-B-250 (carve#8478): blank lines that an open body holds back count.
#[test]
fn three_held_blank_lines_end_the_target_list() {
    for (target, next, after) in [
        (":: x\n: ```", ":: y", "<dl>\n  <dt>y</dt>\n</dl>"),
        ("1. ```", "2. y", "<ol start=\"2\">\n  <li>y</li>\n</ol>"),
        (
            "1. ::: note",
            "2. y",
            "<ol start=\"2\">\n  <li>y</li>\n</ol>",
        ),
    ] {
        let out = html(&format!("- +\n{target}\n\n\n\n{next}\n"));
        assert!(out.ends_with(&format!("</ul>\n{after}")), "{out}");
        // Two blank lines keep the list, and with it the region.
        let out = html(&format!("- +\n{target}\n\n\n{next}\n"));
        assert!(out.ends_with("</ul>") && out.contains('y'), "{out}");
    }
}

/// C2-B-250: the `plus-attach` fix leaves a comment that closes the target outside its range.
#[test]
fn the_fix_ends_before_a_comment_that_closes_the_target() {
    let fixed = |source: &str| {
        let form = carve::block::scan(&carve::source::Source::new(source)).plus;
        form.into_iter().next().map(|form| form.outcome)
    };
    for (source, plain) in [
        ("- +\n1. %%%\n%% c\n%% d\n2. y\n", "- 1. %%%"),
        ("- +\n:: x\n: ```\n%% c\n:: y\n", "- :: x\n  : ```"),
        ("- +\n> ```\n%% c\nz\n", "- > ```\n  %% c"),
        ("- +\n1. - ```\n%% c\nz\n", "- 1. - ```\n  %% c"),
    ] {
        match fixed(source) {
            Some(carve::block::plus::Outcome::Attached { text, .. }) => {
                assert_eq!(text.trim_end(), plain, "{source}");
            }
            other => panic!("{source}: {other:?}"),
        }
    }
}
