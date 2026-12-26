//! `render_diff` of a container with one paragraph on each side keeps its caption and attributes (C2-H-220, C2-H-221).

use carve::api::{self, RenderOptions};
use regex::Regex;

const DEL: &str = "<del class=\"carve-diff\">";
const INS: &str = "<ins class=\"carve-diff\">";
const IMAGE: &str = "![a](b.png)";

fn diff_with(before: &str, after: &str, opts: &RenderOptions) -> String {
    let parse = |source| api::parse(source, &opts.parse_options()).unwrap();
    api::render_diff(&parse(before), &parse(after), opts).unwrap()
}

fn diff(before: &str, after: &str) -> String {
    diff_with(before, after, &RenderOptions::default())
}

fn changed(old: &str, next: &str) -> String {
    format!("{DEL}{old}</del>{INS}{next}</ins>")
}

#[test]
fn a_changed_caption_is_marked_in_its_figure() {
    let caption = changed("cap", "other");
    assert_eq!(
        diff(
            &format!("- {IMAGE}\n  ^ cap\n"),
            &format!("- {IMAGE}\n  ^ other\n")
        ),
        format!(
            "<ul>\n  <li>\n    <figure>\n      <img src=\"b.png\" alt=\"a\">\n      \
             <figcaption>{caption}</figcaption>\n    </figure>\n  </li>\n</ul>"
        )
    );
    assert_eq!(
        diff(
            &format!(":: a\n: {IMAGE}\n  ^ cap\n"),
            &format!(":: a\n: {IMAGE}\n  ^ other\n")
        ),
        format!(
            "<dl>\n  <dt>a</dt>\n  <dd>\n    <figure>\n      <img src=\"b.png\" alt=\"a\">\n      \
             <figcaption>{caption}</figcaption>\n    </figure>\n  </dd>\n</dl>"
        )
    );
}

#[test]
fn each_caption_is_marked_in_its_own_figure() {
    let caption = Regex::new("<figcaption>(.*?)</figcaption>").unwrap();
    let captions = |before: &str, after: &str| -> Vec<String> {
        let html = diff(before, after);
        caption
            .captures_iter(&html)
            .map(|found| found[1].to_string())
            .collect()
    };
    assert_eq!(
        captions(
            "> ![a](x)\n> ^ inner\n^ outer",
            "> ![a](x)\n> ^ inner2\n^ outer"
        ),
        [changed("inner", "inner2"), "outer".to_string()]
    );
    assert_eq!(
        captions(
            "> - ![a](x)\n>   ^ in\n^ out",
            "> - ![a](x)\n>   ^ inn\n^ outer"
        ),
        [changed("in", "inn"), changed("out", "outer")]
    );
}

#[test]
fn a_caption_keeps_raw_html_with_a_caption_tag() {
    let mut opts = RenderOptions::default();
    opts.raw_html = true;
    let source = |word: &str| {
        format!("> q\n^ {word} `<figure><figcaption>`{{=html}}in`</figcaption></figure>`{{=html}}")
    };
    let html = diff_with(&source("a"), &source("b"), &opts);
    let expected = format!(
        "\n  <figcaption>{} <figure><figcaption>in</figcaption></figure></figcaption>\n</figure>",
        changed("a", "b")
    );
    assert!(html.ends_with(&expected), "{html}");
}

#[test]
fn a_lone_image_keeps_the_attributes_of_its_paragraph() {
    assert_eq!(
        diff("- {.k}\n  ![a](x)", "- {.k}\n  ![b](x)"),
        format!(
            "<ul>\n  <li>\n    {DEL}\n      <img src=\"x\" alt=\"a\" class=\"k\">\n    </del>\n    \
             {INS}\n      <img src=\"x\" alt=\"b\" class=\"k\">\n    </ins>\n  </li>\n</ul>"
        )
    );
    for host in [":: t\n: @", "> @"] {
        let source = |alt: &str| {
            let indent = if host.starts_with('>') { "> " } else { "  " };
            host.replace('@', &format!("{{.k}}\n{indent}![{alt}](x)"))
        };
        let html = diff(&source("a"), &source("b"));
        assert_eq!(html.matches("class=\"k\"").count(), 2, "{html}");
    }
}

#[test]
fn a_paragraph_is_a_block_when_its_attributes_alone_changed() {
    assert_eq!(
        diff("- {.k}\n  one\n", "- one\n"),
        format!(
            "<ul>\n  <li>{INS}one</ins>\n    {DEL}\n      <p class=\"k\">one</p>\n    </del>\n  </li>\n</ul>"
        )
    );
    assert_eq!(
        diff("> {.k}\n> one\n", "> one\n"),
        format!(
            "<blockquote>\n  {DEL}\n    <p class=\"k\">one</p>\n  </del>\n  {INS}\n    <p>one</p>\n  </ins>\n</blockquote>"
        )
    );
}

#[test]
fn both_sides_of_every_change_are_shown() {
    let bodies = [
        IMAGE,
        "![a](b.png)\n^ cap",
        "![a](b.png)\n^ other *cap*",
        "{.k}\n![a](b.png)\n^ cap",
        "{.j}\n![a](b.png)\n^ other",
        "![a](c.png)\n^ cap",
        "one",
        "two",
        "{.k}\none",
        "{.j}\none",
        "{.k}\ntwo",
        "{% c %}",
    ];
    let image = Regex::new("<img[^>]*>").unwrap();
    let tags = Regex::new(r"<[^>]*>|\s").unwrap();
    let text = |html: &str| {
        let html = image.replace_all(html, "[image]");
        tags.replace_all(&html, "").into_owned()
    };
    let deleted = Regex::new(r#"(?s)<del class="carve-diff">.*?</del>"#).unwrap();
    let inserted = Regex::new(r#"(?s)<ins class="carve-diff">.*?</ins>"#).unwrap();
    for (lead, indent) in [
        ("- ", "  "),
        ("- [x] ", "      "),
        (":: a\n: ", "  "),
        ("> ", "> "),
    ] {
        let sources =
            bodies.map(|body| format!("{lead}{}\n", body.replace('\n', &format!("\n{indent}"))));
        for before in &sources {
            for after in &sources {
                let html = diff(before, after);
                let render = |source| api::render(source, &RenderOptions::default()).unwrap();
                let (old, next) = (render(before), render(after));
                if old == next {
                    assert_eq!(html, next);
                    continue;
                }
                assert!(html.contains("class=\"carve-diff\""), "{before} to {after}");
                assert_eq!(
                    text(&deleted.replace_all(&html, "")),
                    text(&next),
                    "{before} to {after}"
                );
                assert_eq!(
                    text(&inserted.replace_all(&html, "")),
                    text(&old),
                    "{before} to {after}"
                );
            }
        }
    }
}
