use carve::lint::{LintOptions, lint};
use serde::Deserialize as _;
use serde_json::Value;

#[test]
fn catalog_message_variants_follow_their_clause_triggers() {
    let mut parser = serde_json::Deserializer::from_str(include_str!(concat!(
        env!("OUT_DIR"),
        "/clause_cases.json"
    )));
    parser.disable_recursion_limit();
    let corpus = Value::deserialize(&mut parser).expect("clause cases");
    let cases = [
        (
            "CC-1118",
            "fence-title-syntax",
            "These further words are not read as a title",
        ),
        (
            "CC-1119",
            "list-marker-without-blank-line",
            "This list marker directly follows term or description text",
        ),
        (
            "CC-1140",
            "fence-title-syntax",
            "These words are not part of the anonymous div opener",
        ),
        (
            "CC-1146",
            "unattached-block-attribute",
            "A blank line follows this attribute line",
        ),
        (
            "CC-1153",
            "broken-fragment-link",
            "Link to \"#%61b\" matches no id; the id \"Ab\"",
        ),
        (
            "CC-1154",
            "fence-title-syntax",
            "These further words are not read as a title",
        ),
        (
            "CC-1171",
            "fence-title-syntax",
            "The whitespace in this fence opener",
        ),
        (
            "CC-1173",
            "region-marker-renders-as-text",
            "This line is a comment and renders nothing",
        ),
    ];
    for (id, code, prefix) in cases {
        let case = corpus["cases"]
            .as_array()
            .expect("cases")
            .iter()
            .find(|case| case["id"] == id)
            .expect("case");
        let source = case["input"].as_str().expect("source");
        let findings = lint(source, &LintOptions::default());
        assert!(
            findings.iter().any(|finding| finding.code == code
                && finding.message.starts_with(prefix)
                && !finding.message.contains("${")),
            "{id}: {findings:?}"
        );
    }
}

#[test]
fn c2_w_107_percent_decoded_exact_fragment_is_not_broken() {
    let findings = lint("{#Ab}\n# H\n\n[x](#%41b)\n", &LintOptions::default());
    assert!(
        !findings
            .iter()
            .any(|finding| finding.code == "broken-fragment-link"),
        "{findings:?}"
    );
}

fn fragment_findings(source: &str) -> Vec<String> {
    lint(source, &LintOptions::default())
        .into_iter()
        .filter(|finding| finding.code == "broken-fragment-link")
        .map(|finding| finding.message)
        .collect()
}

#[test]
fn c2_h_022_name_of_a_rendered_a_is_a_fragment_target() {
    for source in [
        "[a](#n1) [b](/x){name=n1}\n",
        "[a](#n1) <https://e.x>{name=n1}\n",
        "[a](#n1) [b][r]{Name=n1}\n\n[r]: /r\n",
        "[a](#n1) x[^1]{name=n1}\n\n[^1]: note\n",
        "[a](#n1) x^[note]{name=n1}\n",
    ] {
        assert_eq!(fragment_findings(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn c2_h_022_name_outside_an_a_is_no_fragment_target() {
    for source in [
        "[a](#n1) [b]{name=n1}\n",
        "[a](#n1) [b][nope]{name=n1}\n",
        "[a](#n1) ![i](/i.png){name=n1}\n",
    ] {
        assert_eq!(fragment_findings(source).len(), 1, "{source}");
    }
    assert_eq!(
        fragment_findings("[a](#N1) [b](/x){name=n1}\n"),
        [
            "Link to \"#N1\" matches no id; the id \"n1\" differs only in case, and fragment links are case-sensitive, so the link goes nowhere."
        ]
    );
}
