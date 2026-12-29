//! C2-W-117: beside another loss each mention and each tag that reads back as text is reported, and none that stands
//! (carve#8966).
use crate::tree_losses::{FIELD, NODE, block, check, soft, text};
use serde_json::{Value, json};

fn paragraph(inlines: &[Value]) -> Value {
    block("paragraph", &json!(inlines))
}

fn named(target: &str) -> Value {
    json!({"type": "mention", "kind": "user", "target": target})
}

fn mention() -> Value {
    named("bob")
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

fn small_caps(inlines: &[Value]) -> Value {
    block("small_caps", &json!(inlines))
}

fn split() -> Value {
    text("a\n\nb")
}

/// The nodes of a paragraph, its source and the losses.
type Case<'t> = (&'t [Value], &'t str, &'t [(&'t str, &'t str)]);

fn check_all(cases: &[Case<'_>]) {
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

/// The copied source holds an equal name, which does not stand for the lost one.
#[test]
fn a_name_in_a_copied_source_does_not_hide_a_lost_one() {
    let copied = json!({"type": "inline_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": [text("q")], "source": {"form": "inline", "name": "wiki", "body": "@bob"}});
    check_all(&[(
        &[text("a\n\nb "), copied, text(" x"), mention()],
        "a\n\nb :wiki[@bob] x@bob\n",
        &[(FIELD, "/0/0/value"), (NODE, "/0/3")],
    )]);
}

#[test]
fn a_longer_name_elsewhere_is_not_taken_for_the_lost_one() {
    check_all(&[
        (
            &[
                text("abcdefgh\n\nabcdefgh "),
                named("bobby"),
                text(" abcdefgh"),
                mention(),
            ],
            "abcdefgh\n\nabcdefgh @bobby abcdefgh@bob\n",
            &[(FIELD, "/0/0/value"), (NODE, "/0/3")],
        ),
        (
            &[named("boba"), with_class(mention()), text("abcdefgh")],
            "@boba@bobabcdefgh\n",
            &[(NODE, "/0/1"), (FIELD, "/0/1/attrs")],
        ),
    ]);
}

/// The number of the list is no letter of the read tree, so only the letters behind the names tell where they stand.
#[test]
fn each_of_two_lengthened_names_loses_its_field() {
    check_all(&[(
        &[
            text("1. q\n\n2. w "),
            mention(),
            text("a "),
            mention(),
            text("b"),
        ],
        "1\\. q\n\n2\\. w @boba @bobb\n",
        &[
            (FIELD, "/0/0/value"),
            (FIELD, "/0/1/target"),
            (FIELD, "/0/3/target"),
        ],
    )]);
}

/// The report of the title covers a name that would stand by itself (as carve-php reports it).
#[test]
fn only_a_name_glued_to_its_neighbor_is_reported_in_a_title_that_is_left_out() {
    for (title, losses) in [
        (
            vec![text("a"), soft(), text("b "), mention(), text(" c")],
            vec![],
        ),
        (vec![text("a "), mention(), text("-x"), soft()], vec![]),
        (
            vec![text("a"), mention(), soft()],
            vec![(NODE, "/0/title/1")],
        ),
        (
            vec![tag(), text("a"), soft()],
            vec![(FIELD, "/0/title/0/name")],
        ),
        (vec![tag(), text("é"), soft()], vec![(NODE, "/0/title/0")]),
        (
            vec![named("boba"), mention(), soft()],
            vec![(NODE, "/0/title/1")],
        ),
        (
            vec![strong(&[text("a"), tag()]), soft()],
            vec![(NODE, "/0/title/0/1")],
        ),
        (
            vec![text("a"), small_caps(&[mention()]), soft()],
            vec![(NODE, "/0/title/1"), (NODE, "/0/title/1/0")],
        ),
        (
            vec![small_caps(&[mention()]), text("a"), soft()],
            vec![(NODE, "/0/title/0"), (FIELD, "/0/title/0/0/target")],
        ),
        (
            vec![small_caps(&[text("a")]), mention(), soft()],
            vec![(NODE, "/0/title/0"), (NODE, "/0/title/1")],
        ),
    ] {
        let div = json!({"type": "div", "attrs": {"classes": ["note"]}, "title": title,
            "children": [paragraph(&[mention()])]});
        let losses = [vec![(FIELD, "/0/title")], losses].concat();
        check(&[div], "{.note}\n:::\n@bob\n:::\n", &losses).expect("the tree is written");
    }
}

/// Another loss on its line or an equal name that is lost does not make it one.
#[test]
fn a_name_at_its_place_is_not_reported() {
    check_all(&[
        (
            &[
                text("q\n\n2. w "),
                mention(),
                text(" "),
                mention(),
                text("a"),
            ],
            "q\n\n2\\. w @bob @boba\n",
            &[(FIELD, "/0/0/value"), (FIELD, "/0/3/target")],
        ),
        (
            &[text("a\n\n# x"), soft(), mention()],
            "a\n\n\\# x\n@bob\n",
            &[(FIELD, "/0/0/value")],
        ),
    ]);
}

/// The source holds no attributes of these nodes, so they do not move the names behind them.
#[test]
fn attributes_that_are_left_out_do_not_hide_a_lost_name() {
    let mut caps = small_caps(&[text("q")]);
    caps["attrs"] = json!({"id": "a"});
    let names = [text("x"), named("a"), text(" "), named("a")];
    let behind = |first: Value| [vec![first], names.to_vec()].concat();
    let lost = [(FIELD, "/0/0/attrs"), (NODE, "/0/2")];
    check_all(&[
        (
            &[vec![caps, text(" x")], names[1..].to_vec()].concat(),
            "q x@a @a\n",
            &[(NODE, "/0/0"), (NODE, "/0/2")],
        ),
        (
            &behind(json!({"type": "soft_break", "attrs": {"id": "a"}})),
            "\nx@a @a\n",
            &lost,
        ),
        (
            &behind(json!({"type": "non_breaking_space", "attrs": {"id": "a"}})),
            "\\ x@a @a\n",
            &lost,
        ),
        (
            &behind(json!({"type": "raw_inline", "value": "v", "format": "html",
                "attrs": {"id": "a"}})),
            "`v`{=html}x@a @a\n",
            &lost,
        ),
        (
            &behind(json!({"type": "link", "href": "u", "children": [
                {"type": "text", "value": "q", "attrs": {"id": "a"}}]})),
            "[q](u)x@a @a\n",
            &[(FIELD, "/0/0/0/attrs"), (NODE, "/0/2")],
        ),
    ]);
}

/// The block behind an abbreviation reads as text. A ruby, a pair without content and an extension that
/// its fallback stands for have none in the source.
#[test]
fn letters_count_only_where_the_source_has_them() {
    let names = [
        text("x"),
        named("a"),
        text(" "),
        named("a"),
        text(" "),
        named("a"),
    ];
    let behind = |first: Value| [vec![first], names.to_vec()].concat();
    let id = json!({"id": "a"});
    let lost = [(NODE, "/0/0"), (NODE, "/0/2")];
    let extension = |fallback: Value| {
        json!({"type": "inline_extension", "name": "x.y", "version": "1",
        "children": [], "fallback": fallback})
    };
    let empty = json!({"type": "emphasis", "children": [], "attrs": id});
    check_all(&[
        (
            &behind(
                json!({"type": "abbreviation", "key": "HTML", "namespace": "abbr", "attrs": id}),
            ),
            "HTML{#a}x@a @a @a\n",
            &lost,
        ),
        (
            &behind(json!({"type": "ruby", "attrs": id, "pairs": [
                {"type": "ruby_pair", "base": [text("q")], "annotation": [text("r")]}]})),
            "q(r)x@a @a @a\n",
            &lost,
        ),
        (
            &behind(json!({"type": "strong", "children": [], "attrs": id})),
            "x@a @a @a\n",
            &lost,
        ),
        (&behind(strong(&[empty])), "x@a @a @a\n", &lost),
        (
            &behind(extension(json!([text("q")]))),
            "qx@a @a @a\n",
            &lost,
        ),
        (
            &behind(with_class(extension(json!([text("q")])))),
            "qx@a @a @a\n",
            &lost,
        ),
        (
            &behind(strong(&[extension(json!([]))])),
            "x@a @a @a\n",
            &[(NODE, "/0/0"), (NODE, "/0/0/0"), (NODE, "/0/2")],
        ),
    ]);
}

/// A pair keeps its attributes in the source as soon as something in it is written, however deep it stands.
#[test]
fn a_pair_counts_its_attributes_if_anything_in_it_is_written() {
    let pair = |kind: &str, inlines: &[Value]| json!({"type": kind, "children": inlines, "attrs": {"id": "a"}});
    let names = [
        text("x"),
        named("a"),
        text(" "),
        named("a"),
        text(" "),
        named("a"),
    ];
    let behind = |inlines: &[Value]| [vec![pair("strong", inlines)], names.to_vec()].concat();
    let filled = pair("emphasis", &[text("q")]);
    let empty = pair("emphasis", &[]);
    let code = json!({"type": "code", "value": "q"});
    check_all(&[
        (
            &behind(&[empty.clone(), text("q")]),
            "*q*{#a}x@a @a @a\n",
            &[(NODE, "/0/0/0"), (NODE, "/0/2")],
        ),
        (
            &behind(&[filled.clone(), empty.clone()]),
            "*/q/{#a}*{#a}x@a @a @a\n",
            &[(NODE, "/0/0/1"), (NODE, "/0/2")],
        ),
        (
            &behind(&[pair("emphasis", &[pair("strong", &[])]), filled]),
            "*/q/{#a}*{#a}x@a @a @a\n",
            &[(NODE, "/0/0/0"), (NODE, "/0/2")],
        ),
        (
            &behind(&[small_caps(&[text("")]), empty]),
            "x@a @a @a\n",
            &[(NODE, "/0/0"), (NODE, "/0/2")],
        ),
        (
            &behind(&[pair("emphasis", &[code])]),
            "*/`q`/{#a}*{#a}x@a @a @a\n",
            &[(NODE, "/0/2")],
        ),
    ]);
}
