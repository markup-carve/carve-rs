//! C2-W-117: beside another loss each mention and each tag that reads back as text is reported, and none that stands
//! (carve#8966).
use crate::tree_losses::{FIELD, NODE, block, check, soft, text};
use serde_json::{Value, json};

fn paragraph(inlines: &[Value]) -> Value {
    block("paragraph", &json!(inlines))
}

fn mention() -> Value {
    json!({"type": "mention", "kind": "user", "target": "bob"})
}

fn tag() -> Value {
    json!({"type": "tag", "name": "t"})
}

fn with_class(mut node: Value) -> Value {
    node["attrs"] = json!({"classes": ["x"]});
    node
}

fn strong(inlines: &[Value]) -> Value {
    block("strong", &json!(inlines))
}

fn split() -> Value {
    text("a\n\nb")
}

fn check_all(cases: &[(&[Value], &str, &[(&str, &str)])]) {
    for (inlines, source, losses) in cases {
        check(&[paragraph(inlines)], source, losses).expect("the tree is written");
    }
}

/// The trees of the ticket.
#[test]
fn a_mention_lost_near_a_split_text_is_reported() {
    check_all(&[
        (
            &[
                strong(&[split()]),
                text(" "),
                mention(),
                text(" c\n\nd"),
                mention(),
            ],
            "*a\n\nb* @bob c\n\nd@bob\n",
            &[
                (NODE, "/0/0"),
                (FIELD, "/0/0/0/value"),
                (FIELD, "/0/3/value"),
                (NODE, "/0/4"),
            ],
        ),
        (
            &[mention(), split(), mention()],
            "@boba\n\nb@bob\n",
            &[
                (FIELD, "/0/0/target"),
                (FIELD, "/0/1/value"),
                (NODE, "/0/2"),
            ],
        ),
        (
            &[
                text("a"),
                soft(),
                text("\nb"),
                mention(),
                text(" "),
                mention(),
            ],
            "a\n\nb@bob @bob\n",
            &[(FIELD, "/0/2/value"), (NODE, "/0/3")],
        ),
        (
            &[split(), with_class(mention()), text(" "), mention()],
            "a\n\nb@bob @bob\n",
            &[(FIELD, "/0/0/value"), (NODE, "/0/1"), (FIELD, "/0/1/attrs")],
        ),
    ]);
}

#[test]
fn a_name_with_attributes_behind_a_letter_is_reported_beside_them() {
    check_all(&[
        (
            &[text("a"), with_class(mention())],
            "a@bob\n",
            &[(NODE, "/0/1"), (FIELD, "/0/1/attrs")],
        ),
        (
            &[text("a"), with_class(tag())],
            "a#t\n",
            &[(NODE, "/0/1"), (FIELD, "/0/1/attrs")],
        ),
        (
            &[text("a "), with_class(mention())],
            "a @bob\n",
            &[(FIELD, "/0/1/attrs")],
        ),
    ]);
}

#[test]
fn a_name_that_the_text_behind_it_lengthens_loses_that_field() {
    check_all(&[
        (
            &[text("a\n\n"), mention(), text("a")],
            "a\n\n@boba\n",
            &[(FIELD, "/0/0/value"), (FIELD, "/0/1/target")],
        ),
        (
            &[text("a\n\n"), tag(), text("a")],
            "a\n\n#ta\n",
            &[(FIELD, "/0/0/value"), (FIELD, "/0/1/name")],
        ),
    ]);
}

/// The first name takes in the letter, so the one that stands has only the loss of its attributes.
#[test]
fn a_name_that_stands_beside_a_lost_one_is_not_reported() {
    check_all(&[(
        &[mention(), text("c "), with_class(mention())],
        "@bobc @bob\n",
        &[
            (FIELD, "/0/0/target"),
            (FIELD, "/0/1/value"),
            (FIELD, "/0/2/attrs"),
        ],
    )]);
}
