//! C2-H-165 and C2-X-032 use the fallback when the profile excludes a block.
use carve::api::json::call;

#[test]
fn degraded_tabs_keep_title_and_body_in_order() {
    let output = call(
        r#"{"call":"renderWithDiagnostics","source":":::: tabs\n::: tab \"One\"\nBody\n:::\n::::","options":{"profile":"comment","extensions":["carve.tabs"]}}"#,
    );
    assert!(
        output.contains(r#""html":"<p>One</p>\n<p>Body</p>""#),
        "{output}"
    );
    assert_eq!(output.matches("profile-construct-degraded").count(), 1);
}

#[test]
fn empty_fallback_keeps_the_inner_blank_line() {
    let output = call(
        r#"{"call":"render","source":"{x}\n:::details","options":{"extensions":["carve.details"]}}"#,
    );
    assert!(
        output.contains(r#""html":"<div x=\"\">\n\n</div>""#),
        "{output}"
    );
}

#[test]
fn fallback_fence_uses_core_figure_attributes() {
    let output = call(
        r#"{"call":"render","source":"{alt}\n```img\n```\n^ x","options":{"extensions":["carve.imgFence.img"]}}"#,
    );
    assert!(output.contains(r#""html":"<figure alt=\"\">\n  <pre><code class=\"language-img\"></code></pre>\n  <figcaption>x</figcaption>\n</figure>""#), "{output}");
}

#[test]
fn either_spoiler_name_registers_the_inline_matcher() {
    let output = call(
        r#"{"call":"render","source":":spoiler[]","options":{"extensions":["carve.spoilerBlock"]}}"#,
    );
    assert!(output.contains(r#""html":"<p></p>""#), "{output}");
}

#[test]
fn either_spoiler_name_registers_the_block_matcher() {
    let output = call(
        r#"{"call":"render","source":"::: spoiler\nx\n:::","options":{"extensions":["carve.spoiler"]}}"#,
    );
    assert!(output.contains(r#""html":"<p>x</p>""#), "{output}");
}

#[test]
fn a_tab_before_the_name_keeps_the_div_anonymous() {
    let output = call(
        r#"{"call":"render","source":"::: \tdetails","options":{"extensions":["carve.details"]}}"#,
    );
    assert!(output.contains(r#""html":"<div>\n\n</div>""#), "{output}");
}

#[test]
fn formatter_does_not_promote_a_class_to_a_claimed_name() {
    let output = call(
        r#"{"call":"format","source":"{.details}\n:::","options":{"extensions":["carve.details"]}}"#,
    );
    assert!(
        output.contains(r#""source":"{.details}\n:::\n\n:::\n""#),
        "{output}"
    );
}

#[test]
fn bracketed_extension_content_stays_inline() {
    let output =
        call(r#"{"call":"format","source":":term[ ]","options":{"extensions":["carve.term"]}}"#);
    assert!(output.contains(r#""source":":term[ ]\n""#), "{output}");
}

#[test]
fn quote_marker_in_an_extension_stays_inline() {
    let output =
        call(r#"{"call":"format","source":":term[>]","options":{"extensions":["carve.term"]}}"#);
    assert!(output.contains(r#""source":":term[>]\n""#), "{output}");
}

#[test]
fn abbreviation_boundaries_survive_claimed_inline_readback() {
    for request in [
        r#"{"call":"formatWithDiagnostics","source":"*[A]: B\n*a*:term[A]","options":{"extensions":["carve.term"]}}"#,
        r#"{"call":"formatWithDiagnostics","source":"*[a]: y\n:cite[a]x","options":{"extensions":["carve.cite"]}}"#,
    ] {
        let output = call(request);
        assert!(output.contains(r#""diagnostics":[]"#), "{output}");
    }
}

#[test]
fn an_isolated_citation_may_have_a_plain_fallback_for_an_abbreviation() {
    let output = call(
        r#"{"call":"formatWithDiagnostics","source":"*[A]: B\n*a* :cite[A]","options":{"extensions":["carve.cite"]}}"#,
    );
    assert!(output.contains(r#""diagnostics":[]"#), "{output}");
}

#[test]
fn unwrapped_fence_keeps_its_language_on_the_code_block() {
    let output = call(
        r#"{"call":"render","source":"{:fr}\n```math\na\n```","options":{"extensions":["carve.mathBlock"]}}"#,
    );
    assert!(
        output.contains(
            r#""html":"<pre lang=\"fr\"><code class=\"language-math\">a\n</code></pre>""#
        ),
        "{output}"
    );
}

#[test]
fn joint_spoiler_matchers_do_not_select_an_unrequested_renderer() {
    let output = call(
        r#"{"call":"renderWithDiagnostics","source":":::spoiler\nx\n:::","options":{"extensions":["carve.spoiler","carve.spoilerBlock"],"renderers":{"carve.spoiler":"standard"}}}"#,
    );
    assert!(output.contains(r#""html":"<p>x</p>""#), "{output}");
    assert!(output.contains("extension-fallback-rendered"), "{output}");
}

#[test]
fn standard_renderers_prefer_the_claimed_language_part() {
    let output = call(
        r#"{"call":"render","source":":spoiler[x]{lang=de :fr}","options":{"extensions":["carve.spoiler"],"renderers":{"carve.spoiler":"standard"}}}"#,
    );
    assert!(
        output.contains(r#""html":"<p><span class=\"spoiler\" lang=\"fr\">x</span></p>""#),
        "{output}"
    );
}

#[test]
fn nested_fallback_keeps_the_document_note_and_link() {
    let report = call(
        r#"{"call":"renderWithDiagnostics","source":":::: details\n::: spoiler\nx[^k] [link][k]\n:::\n::::\n\n[^k]: outer\n\n[k]: /outer","options":{"extensions":["carve.details","carve.spoiler"],"renderers":{"carve.details":"standard"}}}"#,
    );
    assert!(
        report.contains(r##"id=\"fnref1\" href=\"#fn1\""##),
        "{report}"
    );
    assert!(report.contains(r#"href=\"/outer\">link</a>"#), "{report}");
    assert_eq!(report.matches("doc-endnotes").count(), 1);
}

#[test]
fn duplicate_authored_ids_do_not_combine_inline_notes() {
    let report = call(
        r#"{"call":"renderWithDiagnostics","source":"::: details\na^[one]{#z} b^[two]{#z}\n:::","options":{"extensions":["carve.details"],"renderers":{"carve.details":"standard"}}}"#,
    );
    for number in [1, 2] {
        let target = format!(r##"id=\"z\" href=\"#fn{number}\""##);
        assert!(report.contains(&target), "{report}");
    }
    assert_eq!(report.matches("doc-endnotes").count(), 1);
    assert!(report.contains("duplicate-id"));
}

#[test]
fn inline_content_callbacks_resolve_nested_fallback_links_and_notes() {
    let report = call(
        r#"{"call":"renderWithDiagnostics","source":":term[:spoiler[[link][k] x[^n]]]\n\n[k]: /url\n\n[^n]: foot","options":{"extensions":["carve.term","carve.spoilerBlock"],"renderers":{"carve.term":"standard"}}}"#,
    );
    assert!(report.contains(r#"href=\"/url\">link</a>"#), "{report}");
    assert!(
        report.contains(r##"id=\"fnref1\" href=\"#fn1\""##),
        "{report}"
    );
    assert_eq!(report.matches("doc-endnotes").count(), 1);
}
