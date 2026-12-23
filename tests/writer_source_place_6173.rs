//! C2-X-023, C2-X-049, C2-W-006: an inline extension keeps its source where that opens in the output, behind a line
//! comment too, and is its fallback with a loss everywhere else.

use carve::api::{self, Carve, TreeReadOptions, WriteOptions};
use serde_json::{Value, json};

type Failure = Box<dyn std::error::Error>;

fn text(value: &str) -> Value {
    json!({"type": "text", "value": value})
}

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn comment(value: &str) -> Value {
    json!({"type": "comment", "form": "line", "value": value})
}

fn strong(children: &Value) -> Value {
    json!({"type": "strong", "children": children})
}

/// A ruby of one pair for each base and annotation.
fn ruby(pairs: &[(&Value, &Value)]) -> Value {
    let pairs = pairs.iter().map(
        |(base, annotation)| json!({"type": "ruby_pair", "base": base, "annotation": annotation}),
    );
    json!({"type": "ruby", "pairs": pairs.collect::<Vec<_>>()})
}

/// `:wiki[body]`, or `fallback` where that does not open.
fn wiki(body: &str, fallback: &str) -> Value {
    json!({"type": "inline_extension", "name": "carve.wiki", "version": "1", "props": {"target": body},
        "children": [], "fallback": [text(fallback)],
        "source": {"form": "inline", "name": "wiki", "body": body}})
}

/// Writes one paragraph and gives the source and the paths of the lost structure below that paragraph.
fn write(children: &Value) -> Result<(String, Vec<String>), Failure> {
    let document = json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": "carve.wiki", "version": "1", "required": false, "slots": []}],
        "children": [{"type": "paragraph", "children": children}]});
    let tree = api::decode_tree(&document.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let losses = written.diagnostics.iter();
    let lost = losses.filter(|loss| loss.code == "structure-unspellable");
    let lost = lost.filter_map(|loss| loss.path.as_deref()?.strip_prefix("/children/0/children/"));
    let lost = lost.map(str::to_string).collect();
    Ok((written.source, lost))
}

/// The output is `source`, and the loss of each extension at `lost` is reported; none is where `lost` is empty.
fn check(children: &Value, source: &str, lost: &[&str]) -> Result<(), Failure> {
    let (written, found) = write(children)?;
    assert_eq!(written, source, "{found:?}");
    assert_eq!(found.is_empty(), lost.is_empty(), "{source}{found:?}");
    for path in lost {
        assert!(found.iter().any(|at| at == path), "{source}{found:?}");
    }
    Ok(())
}

/// Like `check`, and no other structure is lost.
fn check_only(children: &Value, source: &str, lost: &[&str]) -> Result<(), Failure> {
    let (written, found) = write(children)?;
    assert_eq!(
        (written.as_str(), found),
        (source, lost.iter().map(ToString::to_string).collect())
    );
    Ok(())
}

#[test]
fn a_source_in_a_line_comment_that_reaches_into_a_ruby_is_lost() -> Result<(), Failure> {
    let wiki = json!([wiki("a", "y")]);
    let base = json!([text("x")]);
    check(
        &json!([text("A"), comment("x!"), ruby(&[(&base, &wiki)])]),
        "A %% x!x(y)\n",
        &["2/pairs/0/annotation/0"],
    )?;
    check(
        &json!([
            text("A"),
            comment("x"),
            ruby(&[(&base, &wiki), (&wiki, &wiki)])
        ]),
        "A %% xx(y)y(y)\n",
        &[
            "2/pairs/0/annotation/0",
            "2/pairs/1/base/0",
            "2/pairs/1/annotation/0",
        ],
    )
}

#[test]
fn a_line_comment_at_the_end_of_a_mark_reaches_behind_it() -> Result<(), Failure> {
    let content = json!([text("a"), comment("x")]);
    let wiki = wiki("a", "y");
    let link = json!({"type": "link", "href": "/u", "children": content});
    check(&json!([strong(&content), wiki]), "{*a %% x*}y\n", &["1"])?;
    check(&json!([link, wiki]), "[a %% x](/u)y\n", &["1"])?;
    let node = ruby(&[(&json!([text("b")]), &content)]);
    check(&json!([node, wiki]), "b(a %% x)y\n", &["1"])?;
    let node = ruby(&[(&json!([text("b"), comment("x")]), &json!([wiki]))]);
    check(
        &json!([node, wiki]),
        "b %% x(y)y\n",
        &["0/pairs/0/annotation/0", "1"],
    )?;
    let (written, _) = write(&json!([strong(&content), {"type": "soft_break"}, wiki]))?;
    assert_eq!(written, "{*a %% x*}\n:wiki[a]\n");
    Ok(())
}

/// The value of the comment has a line ending, and what stands behind it reads as content.
#[test]
fn a_source_behind_the_second_line_of_a_comment_is_lost_where_it_does_not_open()
-> Result<(), Failure> {
    let wiki = wiki("a", "y");
    let second = |value: &str| comment(&format!("x\n{value}"));
    for (value, between, source) in [
        ("`a\nb` %% c", Some(""), "A %% x\n`a\nb` %% c``y\n"),
        ("`a\nb` %% c`", None, "A %% x\n`a\nb` %% c`y\n"),
        ("``a %% b``", Some("c"), "A %% x\n``a %% b```c`y\n"),
        ("A{% %% %}", None, "A %% x\nA{% %% %}y\n"),
        ("A{% b %}", None, "A %% x\nA{% b %}y\n"),
    ] {
        let mut children = vec![text("A"), second(value)];
        children.extend(between.map(code));
        let at = children.len().to_string();
        children.push(wiki.clone());
        check(&json!(children), source, &[&at])?;
    }
    // The space that the writer puts before a comment, and the backslash it doubles.
    let children = json!([text("A"), second("a"), comment("y!"), wiki]);
    check(&children, "A %% x\na %% y!y\n", &["3"])?;
    let (written, lost) = write(&json!([text("A"), second("a"), text("\\"), wiki]))?;
    assert_eq!(written, "A %% x\na\\\\:wiki[a]\n");
    assert!(!lost.contains(&"3".to_string()), "{lost:?}");
    let mut children = vec![text("A"), second("``a %% b``"), code("c")];
    children.extend(std::iter::repeat_n(strong(&json!([text("k")])), 9));
    children.extend([code("`"), wiki.clone()]);
    assert!(write(&json!(children))?.0.ends_with(":wiki[a]\n"));
    let mut children = vec![text("A"), second("foo %% comment")];
    children.extend(std::iter::repeat_n(strong(&json!([text("k")])), 9));
    children.push(wiki.clone());
    let (written, lost) = write(&json!(children))?;
    assert!(
        written.ends_with("y\n") && lost.contains(&"11".to_string()),
        "{lost:?}"
    );
    // The escape that a later round adds opens the place again.
    let children = json!([text("A"), second("!"), text("11{%%}"), wiki]);
    check(&children, "A %% x\n!11\\{%%}:wiki[a]\n", &[])?;
    let mut nested = wiki.clone();
    nested["fallback"] = json!([{"type": "small_caps", "children": [text("y")]}]);
    let children = json!([text("A"), second("!"), text("11{%%}"), nested]);
    check(&children, "A %% x\n!11\\{%%}:wiki[a]\n", &[])?;
    // Text right before the source closes its place, whatever else is read.
    let mut children = vec![text("A"), second("``a %% b``"), code("c")];
    children.extend(std::iter::repeat_n(strong(&json!([text("k")])), 5));
    children.extend([text("x"), wiki.clone()]);
    let (written, lost) = write(&json!(children))?;
    assert!(
        written.ends_with("xy\n") && lost.contains(&"9".to_string()),
        "{lost:?}"
    );
    let mut children = vec![text("A"), second("!"), comment("second")];
    children.extend(std::iter::repeat_n(strong(&json!([text("k")])), 9));
    children.push(wiki.clone());
    let (written, lost) = write(&json!(children))?;
    assert!(
        written.ends_with("y\n") && lost.contains(&"12".to_string()),
        "{lost:?}"
    );
    let (written, lost) = write(&json!([text("A"), second("``a %% b``"), wiki]))?;
    assert_eq!(written, "A %% x\n``a %% b``:wiki[a]\n");
    assert!(!lost.contains(&"2".to_string()), "{lost:?}");
    Ok(())
}

#[test]
fn a_backtick_before_a_code_span_is_escaped_and_the_sources_stay() -> Result<(), Failure> {
    let sources = json!([text("`"), wiki("c", "c"), wiki("b", "b"), text("`")]);
    let link = json!({"type": "link", "href": "/u", "children": sources});
    check(
        &json!([link, code("c")]),
        "[\\`:wiki[c]:wiki[b]\\`](/u)`c`\n",
        &[],
    )?;
    check(
        &json!([strong(&sources), code("c")]),
        "*\\`:wiki[c]:wiki[b]\\`*`c`\n",
        &[],
    )
}

#[test]
fn a_source_that_a_repair_leaves_alone_is_no_loss() -> Result<(), Failure> {
    let wiki = wiki("a", "y");
    check(&json!([text("11{%%}"), wiki]), "11\\{%%}:wiki[a]\n", &[])?;
    check(
        &json!([text("a{% b %}"), wiki]),
        "a\\{% b %}:wiki[a]\n",
        &[],
    )?;
    check(&json!([text("a{%%}b"), wiki]), "a\\{%%}by\n", &["1"])?;
    // Beside a lost sibling too.
    let caps = |children: &Value| json!({"type": "small_caps", "children": children});
    let empty = strong(&json!([]));
    let braces = text("11{%%}");
    let kept = "11\\{%%}:wiki[a]\n";
    check_only(&json!([braces, wiki, empty]), kept, &["2"])?;
    check_only(&json!([braces, empty, wiki]), kept, &["1"])?;
    check_only(
        &json!([text("A"), wiki, braces, wiki]),
        "Ay11\\{%%}:wiki[a]\n",
        &["1"],
    )?;
    check_only(&json!([braces, caps(&json!([wiki]))]), kept, &["1"])?;
    check_only(
        &json!([caps(&json!([braces])), caps(&json!([wiki])), empty]),
        kept,
        &["0", "1", "2"],
    )
}

/// markup-carve/carve#8556: the mark is written as nothing, and the spans beside it do not join.
#[test]
fn an_empty_mark_between_a_code_span_and_a_backtick_is_the_only_loss() -> Result<(), Failure> {
    for kind in ["strong", "emphasis", "highlight", "superscript"] {
        let empty = json!({"type": kind, "children": []});
        check_only(&json!([code("c"), empty, text("`")]), "`c`\\`\n", &["1"])?;
        check_only(&json!([text("`"), empty, code("c")]), "\\``c`\n", &["1"])?;
    }
    Ok(())
}
