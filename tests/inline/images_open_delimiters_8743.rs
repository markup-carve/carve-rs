//! carve#8743: past the depth limit of 200 the lines read as text, and the images behind it still
//! form (C2-I-118, C2-I-074).
fn to_html(source: &str) -> String {
    carve::render(source, &carve::RenderOptions::default())
}

const GROUP: &str = "![^[ %% ]\n![[^x][[ %% ]](u)]*x\n";

#[test]
fn images_form_behind_lines_that_leave_a_delimiter_open() {
    for (count, images) in [(90, 91), (135, 136), (160, 161), (180, 181), (250, 200)] {
        let html = to_html(&format!("{}![a %% b](v)\n", GROUP.repeat(count)));
        assert_eq!(html.matches("<img").count(), images, "{count} groups");
    }
}

#[test]
fn images_form_behind_lines_that_leave_an_image_open() {
    for count in [50, 150] {
        let html = to_html(&"![^[ %% ]\n![[^x][[ %% ]](u)]\n".repeat(count));
        assert_eq!(html.matches("<img").count(), count, "{count} groups");
    }
}
