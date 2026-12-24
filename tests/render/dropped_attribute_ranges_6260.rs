//! C2-W-138: the range of a dropped reserved attribute is its key and value (carve-rs#6260).
use serde_json::{Value, json};

type Checked = Result<(), Box<dyn std::error::Error>>;

/// Renders `source` and checks the source text at the range of each dropped attribute.
fn check(source: &str, spoiler: bool, expected: &[&str]) -> Checked {
    let options = if spoiler {
        json!({"extensions": ["carve.spoiler"], "renderers": {"carve.spoiler": "standard"}})
    } else {
        json!({})
    };
    let request = json!({"call": "renderWithDiagnostics", "source": source, "options": options});
    let reply: Value = serde_json::from_str(&carve::api::json::call(&request.to_string()))?;
    let diagnostics = reply.pointer("/ok/diagnostics").and_then(Value::as_array);
    let mut found = Vec::new();
    for loss in diagnostics.ok_or_else(|| format!("{reply}"))? {
        assert_eq!(
            loss.get("code").and_then(Value::as_str),
            Some("carrier-attribute-dropped")
        );
        let offset = |name: &str| {
            let at = loss.pointer(&format!("/range/{name}"))?.as_u64()?;
            usize::try_from(at).ok()
        };
        let range = offset("startOffset")
            .zip(offset("endOffset"))
            .ok_or("no range")?;
        found.push((range.0, source.get(range.0..range.1).unwrap_or("?")));
    }
    let written: Vec<_> = expected
        .iter()
        .map(|entry| entry.split_once(' ').unwrap_or(("", "")))
        .map(|(at, text)| (at.parse().unwrap_or(usize::MAX), text))
        .collect();
    assert_eq!(found, written, "{source:?}");
    Ok(())
}

/// CC-8934, CC-8935, CC-8936.
#[test]
fn the_range_is_the_attribute_and_not_an_equal_text() -> Checked {
    check(
        ":spoiler[data-marker]{data-marker=x}\n",
        true,
        &["22 data-marker=x"],
    )?;
    check(
        ":spoiler[a]{data-marker=\"x\" data-carve-raw=y}\n",
        true,
        &["12 data-marker=\"x\"", "28 data-carve-raw=y"],
    )?;
    check(
        "`{data-marker=x}`{data-marker=x}\n",
        false,
        &["18 data-marker=x"],
    )
}

/// The value that counts is the last one, and an equal attribute of a child, a title or a fence body is another one.
#[test]
fn the_range_is_in_the_source_of_the_node_itself() -> Checked {
    for (source, expected) in [
        (
            "[a]{data-marker=\"a\\\"b\"}\n",
            &["4 data-marker=\"a\\\"b\""][..],
        ),
        (
            "[a](u){data-marker=y data-marker=x}\n",
            &["21 data-marker=x"],
        ),
        (
            "{.k data-marker=x}\n{#i}\n``` js\n{data-marker=x}\n```\n",
            &["4 data-marker=x"],
        ),
        (
            "``` js {data-marker=x}\n{data-marker=x}\n```\n",
            &["8 data-marker=x"],
        ),
        (
            "{data-marker=x}\n[r]: /url \"{data-marker=x}\"\n\n[x][r]\n",
            &["1 data-marker=x"],
        ),
        ("[a]({a=b){data-marker=x}\n", &["10 data-marker=x"]),
        ("[a]({a=b){data-marker=x}{foo=y}\n", &["10 data-marker=x"]),
        (
            "[a]({a=b){data-marker=x foo=\"{\"}{.c}\n",
            &["10 data-marker=x"],
        ),
        ("[a]{Data-Marker=x}\n", &["4 Data-Marker=x"]),
        ("|{> data-marker=x} a |\n", &["4 data-marker=x"]),
        ("|={?v data-marker=x} a |\n", &["6 data-marker=x"]),
    ] {
        check(source, false, expected)?;
        check(source, true, expected)?;
    }
    Ok(())
}

/// Failing braces in a fence body or a title are read once each.
#[test]
fn failing_braces_stay_linear() -> Checked {
    let braces = "{k=a k=".repeat(20_000);
    check(
        &format!("``` js {{data-marker=x}}\n{braces}\n```\n"),
        false,
        &["8 data-marker=x"],
    )?;
    let at = braces.len() + 10;
    check(
        &format!("[a](u \"{braces}\"){{data-marker=x}}\n"),
        false,
        &[&format!("{at} data-marker=x")],
    )
}
