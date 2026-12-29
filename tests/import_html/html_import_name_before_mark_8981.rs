//! carve#8981: a delimiter behind a mention, a tag or an abbreviation stands behind the last letter of its name, so it
//! opens nothing (C2-I-047) and takes no backslash with the kind that the first delimiter reports (C2-W-088). The
//! expected bytes are carve-php's.

use carve::api::{self, Carve, FormatOptions, ImportOptions, TreeReadOptions, WriteOptions};

const MENTION: &str = "<span class=\"mention\"><strong>@u</strong></span>";

fn check(html: &str, expected: &str) {
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    assert_eq!(imported.source, expected, "{html}");
    assert!(
        imported.diagnostics.is_empty(),
        "{html}: {:?}",
        imported.diagnostics
    );
}

#[test]
fn the_document_of_the_ticket_writes_no_backslash_behind_the_mention() {
    let html = r##"<p>^ –*[^f]<a id="fnref1" href="#fn1" role="doc-noteref"><sup>1</sup></a>
- [x] word%% c
&gt; word<span id="i">s</span>–<em>i</em><sub>s</sub><span class="mention"><strong>@uword</strong></span>*<mark>m</mark>
&gt; <strong>b</strong>_e_<sub>s</sub><a href="https://a.b">https://a.b</a>
^ <span id="i">s</span>%% c</p>
<table>
  <thead>
    <tr><th scope="col">a</th><th scope="col">b</th></tr>
  </thead>
  <tbody>
    <tr><td>*<a href="u">l</a></td><td>x</td></tr>
  </tbody>
</table>
<p>term
:</p>
<section role="doc-endnotes" aria-label="Footnotes">
  <hr>
  <ol>
    <li id="fn1">
      <p>note<a href="#fnref1" role="doc-backlink" aria-label="Back to reference">↩</a></p>
    </li>
  </ol>
</section>
"##;
    let expected = r"\^ –\*\[^f][^1]
- \[x] word%% c
> word[s]{#i}–/i/{,s,}@uword*{=m=}
> *b*\_e_{,s,}[https://a.b](https://a.b)
\^ [s]{#i}%% c

|= a |= b |
| *[l](u) | x |

term
:

[^1]: note
";
    check(html, expected);
}

#[test]
fn a_star_behind_a_mention_or_a_tag_stays_bare() {
    check(
        &format!("<p>*{MENTION}*<mark>m</mark></p>"),
        "\\*@u*{=m=}\n",
    );
    check(
        "<p>*<span class=\"tag\"><strong>#t</strong></span>*<i>e</i></p>",
        "\\*#t*/e/\n",
    );
}

#[test]
fn a_slash_behind_a_mention_stays_bare() {
    check(
        &format!("<p>/{MENTION}/<a href=\"u\">l</a></p>"),
        "\\/@u/[l](u)\n",
    );
}

#[test]
fn a_star_behind_a_name_or_a_pair_that_ends_in_punctuation_takes_its_backslash() {
    check(
        "<p>*<span class=\"mention\"><strong>@u_</strong></span>*<mark>m</mark></p>",
        "\\*@u_\\*{=m=}\n",
    );
    check("<p>*<i>a</i>*<mark>m</mark></p>", "\\*/a/\\*{=m=}\n");
}

/// A letter before the sigil loses the mention (C2-I-090), and a hyphen at the end of a name its last character
/// (C2-I-092). Beside such a loss the text behind each name of the group keeps its repairs, and nothing else is reported.
#[test]
fn a_lost_name_changes_no_spelling_and_reports_no_other_loss() {
    let cases = [
        (
            format!("<p>*x{MENTION}*<mark>m</mark></p>"),
            "\\*x@u*{=m=}\n",
        ),
        (
            format!(
                "<p>*{}{MENTION}*<mark>m</mark></p>",
                MENTION.replace("@u", "@u-")
            ),
            "\\*@u-@u*{=m=}\n",
        ),
        (
            format!(
                "<ul><li>*{MENTION}*<mark>m</mark></li><li>*x{MENTION}*<mark>m</mark></li></ul>"
            ),
            "- \\*@u*{=m=}\n- \\*x@u*{=m=}\n",
        ),
    ];
    for (html, expected) in cases {
        let imported = api::import_document(&html, &ImportOptions::default()).unwrap();
        assert_eq!(imported.source, expected, "{html}");
        assert_eq!(
            imported.diagnostics.len(),
            1,
            "{html}: {:?}",
            imported.diagnostics
        );
    }
}

#[test]
fn a_star_behind_an_abbreviation_stays_bare() {
    let source = "\\*HT*{=m=}\n\n*[HT]: Hyper\n";
    let written = Carve::new()
        .format(source, &FormatOptions::default())
        .unwrap();
    assert_eq!(written, source);
}

fn losses_of(inlines: &str, key: &str) -> (String, Vec<String>) {
    let json = format!(
        r#"{{"astVersion":"3.0","type":"document","children":[{{"type":"paragraph","children":[{inlines}]}},
        {{"type":"abbreviation_def","key":"{key}","expansion":"H","namespace":"abbr"}}]}}"#
    );
    let tree = api::decode_tree(&json, &TreeReadOptions::default()).unwrap();
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let paths = written.diagnostics.iter();
    let paths = paths.map(|d| d.path.clone().unwrap_or_default()).collect();
    (written.source, paths)
}

/// Two abbreviations side by side are both lost (C2-I-099), and both are reported.
#[test]
fn a_star_behind_two_glued_abbreviations_keeps_both_reports() {
    let term = r#"{"type":"abbreviation","key":"HT","expansion":"H","namespace":"abbr"}"#;
    let (source, paths) = losses_of(
        &format!(
            r#"{{"type":"text","value":"*"}},{term},{term},{{"type":"text","value":"*"}},
            {{"type":"highlight","children":[{{"type":"text","value":"m"}}]}}"#
        ),
        "HT",
    );
    assert_eq!(source, "\\*HTHT*{=m=}\n\n*[HT]: H\n");
    assert_eq!(paths, ["/children/0/children/1", "/children/0/children/2"]);
}

/// A key that no definition can spell (C2-B-084) loses the abbreviation, also beside another loss.
#[test]
fn a_star_behind_an_abbreviation_without_a_term_keeps_its_report() {
    let (source, paths) = losses_of(
        r#"{"type":"text","value":"*"},{"type":"abbreviation","key":"É","expansion":"H","namespace":"abbr"},
        {"type":"text","value":"*"},{"type":"tag","name":"t"},{"type":"text","value":" "},
        {"type":"tag","name":"t","attrs":{"id":"q"}}"#,
        "É",
    );
    assert!(source.starts_with("\\*É*#t #t\n"), "{source}");
    let expected = [
        "/children/0/children/1",
        "/children/0/children/5/attrs",
        "/children/1",
    ];
    assert_eq!(paths, expected);
}

/// Attributes on an abbreviation are a loss of their own; the text behind them is repaired without a further report.
#[test]
fn a_star_behind_a_name_beside_another_loss_adds_no_report() {
    let (source, paths) = losses_of(
        r#"{"type":"abbreviation","key":"HT","expansion":"H","namespace":"abbr","attrs":{"id":"q"}},
        {"type":"highlight","children":[{"type":"text","value":"/"}]},{"type":"text","value":"*"},
        {"type":"tag","name":"t"},{"type":"text","value":"*.*"},
        {"type":"abbreviation","key":"HT","expansion":"H","namespace":"abbr"}"#,
        "HT",
    );
    assert!(source.starts_with("HT{#q}{=/=}\\*#t*\\.*HT\n"), "{source}");
    assert_eq!(
        paths,
        ["/children/0/children/0/attrs", "/children/0/children/1"]
    );
}

/// The edge of an element is no word boundary (C2-I-099): the abbreviation behind the strong text is lost and reported.
#[test]
fn a_slash_behind_an_abbreviation_that_follows_text_in_an_element_keeps_its_report() {
    let (source, paths) = losses_of(
        r#"{"type":"text","value":"/"},{"type":"strong","children":[{"type":"text","value":"a"}]},
        {"type":"abbreviation","key":"HT","expansion":"H","namespace":"abbr"},
        {"type":"text","value":"/"},{"type":"tag","name":"t"}"#,
        "HT",
    );
    assert_eq!(source, "\\/{*a*}HT/#t\n\n*[HT]: H\n");
    assert_eq!(paths, ["/children/0/children/2"]);
}

/// The names behind an abbreviation that loses its attributes stay markup, so the text behind them takes no backslash.
#[test]
fn a_star_behind_a_name_after_lost_attributes_takes_no_backslash() {
    let (source, paths) = losses_of(
        r#"{"type":"text","value":" *"},{"type":"mention","kind":"user","target":"u"},
        {"type":"abbreviation","key":"HT","expansion":"H","namespace":"abbr","attrs":{"id":"q"}},
        {"type":"tag","name":"t"},{"type":"text","value":"*.*"}"#,
        "HT",
    );
    assert_eq!(source, " \\*@uHT{#q}#t*.*\n\n*[HT]: H\n");
    let expected = [
        "/children/0/children/0/value",
        "/children/0/children/1/target",
        "/children/0/children/2",
    ];
    assert_eq!(paths, expected);
}
