//! carve#7990 (C2-H-201, C2-H-165): a profile-degraded resolved cross-reference draws on the derived-text
//! budget where its text is written, and past the budget writes its key. CC-3524 is copied until the spec pin
//! reaches it.

use carve::api::{self, Profile, RenderOptions};
use carve::snippet::{Limits, with_limits};

fn render(body: &str, profile: Profile, limit: usize) -> (String, usize) {
    let src = format!("{{#h}}\n= ABC\n\n{body}\n");
    let mut opts = RenderOptions::default();
    opts.profile = profile;
    let lowered = Limits {
        derived: Some(limit),
        ..Limits::default()
    };
    let out = with_limits(lowered, || {
        api::render_with_diagnostics(src.as_str(), &opts)
    })
    .expect("renders");
    let budget = out
        .diagnostics
        .iter()
        .filter(|d| d.code == "derived-text-budget")
        .count();
    (out.html, budget)
}

#[test]
fn cc_3524_writes_the_key_past_the_budget_and_reports_once() {
    for profile in [Profile::Comment, Profile::Minimal] {
        assert_eq!(
            render("</#h> </#h> </#h>", profile, 3),
            ("<p># ABC</p>\n<p>ABC h h</p>".to_string(), 1)
        );
    }
}

#[test]
fn a_block_degraded_as_a_whole_charges_in_output_order() {
    assert_eq!(
        render("| </#h> | </#h> |", Profile::Comment, 3),
        ("<p># ABC</p>\n<p>ABC | h</p>".to_string(), 1)
    );
}

#[test]
fn a_link_written_as_text_charges_before_a_later_reference() {
    assert_eq!(
        render("[</#h>](javascript:x) </#h>", Profile::Comment, 3),
        ("<p># ABC</p>\n<p>ABC h</p>".to_string(), 1)
    );
}

#[test]
fn a_note_that_is_not_written_charges_nothing() {
    assert_eq!(
        render("a[^n] </#h>\n\n[^n]: </#h>", Profile::Comment, 3),
        ("<p># ABC</p>\n<p>a[^n] ABC</p>".to_string(), 0)
    );
}

#[test]
fn a_render_within_the_budget_is_unchanged() {
    assert_eq!(
        render("</#h> </#h>", Profile::Comment, 6),
        ("<p># ABC</p>\n<p>ABC ABC</p>".to_string(), 0)
    );
}
