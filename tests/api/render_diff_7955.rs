use carve::api::{self, RenderOptions};
use carve::options::Profile;

fn diff(before: &str, after: &str, opts: &RenderOptions) -> String {
    let old = api::parse(before, &opts.parse_options()).unwrap();
    let next = api::parse(after, &opts.parse_options()).unwrap();
    api::render_diff(&old, &next, opts).unwrap()
}

fn profile(profile: Profile) -> RenderOptions {
    let mut opts = RenderOptions::default();
    opts.profile = profile;
    opts
}

#[test]
fn dr_018_a_degraded_description_list_diffs_as_its_paragraphs() {
    let html = diff(":: t\n: d\n", ":: t\n: e\n", &profile(Profile::Comment));
    assert_eq!(
        html,
        "<p>t</p>\n<p><del class=\"carve-diff\">d</del><ins class=\"carve-diff\">e</ins></p>"
    );
}

#[test]
fn a_task_item_keeps_the_label_of_its_authored_blocks() {
    let fence = "```";
    let before = format!("- [ ] one two\n\n  {fence}\n  c\n  {fence}\n");
    let after = format!("- [ ] one three\n\n  {fence}\n  c\n  {fence}\n");
    let opts = profile(Profile::Minimal);
    let html = diff(&before, &after, &opts);
    let rendered = api::render(&after, &opts).unwrap();
    let labels = |html: &str| {
        html.split("aria-label=\"")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    // carve#7954: the item is compared block by block, under the after tree's label.
    assert_eq!(labels(&html), ["one three"]);
    assert_eq!(labels(&html), labels(&rendered));
}

#[test]
fn a_degraded_heading_diffs_as_its_paragraph() {
    let html = diff("# old\n", "# new\n", &profile(Profile::Comment));
    assert_eq!(
        html,
        "<p># <del class=\"carve-diff\">old</del><ins class=\"carve-diff\">new</ins></p>"
    );
}

#[test]
fn a_degraded_block_writes_the_text_of_its_cross_reference() {
    let tail = "\n{#e1}\n$$`E=mc^2`\n^ Equation #: Mass\n";
    let html = diff(
        &format!(":: t\n: See </#e1> old\n{tail}"),
        &format!(":: t\n: See </#e1> new\n{tail}"),
        &profile(Profile::Comment),
    );
    assert_eq!(
        html,
        "<p>t</p>\n<p>See Equation 1 <del class=\"carve-diff\">old</del><ins class=\"carve-diff\">new</ins></p>\n<p>E=mc^2</p>\n<p>Equation 1: Mass</p>"
    );
}

#[test]
fn task_items_whose_degraded_labels_collide_keep_their_own_labels() {
    let fence = "```";
    let first = format!("- [ ] one two\n\n  {fence}\n  c\n  {fence}\n");
    let second = format!("- [x] one\n\n  {fence}\n  two c\n  {fence}\n");
    let opts = profile(Profile::Minimal);
    let html = diff(&format!("{first}\n{second}"), &second, &opts);
    let labels = html
        .split("aria-label=\"")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap())
        .collect::<Vec<_>>();
    assert!(labels.contains(&"one two"), "{html}");
    assert_eq!(labels.last(), Some(&"one"), "{html}");
}

#[test]
fn a_deleted_task_item_keeps_its_label_after_a_kept_one_that_collides() {
    let fence = "```";
    let kept = format!("- [ ] one two\n\n  {fence}\n  c\n  {fence}\n");
    let gone = format!("- [x] one\n\n  {fence}\n  two c\n  {fence}\n");
    let opts = profile(Profile::Minimal);
    let html = diff(
        &format!("{kept}\npara\n\n{gone}"),
        &format!("{kept}\npara\n"),
        &opts,
    );
    let labels = html
        .split("aria-label=\"")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(labels, ["one two", "one"], "{html}");
}

#[test]
fn a_degraded_heading_takes_the_heading_shift_and_render_symbols() {
    let mut opts = profile(Profile::Comment);
    opts.heading_shift = 1;
    let html = diff("# old\n", "# new\n", &opts);
    assert_eq!(
        html,
        "<p>## <del class=\"carve-diff\">old</del><ins class=\"carve-diff\">new</ins></p>"
    );
    assert_eq!(api::render("# new\n", &opts).unwrap(), "<p>## new</p>");
}

#[test]
fn a_degraded_cross_reference_names_its_target_with_the_render_symbols() {
    let mut opts = profile(Profile::Comment);
    opts.symbols.insert("eqn".into(), "Eq.".into());
    let tail = "\n{#e1}\n$$`E=mc^2`\n^ :eqn: #: Mass\n";
    let html = diff(
        &format!(":: t\n: See </#e1> old\n{tail}"),
        &format!(":: t\n: See </#e1> new\n{tail}"),
        &opts,
    );
    // carve-js output; carve-rs render drops the text of a degraded cross-reference (#5738).
    assert_eq!(
        html.lines().nth(1),
        Some(
            "<p>See Eq. 1 <del class=\"carve-diff\">old</del><ins class=\"carve-diff\">new</ins></p>"
        )
    );
}
