fn append_note_ids<'a>(
    range: &Range<'a>,
    value: crate::view::V<'_>,
    counts: &mut HashMap<u64, usize>,
    taken: &mut crate::resolve::slug::Taken,
    collisions: bool,
    ids: &mut Vec<IdRec<'a>>,
    seen: &mut HashMap<String, usize>,
) {
    if matches!(range.kind, "footnote_ref" | "inline_footnote")
        && let Some(number) = value.at("number").as_u64()
    {
        let count = counts.entry(number).or_default();
        *count += 1;
        if *count == 1 {
            let base = format!("fn{number}");
            push_id(
                ids,
                seen,
                IdRec {
                    id: Cow::Owned(if collisions {
                        taken.unique(&base)
                    } else {
                        base
                    }),
                    owner: "footnote",
                    start: range.start,
                    heading_text: None,
                    rendered: true,
                    xref: false,
                },
            );
        }
        let suffix = if *count == 1 {
            String::new()
        } else {
            format!("-{count}")
        };
        let base = format!("fnref{number}{suffix}");
        push_id(
            ids,
            seen,
            IdRec {
                id: Cow::Owned(value.at("attrs").at("id").as_str().map_or_else(
                    || {
                        if collisions {
                            taken.unique(&base)
                        } else {
                            base
                        }
                    },
                    str::to_owned,
                )),
                owner: range.kind,
                start: range.start,
                heading_text: None,
                rendered: true,
                xref: false,
            },
        );
    }
}

fn reserve_generated_prefixes(
    values: &[crate::view::V<'_>],
    taken: &mut crate::resolve::slug::Taken,
) {
    for value in values {
        for id in [value.at("attrs").at("id"), value.at("generatedId")] {
            if let Some(id) = id.as_str()
                && (id.starts_with("fn") || id.starts_with("adm-"))
            {
                taken.reserve(id);
            }
        }
    }
}

fn append_tree_node_ids<'a, 'v: 'a>(
    range: &Range<'a>,
    value: crate::view::V<'v>,
    generated: Option<&HashMap<usize, String>>,
    raw_html: bool,
    ids: &mut Vec<IdRec<'a>>,
    seen: &mut HashMap<String, usize>,
) {
    let authored = value
        .get("attrs")
        .and_then(|attrs| attrs.get("id"))
        .and_then(crate::view::V::as_str)
        .map(Cow::Borrowed);
    let heading = (range.kind == "heading").then(|| match generated {
        Some(generated) => generated.get(&range.start).cloned().map(Cow::Owned),
        None => value
            .get("generatedId")
            .and_then(crate::view::V::as_str)
            .map(Cow::Borrowed),
    });
    for id in [authored, heading.flatten()].into_iter().flatten() {
        push_id(
            ids,
            seen,
            IdRec {
                id,
                owner: range.kind,
                start: range.start,
                heading_text: (range.kind == "heading").then(|| plain_children(value)),
                rendered: range.kind != "frontmatter"
                    && !(range.kind == "raw_block"
                        && (raw_html || value.at("format").as_str() != Some("html"))),
                xref: range.kind == "heading" || numbered_caption(value),
            },
        );
    }
}

/// The `name` values of a node that renders as an `a` element (C2-H-022).
fn append_anchor_names<'v>(range: &Range<'_>, value: crate::view::V<'v>, out: &mut Vec<&'v str>) {
    let anchor = match range.kind {
        "link" => value.get("href").is_some(),
        "autolink" | "footnote_ref" | "inline_footnote" => true,
        _ => false,
    };
    let Some(pairs) = value.at("attrs").at("keyValues").as_array() else {
        return;
    };
    if !anchor {
        return;
    }
    for pair in pairs {
        let pair = pair.as_array();
        let key = pair
            .and_then(crate::view::Arr::first)
            .and_then(crate::view::V::as_str);
        if key.is_some_and(|key| key.eq_ignore_ascii_case("name"))
            && let Some(name) = pair
                .and_then(|pair| pair.get(1))
                .and_then(crate::view::V::as_str)
        {
            out.push(name);
        }
    }
}

impl<'a> TreeFacts<'a> {
    /// `generated`: the heading ids of a parse with other heading id options, by the start of the heading.
    pub fn read<'v: 'a>(
        ranges: &[Range<'a>],
        values: &[crate::view::V<'v>],
        document: Option<crate::view::V<'v>>,
        generated: Option<&HashMap<usize, String>>,
        raw_html: bool,
        source_len: usize,
    ) -> Self {
        let mut seen = HashMap::new();
        let mut ids = Vec::new();
        let mut keyed = std::collections::HashSet::new();
        let mut footnote_refs = HashMap::<u64, usize>::new();
        let mut anchor_names = Vec::new();
        let mut taken = crate::resolve::slug::Taken::default();
        reserve_generated_prefixes(values, &mut taken);
        let collisions = !taken.is_empty();
        let admonitions = generated_admonition_ids(ranges, values, &mut taken, collisions);
        for (at, (range, value)) in ranges.iter().zip(values).enumerate() {
            if matches!(range.kind, "link" | "image") && value.get("key").is_some() {
                keyed.insert(at as u32);
            }
            append_tree_node_ids(range, *value, generated, raw_html, &mut ids, &mut seen);
            if let Some(id) = admonitions.get(&at) {
                push_id(
                    &mut ids,
                    &mut seen,
                    IdRec {
                        id: Cow::Owned(id.clone()),
                        owner: range.kind,
                        start: range.start,
                        heading_text: None,
                        rendered: true,
                        xref: false,
                    },
                );
            }
            append_note_ids(
                range,
                *value,
                &mut footnote_refs,
                &mut taken,
                collisions,
                &mut ids,
                &mut seen,
            );
            if raw_html
                && matches!(range.kind, "raw_block" | "raw_inline")
                && value.at("format").as_str() == Some("html")
                && let Some(raw) = value.at("value").as_str()
            {
                add_raw_html_ids(raw, range.kind, range.start, &mut ids, &mut seen);
            }
            append_anchor_names(range, *value, &mut anchor_names);
        }
        // C2-H-022: the `name` of a rendered `a` is a target too, read after the tree ids as carve-js reads the HTML.
        for name in anchor_names {
            push_id(
                &mut ids,
                &mut seen,
                IdRec {
                    id: Cow::Owned(name.to_owned()),
                    owner: "html",
                    start: source_len,
                    heading_text: None,
                    rendered: true,
                    xref: false,
                },
            );
        }
        let document = document.map(|document| {
            Box::new(move || document.to_value()) as Box<dyn Fn() -> serde_json::Value + 'a>
        });
        Self {
            ids,
            keyed,
            document,
        }
    }
}

/// The source layout entries of the document (C2-L-009), with the entry of each path.
struct Layout {
    entries: Vec<serde_json::Value>,
    by_path: HashMap<String, u32>,
}

/// The first line at or after `line` that no range has painted, with the path halved on the way.
fn skip_painted(next: &mut [usize], mut line: usize) -> usize {
    while next[line] != line {
        next[line] = next[next[line]];
        line = next[line];
    }
    line
}

/// For each line, the nearest line above and below it in the source of its pipe table whose raw body does not
/// start with `%%` (C2-W-149).
struct TableLines {
    above: Vec<Option<u32>>,
    below: Vec<Option<u32>>,
}

