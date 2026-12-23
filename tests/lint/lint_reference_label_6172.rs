//! C2-I-077 with C2-I-118 and C2-I-074: the second read of a comment counts what stands open in
//! front of it, and a label may open in a comment that turns into alt text.
use carve::lint::{LintOptions, lint};

fn starts(source: &str) -> Vec<u32> {
    lint(source, &LintOptions::default())
        .iter()
        .filter(|finding| finding.code == "comment-in-reference-label")
        .map(|finding| finding.pos.expect("position").start_offset)
        .collect()
}

#[test]
fn a_label_past_the_depth_cap_is_not_reported() {
    let open = |marks: usize| "*a ".repeat(marks);
    assert_eq!(starts(&format!("{}[x][k %% b]", open(200))), [0; 0]);
    assert_eq!(starts(&format!("{}[x][k\nz %% b]", open(200))), [0; 0]);
    // One mark less leaves room for the pair, and so does a mark that closes in front of it.
    assert_eq!(starts(&format!("{}[x][k %% b]", open(199))), [602]);
    assert_eq!(starts(&format!("{}b*[x][k %% b]", open(200))), [607]);
    // The marks of the first comment turn into alt text.
    assert_eq!(
        starts(&format!("{}![a %% *a [x][k\nz %% b]", open(198))),
        [611]
    );
    // A footnote reference is no opener.
    assert_eq!(starts(&format!("{}[^k %% b]", open(200))), [603]);
}

#[test]
fn many_comments_past_the_depth_cap_read_alike() {
    // Past the limit on second reads a comment is read behind as many openers as stand open.
    let marks = "*a ".repeat(200);
    assert_eq!(
        starts(&format!("{marks}{}", "[x][k %% b]\n".repeat(1_000))),
        [0; 0]
    );
    // Each line leaves its `[k` open, which the next `]` closes at the cap.
    assert_eq!(starts(&"[x\ny][k %% b]\n".repeat(1_000)).len(), 1_000);
    // A read of a comment-only line near its place counts the marks it leaves out.
    assert_eq!(
        starts(&format!("{marks}{}", "![a %%][k\n%% c]\n".repeat(40))),
        [0; 0]
    );
    // The slash closes a mark of its own kind, so the last pair opens.
    let slashes = "/a ".repeat(200);
    let lines = "[x][k %% b]\n".repeat(100);
    assert_eq!(starts(&format!("{slashes}{lines}b/[x][k %% b]")), [1_807]);
    // So does a bracket that opened far back.
    let brackets = "[a ".repeat(199);
    let lines = "[x][k %% b]\n".repeat(500);
    assert_eq!(
        starts(&format!("{brackets}{lines}] *a [x][k %% b]")).len(),
        501
    );
    // A bracket that forms nothing leaves the mark in it open.
    let marks = "*a ".repeat(198);
    let lines = "[x][k %% b]\n".repeat(40);
    assert_eq!(starts(&format!("{marks}[*a ] *a {lines}")), [0; 0]);
}

#[test]
fn a_label_that_opens_in_a_comment_before_is_reported() {
    // With the second comment as text the first line is alt text and `[x%]` the label.
    assert_eq!(starts("![[] %%][\n%%]"), [10]);
    assert_eq!(starts("![a %%][k\nb %% c]"), [11]);
    // No image takes the first comment here.
    assert_eq!(starts("[[] %%][\n%%]"), [0; 0]);
    assert_eq!(starts("![a %%][k\n\nb %% c]"), [0; 0]);
}

#[test]
fn a_read_past_the_budget_keeps_what_decides_the_label() {
    let open = |marks: usize| "*a ".repeat(marks);
    let lines = "[x][k %% b]\n]\n".repeat(100);
    let z = "z".repeat(260);
    // A label that opened some lines above.
    let wrapped = format!("{}{lines}[x][k\n{z}\n{z}\nfoo %% b]", open(198));
    assert_eq!(starts(&wrapped).len(), 101);
    // A note that closes some lines below, so its caret pair is no reference.
    let note = format!("{}{lines}^[note [^foo %% b]\n{z}{z}\n]", open(198));
    assert_eq!(starts(&note).len(), 100);
    // The star between two letters keeps the slash open that `b/` closes.
    let word = format!("{}/a x*y {lines}b* *a *a *a *a b/ [x][k %% b]", open(197));
    assert_eq!(starts(&word).len(), 101);
    // So does one that a failed bracket hands on.
    let failed = format!("{}/a [x*y\n] b* *a *a [x][k %% b]", open(198));
    assert_eq!(starts(&failed), [0; 0]);
}
