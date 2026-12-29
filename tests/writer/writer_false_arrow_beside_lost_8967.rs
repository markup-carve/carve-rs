//! C2-W-002, C2-W-117: a sign that a text reads back as does not stand in for a sign of the tree that is lost.
use crate::tree_losses::{FIELD, NODE, block, check, comment, soft, text};
use carve::api::Error;
use serde_json::{Value, json};

const ARROW: &str = "\\<\\=\\=\\=\\>";

fn arrow() -> Value {
    json!({"type": "smart_punctuation", "kind": "rightwards_double_arrow", "glyph": "⇒", "source": "==>"})
}

/// carve#8967, CC-9537: the comment takes the arrow of the tree.
#[test]
fn a_text_on_the_line_behind_a_lost_arrow_reads_back() -> Result<(), Error> {
    let lost = block("emphasis", &json!([comment("line", "x")]));
    let behind = block("superscript", &json!([arrow(), soft(), text("<===>")]));
    check(
        &[block("paragraph", &json!([lost, behind]))],
        &format!("{{/ %% x/}}{{^==>\n{ARROW}^}}\n"),
        &[
            (NODE, "/0/0"),
            (FIELD, "/0/0/0/value"),
            (NODE, "/0/1"),
            (NODE, "/0/1/0"),
        ],
    )
}

/// The same between two other wrappers, with a text in front of the comment too.
#[test]
fn a_text_on_each_side_of_a_lost_arrow_reads_back() -> Result<(), Error> {
    let lost = block("subscript", &json!([text("<===>"), comment("line", "x")]));
    let behind = block("delete", &json!([arrow(), soft(), text("<===>")]));
    let end = block("subscript", &json!([soft()]));
    check(
        &[block("paragraph", &json!([lost, behind, end]))],
        &format!("{{,{ARROW} %% x,}}{{-==>\n{ARROW}-}}{{,\n,}}\n"),
        &[
            (NODE, "/0/0"),
            (FIELD, "/0/0/1/value"),
            (NODE, "/0/1"),
            (NODE, "/0/1/0"),
        ],
    )
}

/// No source spells a sign behind a text that ends in `>`. The sign stays where the text has the report.
#[test]
fn a_sign_behind_a_lost_text_is_kept() -> Result<(), Error> {
    let sign =
        json!({"type": "smart_punctuation", "kind": "not_equal", "glyph": "≠", "source": "!="});
    check(
        &[block("paragraph", &json!([text("<===>"), sign]))],
        "\\<\\===>!=\n",
        &[(NODE, "/0/0")],
    )
}

/// The mark that a lost wrapper leaves in front of a long text does not make the sign behind it another one.
#[test]
fn a_sign_in_a_lost_wrapper_asks_for_no_escape() -> Result<(), Error> {
    let lost = block(
        "delete",
        &json!([text("---"), arrow(), comment("line", "x")]),
    );
    check(
        &[block("paragraph", &json!([lost, text("<===>")]))],
        "{-\\-\\-\\-==> %% x-}<===>\n",
        &[
            (NODE, "/0/0"),
            (FIELD, "/0/0/2/value"),
            (FIELD, "/0/1/value"),
        ],
    )
}
