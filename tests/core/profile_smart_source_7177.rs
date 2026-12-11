//! C2-H-165, C2-H-078, C2-H-143: degraded smart punctuation is its source with smart typography off (carve#7177).

use carve::api::{self, Profile, RenderOptions};

fn render(smart_typography: bool) -> (String, usize) {
    let opts = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Comment;
        value.smart_typography = smart_typography;
        value
    };
    let rendered = api::render_with_diagnostics("\"Q\" it's -- a... b\n", &opts).expect("renders");
    let degraded = rendered
        .diagnostics
        .iter()
        .filter(|d| d.code == "profile-construct-degraded")
        .count();
    (rendered.html, degraded)
}

#[test]
fn degraded_smart_punctuation_is_its_source_without_smart_typography() {
    assert_eq!(
        render(false),
        ("<p>\"Q\" it's -- a... b</p>".to_string(), 5)
    );
}

#[test]
fn degraded_smart_punctuation_keeps_its_glyph_with_smart_typography() {
    assert_eq!(render(true), ("<p>“Q” it’s – a… b</p>".to_string(), 5));
}
