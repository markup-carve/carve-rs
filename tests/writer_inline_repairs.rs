#[test]
fn recognize_only_source_blanks_before_line_comments() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":" [a]: u\n\f%%","options":{}}"#,
    );
    assert!(
        report.contains(r#""source":"\\[a]: u\n\f%%\n""#),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn keep_the_reported_sigil_kind_for_bulk_repairs() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"- }{^2*x*\\^[x][x]{# c #}\n\n[^x]: n","options":{}}"#,
    );
    assert!(
        report.contains(r#""source":"- }{\\^2*x*\\^[x][x]{# c #}\n\n[^x]: n\n""#),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn exclude_bracket_contents_from_outer_delimiter_pairing() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"/^[/]/","options":{}}"#,
    );
    assert!(report.contains(r#""source":"/^[/]/\n""#), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn keep_internal_delimiter_runs_before_smart_punctuation_bare() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"/a//--/","options":{}}"#,
    );
    assert!(report.contains(r#""source":"/a//--/\n""#), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn brace_a_pair_when_an_inner_mark_opens_after_code() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"*`a`\\*x*","options":{}}"#,
    );
    assert!(report.contains(r#""source":"{*`a`*x*}\n""#), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn keep_inline_sigils_in_the_nested_block_probe() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"> - a\n- :::#x","options":{}}"#,
    );
    assert!(
        report.contains(r#""source":"> - a\n>   \\- :::#x\n""#),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn allow_a_lone_caret_under_an_unfinished_note() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"^[[^]()","options":{}}"#,
    );
    assert!(report.contains(r#""source":"^[[^]()\n""#), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn repair_the_early_label_closer_before_a_literal_note_sigil() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"[\\][^]()","options":{}}"#,
    );
    assert!(report.contains(r#""source":"[\\][^]()\n""#), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn retire_rejected_forms_before_the_bulk_attempt() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"/a\\/{//--","options":{}}"#,
    );
    assert!(report.contains(r#""source":"/a\\/{//--\n""#), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn retain_direct_repairs_in_the_accepted_pair_form() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"^\\[][/a\\/{//","options":{}}"#,
    );
    assert!(
        report.contains(r#""source":"^\\[]\\[{/a/\\{//}\n""#),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn honor_balanced_brackets_in_unfinished_notes() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"- - ^[ [x]^[x].c}[x] \\]} [^a[(@x)]][].","options":{}}"#,
    );
    assert!(
        report.contains(r#""source":"- - ^[ [x]^[x].c}[x] \\]} [^a[(@x)]][].\n""#),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn prefer_authored_backticks_before_pair_rescue() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"``[][x]_a_\\`x`","options":{}}"#,
    );
    assert!(
        report.contains(r#""source":"``[][x]_a_\\`x`\n""#),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn repair_a_literal_attribute_at_its_opener() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"...\\{k=\"\"}","options":{}}"#,
    );
    assert!(report.contains(r#""source":"...\\{k=\"\"}\n""#), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn retain_the_tag_before_a_following_span() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"\\{#a}*x*","options":{}}"#,
    );
    assert!(report.contains(r#""source":"\\{#a}*x*\n""#), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn restore_quotes_under_a_competing_pair() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"*--{k=\"v\"\\}\\*","options":{}}"#,
    );
    assert!(
        report.contains(r#""source":"\\*--\\{k=\"v\"}*\n""#),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn restore_an_atom_in_a_continued_cell() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"|#x|\n+\\{#a}|","options":{}}"#,
    );
    assert!(
        report.contains(r#""source":"| #x |\n+ \\{#a} |\n""#),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn keep_the_caret_outside_a_reference_label() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"^[^[[^]\\[^][]","options":{}}"#,
    );
    assert!(
        report.contains(r#""source":"^[^[[^]\\[^][]\n""#),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn report_a_link_that_opens_inside_the_intended_label() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"^[[\\[]()","options":{}}"#,
    );
    assert!(report.contains(r#""source":"^\\[[\\[]()\n""#), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
#[test]
fn report_the_collapsed_reference_displacing_an_inline_note() {
    let report = carve::api::json::call(
        r#"{"call":"formatWithDiagnostics","source":"^[[[]()]\\[]","options":{}}"#,
    );
    assert!(
        report.contains(r#""source":"^[\\[[]()\\]\\[]\n""#),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}

#[test]
fn protect_the_first_dash_line_despite_a_later_loss() {
    let report =
        carve::api::json::call(r#"{"call":"formatWithDiagnostics","source":" ---\n---\nx\r"}"#);
    assert!(
        report.contains(r#""source":"\n---\n---\nx\r\n""#),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        1,
        "{report}"
    );
    assert!(
        report.contains(r#""path":"/children/0/children/4/value""#),
        "{report}"
    );
}

#[test]
fn skip_intact_lines_after_a_disappearing_carriage_return() {
    let report =
        carve::api::json::call(r#"{"call":"formatWithDiagnostics","source":"\r\r\na\nb"}"#);
    assert!(report.contains(r#""source":"\r\na\nb\n""#), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        1,
        "{report}"
    );
    assert!(
        report.contains(r#""path":"/children/0/children/0/value""#),
        "{report}"
    );
}

#[test]
fn test_cross_references_at_pair_boundaries() {
    let report =
        carve::api::json::call(r#"{"call":"formatWithDiagnostics","source":"<{/#a>--/a/}"}"#);
    assert!(report.contains(r#""source":"<{/#a>--/a/}\n""#), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
    let report =
        carve::api::json::call(r#"{"call":"formatWithDiagnostics","source":"{/</#a>/a/}"}"#);
    assert!(report.contains(r#""source":"{/</#a>/a/}\n""#), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}

#[test]
fn test_siblings_after_early_note_closers() {
    let report =
        carve::api::json::call(r#"{"call":"formatWithDiagnostics","source":"^[[*x*]\\[]"}"#);
    assert!(
        report.contains(r#""source":"^[\\[*x*\\]\\[]\n""#),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
    let report =
        carve::api::json::call(r#"{"call":"formatWithDiagnostics","source":"^[\\]\\[x][]"}"#);
    assert!(report.contains(r#""source":"^[\\]\\[x][]\n""#), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
    let report =
        carve::api::json::call(r#"{"call":"formatWithDiagnostics","source":"^[[]\\][^[]\\[]]"}"#);
    assert!(
        report.contains(r#""source":"^[[]\\][^[]\\[]]\n""#),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}

#[test]
fn test_a_literal_braced_opener_before_a_dash() {
    let report = carve::api::json::call(r#"{"call":"formatWithDiagnostics","source":"/{/--/"}"#);
    assert!(report.contains(r#""source":"/{/--/\n""#), "{report}");
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}

#[test]
fn test_a_nonempty_quoted_value_in_a_literal_atom() {
    let report =
        carve::api::json::call(r#"{"call":"formatWithDiagnostics","source":"...\\{k=\"v\"}"}"#);
    assert!(
        report.contains(r#""source":"...\\{k=\"v\"}\n""#),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}

#[test]
fn reject_pair_trials_that_only_move_a_closing_brace() {
    let report = carve::api::json::call(
        r####"{"call":"formatWithDiagnostics","source":"/{\\//}//[][x]/=k="}"####,
    );
    assert!(
        report.contains(r####""source":"/{\\//}//[][x]/=k=\n""####),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
    let report =
        carve::api::json::call(r####"{"call":"formatWithDiagnostics","source":"/{\\//}/\\]"}"####);
    assert!(
        report.contains(r####""source":"/{\\//}/\\]\n""####),
        "{report}"
    );
    assert_eq!(
        report.matches(r#""channel":"render-loss""#).count(),
        0,
        "{report}"
    );
}
