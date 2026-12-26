//! markup-carve/carve#8824: a paragraph that becomes one writing nothing is a deleted block (C2-H-019, C2-H-221).

use carve::api::{self, Profile, RenderOptions};

fn diff(before: &str, after: &str, profile: Profile) -> String {
    let mut opts = RenderOptions::default();
    opts.profile = profile;
    let old = api::parse(before, &opts.parse_options()).expect("before");
    let next = api::parse(after, &opts.parse_options()).expect("after");
    api::render_diff(&old, &next, &opts).expect("diff")
}

fn block(inner: &str, indent: &str) -> String {
    format!("{indent}<del class=\"carve-diff\">\n{indent}  <p>{inner}</p>\n{indent}</del>")
}

#[test]
fn the_old_paragraph_is_a_deleted_block() {
    let full = |a: &str, b: &str| diff(a, b, Profile::Full);
    assert_eq!(full("one\n", "{% c %}\n"), block("one", ""));
    assert_eq!(
        full("*one* two\n", "{% c %}\n"),
        block("<strong>one</strong> two", "")
    );
    assert_eq!(
        full("x\n\none\n", "x\n\n{% c %}\n"),
        format!("<p>x</p>\n{}", block("one", ""))
    );
    assert_eq!(
        diff("[one]{.x}\n", "[]{.x}\n", Profile::Comment),
        block("one", "")
    );
}

#[test]
fn it_stands_in_its_container() {
    let full = |a: &str, b: &str| diff(a, b, Profile::Full);
    assert_eq!(
        full("> one\n", "> {% c %}\n"),
        format!("<blockquote>\n{}\n</blockquote>", block("one", "  "))
    );
    assert_eq!(
        full("- x\n\n  one\n", "- x\n\n  {% c %}\n"),
        format!("<ul>\n  <li>x\n{}\n  </li>\n</ul>", block("one", "    "))
    );
    assert_eq!(
        full("# h\n\none\n", "# h\n\n{% c %}\n"),
        format!(
            "<section id=\"h\">\n  <h1>h</h1>\n{}\n</section>",
            block("one", "  ")
        )
    );
}

#[test]
fn the_other_direction_and_two_empty_paragraphs_keep_their_output() {
    let full = |a: &str, b: &str| diff(a, b, Profile::Full);
    assert_eq!(
        full("{% c %}\n", "one\n"),
        "<p><ins class=\"carve-diff\">one</ins></p>"
    );
    assert_eq!(full("{% c %}\n", "{% d %}\n"), "");
}
