#[test]
fn html_whitespace_keeps_image_runs_in_one_paragraph() {
    let image = r#"<img src="" alt="">"#;
    let options = carve::RenderOptions::default();
    for space in ['\r', '\x0c'] {
        let list = carve::render(&format!("- ![]()![](){space}"), &options);
        assert_eq!(
            list,
            format!("<ul>\n  <li><p>{image}{image}{space}</p></li>\n</ul>")
        );
        let desc = carve::render(&format!(":: t\n: ![](){space}![]()"), &options);
        assert!(desc.contains(&format!("<dd><p>{image}{space}{image}</p></dd>")));
    }
    assert!(!carve::render("- ![]()x![]()", &options).contains("<p>"));
}

#[test]
fn only_visible_breaks_separate_images() {
    let mut br = carve::RenderOptions::default();
    br.soft_break = carve::options::SoftBreak::Br;
    for source in ["- ![](a)\x0c![](b)\\\n  %% foo", "- ![](a)![](b)\n  %% foo"] {
        let html = carve::render(source, &br);
        assert!(html.contains("<li><p><img"));
        assert_eq!(
            html,
            carve::render(source, &carve::RenderOptions::default())
        );
    }
    assert!(!carve::render("- ![](a)\n  ![](b)", &br).contains("<p>"));
}
