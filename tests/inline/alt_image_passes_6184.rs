//! C2-I-074: a `%%` in the alt text of an image is source, however many passes the content takes
//! and wherever a bracket meets the depth cap (carve-rs#6184).

fn html(source: &str) -> String {
    carve::render(source, &carve::RenderOptions::default())
}

const IMAGE: &str = "<img src=\"u\" alt=\"a [^ %% b] c\">";

#[test]
fn many_comments_behind_a_note_lose_no_image() {
    for count in [8, 10, 40, 400] {
        let shown = html(&format!(
            "x ^[n] ![a [^ %% b] c](u){}",
            "\nx ![ %% hi".repeat(count)
        ));
        assert!(shown.contains(IMAGE), "{count}: {shown}");
        assert_eq!(shown.matches("\nx ![").count(), count);
        assert!(!shown.contains("hi"), "{shown}");
    }
}

#[test]
fn comments_that_hold_markup_lose_no_image() {
    for comment in ["see [d]", "^[ d", "`d", "{% d"] {
        let shown = html(&format!(
            "x ^[n] ![a [^ %% b] c](u){}",
            format!("\nx ![ %% {comment}").repeat(12)
        ));
        assert!(shown.contains(IMAGE), "{comment}: {shown}");
    }
}

#[test]
fn a_bracket_at_the_depth_cap_loses_no_image() {
    for capped in ["[".repeat(201), format!("{}![", "[".repeat(200))] {
        assert_eq!(
            html(&format!("x ![a [^ %% b] c](u) {capped}")),
            format!("<p>x {IMAGE} {capped}</p>")
        );
    }
}

#[test]
fn a_note_and_a_refused_opener_stay_text_past_the_draft_passes() {
    // Later passes are drafts: the nodes of the last one still reach the tree. With other text for
    // the `%%` the last label takes it, so it is a comment (carve#8616).
    let openers = "![a [^".repeat(6);
    let shown = html(&format!(
        "x `c` *b* {openers}![ %% ](u)\n:s: <https://e.x>"
    ));
    assert_eq!(
        shown,
        format!(
            "<p>x <code>c</code> <strong>b</strong> {openers}![\n:s: \
             <a href=\"https://e.x\">https://e.x</a></p>"
        )
    );
}

#[test]
fn more_comments_than_exact_reads_change_no_image_behind_them() {
    let comments = "x ![ %% ^[ see [d]\n".repeat(40);
    let shown = "x ![\n".repeat(40);
    // Long enough that the free reads run out.
    let filler = "word ".repeat(1000);
    for (tail, tail_shown) in [
        ("x ![a [^ %% ](u)", "x ![a [^"),
        (
            "x ![ %% hidden {%\ny ![ %% ](u) end %}",
            "x ![\ny <img src=\"u\" alt=\" %% \"> end %}",
        ),
        ("x ![a [^ %% b] c](u)", &format!("x {IMAGE}")),
    ] {
        assert_eq!(
            html(&format!("{filler}\n{comments}{tail}")),
            format!("<p>{}\n{shown}{tail_shown}</p>", filler.trim_end())
        );
    }
}

#[test]
fn an_image_that_comments_hide_or_change_past_the_exact_reads_is_kept() {
    let hidden = format!("x ![ %% {{# {}\n", "a".repeat(120)).repeat(16);
    let shown = html(&format!("{hidden}x ![ %% {{% #}}\ny ![ %% ](u) end %}}"));
    assert!(
        shown.ends_with("\ny <img src=\"u\" alt=\" %% \"> end %}</p>"),
        "{shown}"
    );
    for count in [8, 12, 40] {
        let changed = format!("x ![ %% {{% {}\n", "a".repeat(245)).repeat(count);
        let shown = html(&format!("{changed}x ![ %% ^[ %}}\ny ![[^[] %% ](u)]"));
        assert!(
            shown.ends_with("\ny <img src=\"u\" alt=\"[^[] %% \">]</p>"),
            "{count}: {shown}"
        );
    }
}

#[test]
fn a_titled_link_in_a_failed_destination_is_kept() {
    let link = "<a href=\"u\" title=\"title\">y</a>";
    assert_eq!(html("[x]([y](u \"title\")"), format!("<p>[x]({link}</p>"));
    assert_eq!(
        html("[w]([x]([y](u \"title\")"),
        format!("<p>[w]([x]({link}</p>")
    );
}

#[test]
fn no_later_comment_takes_an_image_back() {
    let image = "<img src=\"u\" alt=\" %% \">";
    let comments = format!("x ![ %% {{% {}\n", "a".repeat(100)).repeat(25);
    let shown = html(&format!("x ![ %% ](u)\n{comments}end %}}"));
    assert!(
        shown.starts_with(&format!("<p>x {image}\nx ![\n")),
        "{shown}"
    );
    assert!(shown.ends_with("\nend %}</p>"), "{shown}");
}

#[test]
fn an_image_hidden_until_the_last_exact_read_keeps_its_labels() {
    let shown = html(&format!(
        "{}\n{}{}y ![a [^ %% b] c](u) end %}}",
        "word ".repeat(1000),
        "x ![ %% see [d]\n".repeat(12),
        "x ![ %% {%\n".repeat(7)
    ));
    assert!(
        shown.ends_with(&format!("\ny {IMAGE} end %}}</p>")),
        "{shown}"
    );
}

#[test]
fn an_image_behind_more_comments_than_reads_is_kept() {
    let comments = "x ![ %% see [d]\n".repeat(48);
    for (tail, image) in [
        ("y ![a \\] %% b](u)", "<img src=\"u\" alt=\"a ] %% b\">"),
        ("y ![a `]` %% b](u)", "<img src=\"u\" alt=\"a `]` %% b\">"),
        (
            "y ![a %% b\\\\]\n\n[a %% b\\\\]: u",
            "<img src=\"u\" alt=\"a %% b\\\">",
        ),
        (
            "y ![a %% b]\n\n[a %% b]: u",
            "<img src=\"u\" alt=\"a %% b\">",
        ),
        (
            "y ![a \\[ %% b]\n\n[a \\[ %% b]: u",
            "<img src=\"u\" alt=\"a [ %% b\">",
        ),
    ] {
        let shown = html(&format!("{comments}{tail}"));
        assert!(shown.ends_with(&format!("\ny {image}</p>")), "{shown}");
    }
    // A reference without a definition keeps its source.
    let shown = html(&format!("{comments}y ![a %% b][k]"));
    assert!(shown.ends_with("\ny ![a %% b][k]</p>"), "{shown}");
    let links = "x ![ %% [d](u)\n".repeat(48);
    let shown = html(&format!(
        "{links}x ![ %% [d](u) {{%\ny ![a [^ %% b] c](u) end %}}"
    ));
    assert!(
        shown.ends_with(&format!("\ny {IMAGE} end %}}</p>")),
        "{shown}"
    );
    // The unclosed code span of the comment in front hides every second opener.
    let shown = html(&format!(
        "{}\n{}x ](u)",
        "word ".repeat(500),
        "x ![ %% `\n".repeat(11)
    ));
    assert!(
        shown.ends_with("x <img src=\"u\" alt=\" %% `\nx ![ %% `\nx \"></p>"),
        "{shown}"
    );
}

#[test]
fn an_image_among_links_in_comments_is_kept() {
    let comments = "x ![ %% [d](u) ^[\n".repeat(48);
    let shown = html(&format!("{comments}y ![[^[] %% ](u)]"));
    let image = "<img src=\"u\" alt=\"[^[] %% \">";
    assert!(shown.ends_with(&format!("\ny {image}]</p>")), "{shown}");
    let comments = "x ![ %% ]\n".repeat(48);
    let shown = html(&format!("{comments}x ![ %% ^[\ny ![[^[] %% ](u)]"));
    assert!(shown.ends_with(&format!("\ny {image}]</p>")), "{shown}");
    let alt = format!("[^[] {}%% b", "![b] ".repeat(8));
    let shown = html(&format!("{comments}y ![{alt}](u)"));
    let image = format!("<img src=\"u\" alt=\"{alt}\">");
    assert!(shown.ends_with(&format!("\ny {image}</p>")), "{shown}");
    // The image in front was read before the bound was reached.
    let comments = "x ![ %% [d](u) {%\n".repeat(48);
    let tail = "end %}\nx ![ %% ^[\ny ![ %% [^]](u)";
    let shown = html(&format!("x ![ %% ](z)\n{comments}{tail}"));
    let image = "<p>x <img src=\"z\" alt=\" %% \">";
    assert!(shown.starts_with(image), "{shown}");
}

/// carve-rs#6192: past the exact reads each opener is read on its own, not guessed from the raw
/// brackets.
#[test]
fn an_image_behind_comments_that_mislead_the_raw_brackets_is_kept() {
    let see = "x ![ %% see [d]\n".repeat(48);
    for (source, end) in [
        // A note opener in a comment changes the brackets behind it.
        (
            format!(
                "{}x ![ %% ^[\ny ![[^[] %% ](u)]",
                "x ![ %% [d!](u)\n".repeat(48)
            ),
            "y <img src=\"u\" alt=\"[^[] %% \">]</p>".to_string(),
        ),
        // A closer in a code span, with more openers behind it than a guess may spare.
        (
            format!("{see}y ![`]`{} %% b](u)", " ![b]".repeat(8)),
            format!(
                "y <img src=\"u\" alt=\"`]`{} %% b\"></p>",
                " ![b]".repeat(8)
            ),
        ),
        // The image is the last bracket the depth cap lets open.
        (
            format!("{see}y {}![a %% [d](u)", "[".repeat(151)),
            format!("{}<img src=\"u\" alt=\"a %% [d\"></p>", "[".repeat(151)),
        ),
        // A label that starts with a caret is no reference.
        (
            format!("{}y ![a %% b](u) end %}}", "x ![ %% {% ][^d]\n".repeat(48)),
            "y <img src=\"u\" alt=\"a %% b\"> end %}</p>".to_string(),
        ),
    ] {
        let shown = html(&source);
        assert!(shown.ends_with(&end), "{shown}");
    }
}

/// carve-rs#6192: comments that hide one another take a read each.
#[test]
fn comments_that_hide_one_another_change_no_image_behind_them() {
    let lines: String = "cacccaaaccaaaaacca"
        .chars()
        .map(|line| {
            if line == 'c' {
                "x ![ %% `\n"
            } else {
                "x ![ %% {#\n"
            }
        })
        .collect();
    let shown = html(&format!(
        "{lines}x ![`](u)](u) %% ]\n{}",
        "word ".repeat(300)
    ));
    let image = shown.find("<img").unwrap();
    assert_eq!(shown[..image].matches('\n').count(), 9, "{shown}");
}

#[test]
fn a_note_or_the_depth_cap_leaves_the_image_undecided() {
    let see = |count: usize| "x ![ %% see [d]\n".repeat(count);
    for (source, end) in [
        // The note closes with caret pairs as brackets, the reference behind it is one.
        (
            format!("{}y ![ %% ^[[^[]]] [^[]](u)", see(48)),
            "y <img src=\"u\" alt=\" %% ^[[^[]]] [^[]\"></p>",
        ),
        // The `^[` stands in a comment, so the reference behind it is one.
        (
            format!(
                "[ %% %%[d!]^[n](u)\n{}x ![ %% ^[\ny ![[^[]$` %% ](u][d])]",
                "x ![ %% %%[d!]^[n](u)\n".repeat(30)
            ),
            "y <img src=\"u][d]\" alt=\"[^[]$` %% \">]</p>",
        ),
        // The first image takes its brackets out of the depth in front of the second.
        (
            format!("{}y ![ %% ](u)\nz ![a %% [d] t](url)", see(198)),
            "z <img src=\"url\" alt=\"a %% [d] t\"></p>",
        ),
        // Below the cap a destination takes the `{%` that hides the closer at the cap.
        (
            format!("{}w ![ %% [\ny ![a %% :e[[b]({{%)] ](url) %}}", see(196)),
            "y <img src=\"url\" alt=\"a %% :e[[b]({%)] \"> %}</p>",
        ),
    ] {
        let shown = html(&source);
        assert!(shown.ends_with(end), "{shown}");
    }
}
