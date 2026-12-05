//! Readable HTML changes between two trees (C2-H-219 to C2-H-222).

use super::{Carve, Error, Options, Tree};
use finl_unicode::categories::{CharacterCategories, MajorCategory};
use serde_json::{Value, json};

const OPEN_INS: &str = "<ins class=\"carve-diff\">";
const OPEN_DEL: &str = "<del class=\"carve-diff\">";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Same,
    Pair,
    Old,
    New,
}

struct Step<'a> {
    kind: Kind,
    old: Option<&'a Value>,
    next: Option<&'a Value>,
}

struct Diff<'a> {
    host: &'a Carve,
    old: &'a Value,
    next: &'a Value,
    opts: &'a Options,
}

/// Renders the change from `before` to `after` as a safe HTML fragment.
/// The trees are left unchanged and ordinary render options apply.
///
/// # Errors
///
/// Returns the same render or tree errors as [`super::render_tree`].
pub fn render_diff(before: &Tree, after: &Tree, opts: &Options) -> Result<String, Error> {
    Carve::new().render_diff(before, after, opts)
}

impl Carve {
    /// A readable HTML diff with this host's registered renderers.
    ///
    /// # Errors
    ///
    /// Returns the same render or tree errors as [`Self::render_tree`].
    pub fn render_diff(
        &self,
        before: &Tree,
        after: &Tree,
        opts: &Options,
    ) -> Result<String, Error> {
        let old = super::deep_json(&super::encode_tree(before))
            .map_err(|e| Error::option("before", e.to_string()))?;
        let next = super::deep_json(&super::encode_tree(after))
            .map_err(|e| Error::option("after", e.to_string()))?;
        if equal(&old, &next) {
            return self.render_tree(after, opts);
        }
        let diff = Diff {
            host: self,
            old: &old,
            next: &next,
            opts,
        };
        let a = children(&old);
        let b = children(&next);
        diff.blocks(a, b)
    }
}

fn children(node: &Value) -> &[Value] {
    node.get("children")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn kind(node: &Value) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or("")
}

fn normalized(value: &Value, compatible: bool) -> Value {
    match value {
        Value::Array(items) => {
            Value::Array(items.iter().map(|x| normalized(x, compatible)).collect())
        }
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (key, part) in map {
                if matches!(
                    key.as_str(),
                    "pos" | "segments" | "srcByteLength" | "generatedId"
                ) {
                    continue;
                }
                if compatible
                    && matches!(
                        key.as_str(),
                        "children" | "fallback" | "title" | "short" | "prefix" | "suffix"
                    )
                {
                    continue;
                }
                if compatible && key == "value" && kind(value) == "text" {
                    continue;
                }
                out.insert(key.clone(), normalized(part, compatible));
            }
            Value::Object(out)
        }
        _ => value.clone(),
    }
}

fn equal(a: &Value, b: &Value) -> bool {
    normalized(a, false) == normalized(b, false)
}
fn compatible(a: &Value, b: &Value) -> bool {
    kind(a) == kind(b) && normalized(a, true) == normalized(b, true)
}

fn scores<'a>(old: &[Value], next: &[Value], same: impl Fn(&Value, &Value) -> bool) -> Vec<u32> {
    let width = next.len() + 1;
    let mut scores = vec![0; (old.len() + 1) * width];
    for i in (0..old.len()).rev() {
        for j in (0..next.len()).rev() {
            scores[i * width + j] = if same(&old[i], &next[j]) {
                scores[(i + 1) * width + j + 1] + 1
            } else {
                scores[(i + 1) * width + j].max(scores[i * width + j + 1])
            };
        }
    }
    scores
}

fn anchors(old: &[Value], next: &[Value]) -> Vec<(usize, usize)> {
    let width = next.len() + 1;
    let score = scores(old, next, equal);
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while score[i * width + j] > 0 {
        let left = score[i * width + j];
        let mut found = None;
        for oi in i..old.len() {
            if score[oi * width + j] < left {
                break;
            }
            for nj in j..next.len() {
                if equal(&old[oi], &next[nj]) && score[(oi + 1) * width + nj + 1] == left - 1 {
                    found = Some((oi, nj));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let Some((oi, nj)) = found else {
            break;
        };
        out.push((oi, nj));
        i = oi + 1;
        j = nj + 1;
    }
    out
}

fn gap<'a>(
    old: &'a [Value],
    next: &'a [Value],
    can_pair: impl Fn(&Value, &Value) -> bool,
) -> Vec<Step<'a>> {
    let mut out = Vec::new();
    let mut search = 0;
    for a in old {
        let found = (search..next.len()).find(|&j| can_pair(a, &next[j]));
        if let Some(j) = found {
            for b in &next[search..j] {
                out.push(Step {
                    kind: Kind::New,
                    old: None,
                    next: Some(b),
                });
            }
            out.push(Step {
                kind: Kind::Pair,
                old: Some(a),
                next: Some(&next[j]),
            });
            search = j + 1;
        } else {
            out.push(Step {
                kind: Kind::Old,
                old: Some(a),
                next: None,
            });
        }
    }
    for b in &next[search..] {
        out.push(Step {
            kind: Kind::New,
            old: None,
            next: Some(b),
        });
    }
    out
}

fn align<'a>(
    old: &'a [Value],
    next: &'a [Value],
    can_pair: impl Fn(&Value, &Value) -> bool + Copy,
) -> Vec<Step<'a>> {
    let mut out = Vec::new();
    let mut head = 0;
    while head < old.len() && head < next.len() && equal(&old[head], &next[head]) {
        out.push(Step {
            kind: Kind::Same,
            old: Some(&old[head]),
            next: Some(&next[head]),
        });
        head += 1;
    }
    let mut tail = 0;
    while tail < old.len() - head
        && tail < next.len() - head
        && equal(&old[old.len() - 1 - tail], &next[next.len() - 1 - tail])
    {
        tail += 1;
    }
    let old_mid = &old[head..old.len() - tail];
    let next_mid = &next[head..next.len() - tail];
    let mut oi = 0;
    let mut ni = 0;
    for (o, n) in anchors(old_mid, next_mid) {
        out.extend(gap(&old_mid[oi..o], &next_mid[ni..n], can_pair));
        out.push(Step {
            kind: Kind::Same,
            old: Some(&old_mid[o]),
            next: Some(&next_mid[n]),
        });
        oi = o + 1;
        ni = n + 1;
    }
    out.extend(gap(&old_mid[oi..], &next_mid[ni..], can_pair));
    for i in 0..tail {
        out.push(Step {
            kind: Kind::Same,
            old: Some(&old[old.len() - tail + i]),
            next: Some(&next[next.len() - tail + i]),
        });
    }
    out
}

fn inside(html: &str) -> &str {
    let Some(start) = html.find('>') else {
        return html;
    };
    let Some(end) = html.rfind("</") else {
        return html;
    };
    if end <= start {
        html
    } else {
        &html[start + 1..end]
    }
}

fn with_inside(html: &str, body: &str) -> String {
    let Some(start) = html.find('>') else {
        return html.to_string();
    };
    let Some(end) = html.rfind("</") else {
        return html.to_string();
    };
    if end <= start {
        return html.to_string();
    }
    format!("{}{}{}", &html[..start + 1], body, &html[end..])
}

fn replace_text_element(html: &str, body: &str) -> String {
    let re = regex::Regex::new(r"<(p|h[1-6]|li|dt|dd)\b[^>]*>").expect("fixed regex");
    let Some(found) = re.captures(html) else {
        return with_inside(html, body);
    };
    let tag = found.get(1).expect("tag").as_str();
    let open = found.get(0).expect("open");
    let start = open.end();
    let Some(close) = html[start..].find(&format!("</{tag}>")) else {
        return html.to_string();
    };
    format!("{}{}{}", &html[..start], body, &html[start + close..])
}

fn indent_after_first(html: &str, spaces: usize) -> String {
    let pad = " ".repeat(spaces);
    html.split('\n')
        .enumerate()
        .map(|(i, line)| {
            if i == 0 {
                line.to_string()
            } else {
                format!("{pad}{line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn quote_body(html: &str, body: &str) -> String {
    let Some(open_start) = html.find("<blockquote") else {
        return html.to_string();
    };
    let Some(open_end) = html[open_start..].find('>').map(|at| open_start + at + 1) else {
        return html.to_string();
    };
    let Some(close) = html.rfind("</blockquote>") else {
        return html.to_string();
    };
    let nested = body
        .lines()
        .map(|line| format!("  {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!("{}\n{}\n{}", &html[..open_end], nested, &html[close..])
}

fn marker(kind: Kind, html: &str) -> String {
    if html.is_empty() {
        return String::new();
    }
    let (open, close) = if kind == Kind::Old {
        (OPEN_DEL, "</del>")
    } else {
        (OPEN_INS, "</ins>")
    };
    format!("{open}{html}{close}")
}

fn block_marker(kind: Kind, html: &str) -> String {
    if html.is_empty() {
        return String::new();
    }
    let (open, close) = if kind == Kind::Old {
        (OPEN_DEL, "</del>")
    } else {
        (OPEN_INS, "</ins>")
    };
    let content = html
        .lines()
        .map(|line| {
            if line.trim_start().starts_with('<') && !line.starts_with("</code>") {
                format!("  {line}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!("{open}\n{content}\n{close}")
}

fn inert(html: &str) -> String {
    // The old region may display its safe classes, but cannot own any live target.
    let re = regex::Regex::new(r#"\s(?:id|name|data-carve-[\w-]+|data-source-[\w-]+)="[^"]*""#)
        .expect("fixed regex");
    re.replace_all(html, "").into_owned()
}

impl Diff<'_> {
    fn fragment(&self, doc: &Value, node: &Value, deleted: bool) -> Result<String, Error> {
        let mut one = doc.clone();
        one["children"] = json!([node]);
        let tree = Tree::from_value(&one)?;
        let mut options = self.opts.clone();
        if deleted {
            options.raw_html = false;
            options.roundtrip = false;
            options.source_lines = false;
        }
        let html = self.host.render_tree(&tree, &options)?;
        Ok(if deleted { inert(&html) } else { html })
    }

    fn inline_fragment(&self, doc: &Value, node: &Value, deleted: bool) -> Result<String, Error> {
        let para = json!({"type":"paragraph", "children": [node]});
        Ok(inside(&self.fragment(doc, &para, deleted)?).to_string())
    }

    fn text_diff(&self, a: &str, b: &str) -> Result<String, Error> {
        let old = tokens(a)
            .into_iter()
            .map(|s| json!({"type":"text", "value":s}))
            .collect::<Vec<_>>();
        let next = tokens(b)
            .into_iter()
            .map(|s| json!({"type":"text", "value":s}))
            .collect::<Vec<_>>();
        let mut out = String::new();
        let (mut removed, mut added) = (String::new(), String::new());
        for step in align(&old, &next, |_, _| false) {
            match step.kind {
                Kind::Same => {
                    out.push_str(&marker(Kind::Old, &removed));
                    out.push_str(&marker(Kind::New, &added));
                    removed.clear();
                    added.clear();
                    out.push_str(&self.inline_fragment(
                        self.next,
                        step.next.expect("same"),
                        false,
                    )?);
                }
                Kind::Old => removed.push_str(&self.inline_fragment(
                    self.old,
                    step.old.expect("old"),
                    true,
                )?),
                Kind::New => added.push_str(&self.inline_fragment(
                    self.next,
                    step.next.expect("new"),
                    false,
                )?),
                Kind::Pair => {}
            }
        }
        out.push_str(&marker(Kind::Old, &removed));
        out.push_str(&marker(Kind::New, &added));
        Ok(out)
    }

    fn inlines(&self, old: &[Value], next: &[Value]) -> Result<String, Error> {
        let mut out = String::new();
        for step in align(old, next, compatible) {
            let html = match step.kind {
                Kind::Old => marker(
                    Kind::Old,
                    &self.inline_fragment(self.old, step.old.expect("old"), true)?,
                ),
                Kind::New => marker(
                    Kind::New,
                    &self.inline_fragment(self.next, step.next.expect("new"), false)?,
                ),
                Kind::Same => self.inline_fragment(self.next, step.next.expect("same"), false)?,
                Kind::Pair => {
                    self.paired_inline(step.old.expect("pair"), step.next.expect("pair"))?
                }
            };
            out.push_str(&html);
        }
        Ok(out)
    }

    fn paired_inline(&self, a: &Value, b: &Value) -> Result<String, Error> {
        if kind(a) == "text" {
            return self.text_diff(
                a["value"].as_str().unwrap_or(""),
                b["value"].as_str().unwrap_or(""),
            );
        }
        if a.get("children").is_some() && b.get("children").is_some() {
            let after = self.inline_fragment(self.next, b, false)?;
            return Ok(with_inside(
                &after,
                &self.inlines(children(a), children(b))?,
            ));
        }
        Ok(format!(
            "{}{}",
            marker(Kind::Old, &self.inline_fragment(self.old, a, true)?),
            marker(Kind::New, &self.inline_fragment(self.next, b, false)?)
        ))
    }

    fn blocks(&self, old: &[Value], next: &[Value]) -> Result<String, Error> {
        let mut out = Vec::new();
        for step in align(old, next, compatible) {
            let html = self.block(step)?;
            if !html.is_empty() {
                out.push(html);
            }
        }
        Ok(out.join("\n"))
    }

    fn block(&self, step: Step<'_>) -> Result<String, Error> {
        match step.kind {
            Kind::Old => Ok(block_marker(
                Kind::Old,
                &self.fragment(self.old, step.old.expect("old"), true)?,
            )),
            Kind::New => Ok(block_marker(
                Kind::New,
                &self.fragment(self.next, step.next.expect("new"), false)?,
            )),
            Kind::Same => self.fragment(self.next, step.next.expect("same"), false),
            Kind::Pair => self.paired_block(step.old.expect("pair"), step.next.expect("pair")),
        }
    }

    fn paired_block(&self, a: &Value, b: &Value) -> Result<String, Error> {
        let after = self.fragment(self.next, b, false)?;
        if matches!(kind(b), "paragraph" | "heading" | "cell_paragraph") {
            let body = self.inlines(children(a), children(b))?;
            return Ok(replace_text_element(&after, &body));
        }
        if kind(b) == "table" {
            return self.table(a, b);
        }
        if kind(b) == "block_quote" {
            let old_children = children(a);
            let next_children = children(b);
            if old_children.len() == 1
                && next_children.len() == 1
                && kind(&old_children[0]) == "paragraph"
                && kind(&next_children[0]) == "paragraph"
            {
                return Ok(replace_text_element(
                    &after,
                    &self.inlines(children(&old_children[0]), children(&next_children[0]))?,
                ));
            }
            return Ok(quote_body(
                &after,
                &self.blocks(old_children, next_children)?,
            ));
        }
        if kind(b) == "list" {
            return self.list(a, b);
        }
        Ok(format!(
            "{}\n{}",
            block_marker(Kind::Old, &self.fragment(self.old, a, true)?),
            block_marker(Kind::New, &after)
        ))
    }

    fn list_item(&self, list: &Value, item: &Value, deleted: bool) -> Result<String, Error> {
        let mut one = list.clone();
        one["children"] = json!([item]);
        let html = self.fragment(if deleted { self.old } else { self.next }, &one, deleted)?;
        let Some(start) = html.find("<li") else {
            return Ok(String::new());
        };
        let Some(end) = html.rfind("</li>") else {
            return Ok(String::new());
        };
        Ok(html[start..end + 5].to_string())
    }

    fn list(&self, a: &Value, b: &Value) -> Result<String, Error> {
        let html = self.fragment(self.next, b, false)?;
        let mut items = Vec::new();
        for step in align(children(a), children(b), compatible) {
            let item = match step.kind {
                Kind::Old => {
                    let old = self.list_item(a, step.old.expect("old"), true)?;
                    with_inside(&old, &marker(Kind::Old, inside(&old)))
                }
                Kind::New => {
                    let next = self.list_item(b, step.next.expect("new"), false)?;
                    with_inside(&next, &marker(Kind::New, inside(&next)))
                }
                Kind::Same => self.list_item(b, step.next.expect("same"), false)?,
                Kind::Pair => {
                    let old = step.old.expect("pair");
                    let next = step.next.expect("pair");
                    let next_html = self.list_item(b, next, false)?;
                    let (old_first, next_first) = (children(old).first(), children(next).first());
                    if children(old).len() > 1 || children(next).len() > 1 {
                        let old_html = self.list_item(a, old, true)?;
                        let before = indent_after_first(inside(&old_html), 2);
                        let after = indent_after_first(inside(&next_html), 2);
                        with_inside(
                            &next_html,
                            &format!(
                                "{}{}",
                                marker(Kind::Old, &before),
                                marker(Kind::New, &after)
                            ),
                        )
                    } else if let (Some(x), Some(y)) = (old_first, next_first) {
                        if kind(x) == "paragraph"
                            && kind(y) == "paragraph"
                            && children(old).len() == 1
                            && children(next).len() == 1
                        {
                            replace_text_element(
                                &next_html,
                                &self.inlines(children(x), children(y))?,
                            )
                        } else {
                            next_html
                        }
                    } else {
                        next_html
                    }
                }
            };
            items.push(item);
        }
        let Some(first) = html.find("<li") else {
            return Ok(html);
        };
        let Some(last) = html.rfind("</li>") else {
            return Ok(html);
        };
        let line = html[..first].rfind('\n').map_or(first, |n| n + 1);
        let body = items
            .iter()
            .map(|item| format!("  {item}"))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(format!("{}{}{}", &html[..line], body, &html[last + 5..]))
    }

    fn table(&self, a: &Value, b: &Value) -> Result<String, Error> {
        let after = self.fragment(self.next, b, false)?;
        let old_groups = children(a);
        let next_groups = children(b);
        if old_groups.len() != next_groups.len() {
            return Ok(after);
        }
        let mut html = after;
        for (old_group, next_group) in old_groups.iter().zip(next_groups) {
            if kind(old_group) != kind(next_group) {
                continue;
            }
            let tag = match kind(next_group) {
                "table_head" => "thead",
                "table_body" => "tbody",
                "table_foot" => "tfoot",
                _ => continue,
            };
            let start_tag = format!("<{tag}>");
            let end_tag = format!("</{tag}>");
            let (Some(start), Some(end)) = (html.find(&start_tag), html.find(&end_tag)) else {
                continue;
            };
            let old_rows = children(old_group);
            let new_rows = children(next_group);
            if old_rows.len() != new_rows.len() {
                continue;
            }
            let mut rows = Vec::new();
            let region = &html[start + start_tag.len()..end];
            let row_re = regex::Regex::new(r"<tr[^>]*>.*?</tr>").expect("fixed regex");
            for (i, row_html) in row_re.find_iter(region).enumerate() {
                if let (Some(old_row), Some(new_row)) = (old_rows.get(i), new_rows.get(i)) {
                    rows.push(self.row(old_row, new_row, row_html.as_str())?);
                }
            }
            if rows.len() == new_rows.len() {
                let joined = rows
                    .into_iter()
                    .map(|s| format!("    {s}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                html.replace_range(start + start_tag.len()..end, &format!("\n{joined}\n  "));
            }
        }
        Ok(html)
    }

    fn row(&self, a: &Value, b: &Value, html: &str) -> Result<String, Error> {
        let old_cells = children(a);
        let next_cells = children(b);
        if old_cells.len() != next_cells.len() {
            return Ok(html.to_string());
        }
        let re = regex::Regex::new(r"<t[dh][^>]*>.*?</t[dh]>").expect("fixed regex");
        let parts = re.find_iter(html).collect::<Vec<_>>();
        if parts.len() != next_cells.len() {
            return Ok(html.to_string());
        }
        let mut out = html.to_string();
        for (i, part) in parts.iter().enumerate().rev() {
            let old_inline = children(old_cells.get(i).unwrap())
                .first()
                .map(children)
                .unwrap_or(&[]);
            let new_inline = children(next_cells.get(i).unwrap())
                .first()
                .map(children)
                .unwrap_or(&[]);
            if !equal(&old_cells[i], &next_cells[i]) {
                out.replace_range(
                    part.range(),
                    &with_inside(part.as_str(), &self.inlines(old_inline, new_inline)?),
                );
            }
        }
        Ok(out)
    }
}

fn token_class(ch: char) -> u8 {
    if matches!(
        ch.get_major_category(),
        MajorCategory::L | MajorCategory::N | MajorCategory::M
    ) {
        0
    } else if ch.is_whitespace() {
        1
    } else if ch.get_major_category() == MajorCategory::P {
        2
    } else {
        3
    }
}

fn tokens(input: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last = None;
    for ch in input.chars() {
        let class = token_class(ch);
        if last == Some(class) {
            out.last_mut().expect("last exists").push(ch);
        } else {
            out.push(ch.to_string());
        }
        last = Some(class);
    }
    out
}
