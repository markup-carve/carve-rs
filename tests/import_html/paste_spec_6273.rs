use carve::api::{self, ImportAdapter, ImportOptions, import_document};

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct DocumentProjection {
    #[serde(rename = "type")]
    kind: String,
    ast_version: String,
    children: Vec<Box<RawValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lang: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    dir: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attrs: Option<Box<RawValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    extensions: Option<Box<RawValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<Box<RawValue>>,
}

fn assert_tree(expected_json: &str, got: &api::Imported, id: &str) {
    let expected: DocumentProjection = serde_json::from_str(expected_json).expect("spec document");
    let mut encode = api::EncodeOptions::default();
    encode.positions = false;
    let mut actual: DocumentProjection =
        serde_json::from_str(&api::encode_tree_with(&got.tree, encode)).expect("imported document");
    if expected.extensions.is_none() {
        actual.extensions = None;
    }
    if expected.data.is_none() {
        actual.data = None;
    }
    let read = api::TreeReadOptions::default();
    let expected = api::decode_tree(&serde_json::to_string(&expected).expect("spec JSON"), &read)
        .expect("spec tree");
    let actual = api::decode_tree(
        &serde_json::to_string(&actual).expect("imported JSON"),
        &read,
    )
    .expect("imported tree");
    assert_eq!(
        api::encode_tree_with(&actual, encode),
        api::encode_tree_with(&expected, encode),
        "{id}"
    );
}

struct Case {
    id: &'static str,
    input: &'static str,
    adapter: ImportAdapter,
    raw_html: bool,
    source: &'static str,
    tree: &'static str,
    losses: &'static [&'static str],
}

const CASES: &[Case] = &[
    Case {
        id: "ticket-carve-6273-word",
        input: "<p class=MsoListParagraph style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">1.</span>First</p><p class=MsoListParagraph style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">2.</span>Second</p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: ". First\n. Second\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"First\"}]}]}, {\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Second\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"1\", \"delimiter\": \".\"}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-heading",
        input: "<h3 style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">·</span>½ cup white vinegar</h3>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: "- === ½ cup white vinegar\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"heading\", \"level\": 3, \"children\": [{\"type\": \"text\", \"value\": \"½ cup white vinegar\"}]}]}], \"marker\": {\"kind\": \"bullet\", \"char\": \"-\"}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-letter",
        input: "<p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">A.</span>Alpha</p><p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">B.</span>Beta</p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: "A.  Alpha\nB.  Beta\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Alpha\"}]}]}, {\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Beta\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"A\", \"delimiter\": \".\"}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-gap",
        input: "<p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">1.</span>One</p><p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">3.</span>Three</p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: ". One\n\n\n\n{start=3}\n. Three\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"One\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"1\", \"delimiter\": \".\"}, \"spacing\": \"tight\"}, {\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Three\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"1\", \"delimiter\": \".\", \"start\": 3}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-comment",
        input: "<p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">1.</span>One</p><!-- between --><p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">2.</span>Two</p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: ". One\n. Two\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"One\"}]}]}, {\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Two\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"1\", \"delimiter\": \".\"}, \"spacing\": \"tight\"}]}",
        losses: &["import-element-dropped"],
    },
    Case {
        id: "ticket-carve-6273-word-roman",
        input: "<p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">I.</span>One</p><p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">II.</span>Two</p><p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">III.</span>Three</p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: "I.  One\nII.  Two\nIII.  Three\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"One\"}]}]}, {\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Two\"}]}]}, {\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Three\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"I\", \"delimiter\": \".\"}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-bookmark",
        input: "<p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">1.</span><span id=\"bookmark\"></span><a href=\"#bookmark\">Jump</a></p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: ". []{#bookmark}[Jump](#bookmark)\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"span\", \"children\": [], \"attrs\": {\"id\": \"bookmark\"}}, {\"type\": \"link\", \"children\": [{\"type\": \"text\", \"value\": \"Jump\"}], \"href\": \"#bookmark\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"1\", \"delimiter\": \".\"}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-raw-comment",
        input: "<p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">1.</span>One</p><!-- separator --><p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">2.</span>Two</p>",
        adapter: ImportAdapter::Word,
        raw_html: true,
        source: ". One\n\n```=html\n<!-- separator -->\n```\n\n{start=2}\n. Two\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"One\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"1\", \"delimiter\": \".\"}, \"spacing\": \"tight\"}, {\"type\": \"raw_block\", \"format\": \"html\", \"value\": \"<!-- separator -->\\n\"}, {\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Two\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"1\", \"delimiter\": \".\", \"start\": 2}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-parenthesized",
        input: "<p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">(1)</span>One</p><p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">(2)</span>Two</p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: "1) One\n2) Two\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"One\"}]}]}, {\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Two\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"1\", \"delimiter\": \")\"}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-delimiter",
        input: "<p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">1)</span>One</p><p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">2)</span>Two</p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: "1) One\n2) Two\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"One\"}]}]}, {\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Two\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"1\", \"delimiter\": \")\"}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-alpha-overflow",
        input: "<p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">Z.</span>Zed</p><p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">AA.</span>Double</p><p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">AB.</span>Next</p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: "Z.  Zed\nA.  Double\nA.  Next\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Zed\"}]}]}, {\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Double\"}]}]}, {\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Next\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"A\", \"delimiter\": \".\", \"start\": 26}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-level-root",
        input: "<p style=\"mso-list:l0 level2 lfo1\"><span style=\"mso-list:Ignore\">a.</span>Alpha</p><p style=\"mso-list:l0 level2 lfo1\"><span style=\"mso-list:Ignore\">b.</span>Beta</p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: "a. Alpha\nb. Beta\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Alpha\"}]}]}, {\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Beta\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"a\", \"delimiter\": \".\"}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-compound-marker",
        input: "<p style=\"mso-list:l0 level2 lfo1\"><span style=\"mso-list:Ignore\">1.1.</span>One</p><p style=\"mso-list:l0 level2 lfo1\"><span style=\"mso-list:Ignore\">1.2.</span>Two</p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: ". One\n. Two\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"One\"}]}]}, {\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Two\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"1\", \"delimiter\": \".\"}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-css-semicolon",
        input: "<p style=\"mso-list:l0 level1 lfo1;background-image:url(data:image/svg+xml;base64,abc);color:red\"><span style=\"mso-list:Ignore\">1.</span>One</p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: ".{style=\"background-image: url(data:image/svg+xml;base64,abc); color: red\"} One\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"One\"}]}], \"attrs\": {\"keyValues\": [[\"style\", \"background-image: url(data:image/svg+xml;base64,abc); color: red\"]]}}], \"marker\": {\"kind\": \"ordered\", \"style\": \"1\", \"delimiter\": \".\"}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-later-roman",
        input: "<p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">V.</span>Five</p><p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">VI.</span>Six</p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: "{start=5}\nI.  Five\nII.  Six\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Five\"}]}]}, {\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Six\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"I\", \"delimiter\": \".\", \"start\": 5}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-google-docs-duplicate-weight",
        input: "<b id=\"docs-internal-guid-x\"><span style=\"font-weight:400;font-weight:700\">Bold</span></b>",
        adapter: ImportAdapter::GoogleDocs,
        raw_html: false,
        source: "*Bold*\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"strong\", \"children\": [{\"type\": \"text\", \"value\": \"Bold\"}]}]}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-nested-roman",
        input: "<p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">V.</span>Five</p><p style=\"mso-list:l0 level2 lfo1\"><span style=\"mso-list:Ignore\">1.</span>Inner</p><p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">VI.</span>Six</p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: "{start=5}\nI.  Five\n    . Inner\nII.  Six\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Five\"}]}, {\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Inner\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"1\", \"delimiter\": \".\"}, \"spacing\": \"tight\"}]}, {\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Six\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"I\", \"delimiter\": \".\", \"start\": 5}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-google-docs-nested-normal",
        input: "<b id=\"docs-internal-guid-x\"><span style=\"font-weight:700\">Bold <span style=\"font-weight:400\">plain</span> bold</span></b>",
        adapter: ImportAdapter::GoogleDocs,
        raw_html: false,
        source: "{*Bold *}plain{* bold*}\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"strong\", \"children\": [{\"type\": \"text\", \"value\": \"Bold \"}]}, {\"type\": \"text\", \"value\": \"plain\"}, {\"type\": \"strong\", \"children\": [{\"type\": \"text\", \"value\": \" bold\"}]}]}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-word-alphabetic-i",
        input: "<p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">I.</span>First</p><p style=\"mso-list:l0 level1 lfo1\"><span style=\"mso-list:Ignore\">J.</span>Second</p>",
        adapter: ImportAdapter::Word,
        raw_html: false,
        source: "{start=9}\nA.  First\nB.  Second\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"list\", \"children\": [{\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"First\"}]}]}, {\"type\": \"list_item\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"text\", \"value\": \"Second\"}]}]}], \"marker\": {\"kind\": \"ordered\", \"style\": \"A\", \"delimiter\": \".\", \"start\": 9}, \"spacing\": \"tight\"}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-google-docs-normal-italic",
        input: "<b id=\"docs-internal-guid-x\"><span style=\"font-weight:700\">Bold <span style=\"font-weight:400;font-style:italic\">plain italic</span> bold</span></b>",
        adapter: ImportAdapter::GoogleDocs,
        raw_html: false,
        source: "{*Bold *}/plain italic/{* bold*}\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"strong\", \"children\": [{\"type\": \"text\", \"value\": \"Bold \"}]}, {\"type\": \"emphasis\", \"children\": [{\"type\": \"text\", \"value\": \"plain italic\"}]}, {\"type\": \"strong\", \"children\": [{\"type\": \"text\", \"value\": \" bold\"}]}]}]}",
        losses: &[],
    },
    Case {
        id: "ticket-carve-6273-google-docs",
        input: "<b style=\"font-weight:normal\" id=\"docs-internal-guid-x\"><span style=\"font-weight:700\">Bold</span> normal <span style=\"font-style:italic\">italic</span></b>",
        adapter: ImportAdapter::GoogleDocs,
        raw_html: false,
        source: "*Bold* normal /italic/\n",
        tree: "{\"type\": \"document\", \"astVersion\": \"3.0\", \"children\": [{\"type\": \"paragraph\", \"children\": [{\"type\": \"strong\", \"children\": [{\"type\": \"text\", \"value\": \"Bold\"}]}, {\"type\": \"text\", \"value\": \" normal \"}, {\"type\": \"emphasis\", \"children\": [{\"type\": \"text\", \"value\": \"italic\"}]}]}]}",
        losses: &[],
    },
];

#[test]
fn spec_paste_cases() {
    for case in CASES {
        let mut options = ImportOptions::default();
        options.adapter = case.adapter;
        options.raw_html = case.raw_html;
        let got = import_document(case.input, &options).expect(case.id);
        assert_eq!(got.source, case.source, "{}", case.id);
        assert_tree(case.tree, &got, case.id);
        let losses: Vec<_> = got
            .diagnostics
            .iter()
            .map(|entry| entry.code.as_str())
            .collect();
        assert_eq!(losses, case.losses, "{}", case.id);
    }
}
