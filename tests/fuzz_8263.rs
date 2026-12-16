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
