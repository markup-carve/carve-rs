//! Exact formatter bytes and loss paths for source-backed repairs.
use carve::api::{Carve, DiagnosticChannel, FormatOptions};

fn check(source: &str, expected: &str, paths: &[&str]) {
    let report = Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .expect("format source");
    assert_eq!(report.source, expected, "{source:?}");
    let losses: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| d.channel == DiagnosticChannel::RenderLoss)
        .map(|d| d.path.as_deref().unwrap_or_default())
        .collect();
    assert_eq!(losses, paths, "{source:?}");
}

#[test]
fn recognize_only_source_blanks_before_line_comments() {
    check(" [a]: u\n\x0c%%", "\\[a]: u\n\x0c%%\n", &[]);
}

#[test]
fn keep_the_reported_sigil_kind_for_bulk_repairs() {
    check(
        "- }{^2*x*\\^[x][x]{# c #}\n\n[^x]: n",
        "- }{\\^2*x*\\^[x][x]{# c #}\n\n[^x]: n\n",
        &[],
    );
}

#[test]
fn exclude_bracket_contents_from_outer_delimiter_pairing() {
    check("/^[/]/", "/^[/]/\n", &[]);
}

#[test]
fn keep_internal_delimiter_runs_before_smart_punctuation_bare() {
    check("/a//--/", "/a//--/\n", &[]);
}

#[test]
fn brace_a_pair_when_an_inner_mark_opens_after_code() {
    check("*`a`\\*x*", "{*`a`*x*}\n", &[]);
}

#[test]
fn keep_inline_sigils_in_the_nested_block_probe() {
    check("> - a\n- :::#x", "> - a\n>   \\- :::#x\n", &[]);
}

#[test]
fn allow_a_lone_caret_under_an_unfinished_note() {
    check("^[[^]()", "^[[^]()\n", &[]);
    check("x^[[^](/u)", "x^[[^](/u)\n", &[]);
    check("x^[[\\^](/u)", "x^[[^](/u)\n", &[]);
    check("x^[[^]{.c}", "x^[[^]{.c}\n", &[]);
}

#[test]
fn repair_the_early_label_closer_before_a_literal_note_sigil() {
    check("[\\][^]()", "[\\][^]()\n", &[]);
}

#[test]
fn retire_rejected_forms_before_the_bulk_attempt() {
    check("/a\\/{//--", "/a\\/{//--\n", &[]);
}

#[test]
fn retain_direct_repairs_in_the_accepted_pair_form() {
    check("^\\[][/a\\/{//", "^\\[]\\[{/a/\\{//}\n", &[]);
}

#[test]
fn honor_balanced_brackets_in_unfinished_notes() {
    check(
        "- - ^[ [x]^[x].c}[x] \\]} [^a[(@x)]][].",
        "- - ^[ [x]^[x].c}[x] \\]} [^a[(@x)]][].\n",
        &[],
    );
}

#[test]
fn prefer_authored_backticks_before_pair_rescue() {
    check("``[][x]_a_\\`x`", "``[][x]_a_\\`x`\n", &[]);
    check("> ``[][x]_a_\\`x`", "> ``[][x]_a_\\`x`\n", &[]);
}

#[test]
fn repair_a_literal_attribute_at_its_opener() {
    check("...\\{k=\"\"}", "...\\{k=\"\"}\n", &[]);
}

#[test]
fn retain_the_tag_before_a_following_span() {
    check("\\{#a}*x*", "\\{#a}*x*\n", &[]);
}

#[test]
fn restore_quotes_under_a_competing_pair() {
    check("*--{k=\"v\"\\}\\*", "\\*--\\{k=\"v\"}*\n", &[]);
}

#[test]
fn restore_an_atom_in_a_continued_cell() {
    check("|#x|\n+\\{#a}|", "| #x |\n+ \\{#a} |\n", &[]);
}

#[test]
fn keep_the_caret_outside_a_reference_label() {
    check("^[^[[^]\\[^][]", "^[^[[^]\\[^][]\n", &[]);
}

#[test]
fn report_a_link_that_opens_inside_the_intended_label() {
    check("^[[\\[]()", "^\\[[\\[]()\n", &[]);
}

#[test]
fn report_the_collapsed_reference_displacing_an_inline_note() {
    check("^[[[]()]\\[]", "^[\\[[]()\\]\\[]\n", &[]);
}

#[test]
fn protect_the_first_dash_line_despite_a_later_loss() {
    check(
        " ---\n---\nx\r",
        "\n---\n---\nx\r\n",
        &["/children/0/children/4/value"],
    );
}

#[test]
fn skip_intact_lines_after_a_disappearing_carriage_return() {
    check(
        "\r\r\na\nb",
        "\r\na\nb\n",
        &["/children/0/children/0/value"],
    );
}

#[test]
fn cross_references_at_pair_boundaries() {
    check("<{/#a>--/a/}", "<{/#a>--/a/}\n", &[]);
    check("{/</#a>/a/}", "{/</#a>/a/}\n", &[]);
}

#[test]
fn siblings_after_early_note_closers() {
    check("^[[*x*]\\[]", "^[\\[*x*\\]\\[]\n", &[]);
    check("^[\\]\\[x][]", "^[\\]\\[x]\\[]\n", &[]);
    check("^[[]\\][^[]\\[]]", "^[\\[\\]\\]\\[^\\[\\]\\[\\]]\n", &[]);
}

#[test]
fn a_literal_braced_opener_before_a_dash() {
    check("/{/--/", "/{/--/\n", &[]);
}

#[test]
fn a_nonempty_quoted_value_in_a_literal_atom() {
    check("...\\{k=\"v\"}", "...\\{k=\"v\"}\n", &[]);
}

#[test]
fn reject_pair_trials_that_only_move_a_closing_brace() {
    check("/{\\//}//[][x]/=k=", "/{\\//}//[][x]/=k=\n", &[]);
    check("/{\\//}/\\]", "/{\\//}/\\]\n", &[]);
}

#[test]
fn keep_cell_padding_when_a_literal_attribute_swallows_quotes() {
    for first in ["#x", "/x/", "@x", "--", "{_x_}"] {
        let input = format!("|{first}|\n+\\{{k=\"v\"}}|");
        let expected = format!("| {first} |\n+ \\{{k=\"v\"}} |\n");
        check(&input, &expected, &[]);
        check(&expected, &expected, &[]);
    }
}

#[test]
fn keep_a_language_loss_on_text_joined_to_flattened_content() -> Result<(), carve::api::Error> {
    use carve::api::{TreeReadOptions, WriteOptions, decode_tree};
    let tree = decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[
          {"type":"paragraph","children":[
            {"type":"text","value":"été","lang":"fr"},
            {"type":"small_caps","children":[{"type":"text","value":"x"},{"type":"code","value":"y"}]}
          ]}
        ]}"#,
        &TreeReadOptions::default(),
    )?;
    let result = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(result.source, "été{:fr}x`y`\n");
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .map(|d| d.path.as_deref())
        .collect();
    assert_eq!(
        paths,
        [
            Some("/children/0/children/0"),
            Some("/children/0/children/1")
        ]
    );
    Ok(())
}

#[test]
fn repeated_literal_attributes_repair_each_opener_once() {
    let source = r"x\{#a} ".repeat(4096);
    check(&source, &format!("{}\n", source.trim_end()), &[]);
}

#[test]
fn caret_links_retire_only_their_own_repairs() {
    let source = r"\^\[\^[\[]() \#x ".repeat(512);
    check(&source, &format!("{}\n", source.trim_end()), &[]);
}

#[test]
fn repeated_pairs_drop_only_their_own_closers() {
    let once = r"/a{\//} ";
    let source = format!("{}{}", r"x\{#a} ".repeat(512), once.repeat(512));
    check(source.trim_end(), &format!("{}\n", source.trim_end()), &[]);
}
