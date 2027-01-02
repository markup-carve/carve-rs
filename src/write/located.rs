//! Loss entries located in the written tree, in document order.

use super::node::{id, span};
use super::state::Writer;
use super::{TEXT_AT, node, raw_text, state};
use crate::api::{ByteRange, Entry, WriterMark};
use crate::hash::{AddrMap, AddrSet};
use crate::view::V;

pub(super) const UNKNOWN_ALT: &str =
    "Carve source cannot spell an unknown alt text; the image is written with an empty one";

pub(super) const UNKNOWN_SRC: &str = "Carve source cannot spell an image without a destination; the image is written with an empty one";

/// C2-W-158: the record in document order of its paths. Entries at one place keep the order they were found in.
pub(super) fn located(doc: V<'_>, w: &Writer<'_>, text_at: bool) -> Vec<Entry> {
    let mut wanted: AddrSet<usize> = w.sp.losses.iter().filter_map(|l| l.node).collect();
    wanted.extend(w.unknown_alts.iter().copied());
    wanted.extend(w.unknown_srcs.iter().copied());
    let found = node::places(doc, &wanted);
    // C2-W-011: an image whose alt text is unknown, reported once at the image.
    let unknown = w.unknown_alts.iter().filter(|n| found.contains_key(n));
    let image_loss = |code, message: &str, n: usize| state::Loss {
        code,
        message: message.into(),
        node: Some(n),
        step: None,
        at: None,
        holds_fallback: false,
    };
    let alt_losses: Vec<state::Loss> = unknown
        .map(|&n| image_loss("image-alt-unknown", UNKNOWN_ALT, n))
        .collect();
    let src_losses: Vec<state::Loss> = w
        .unknown_srcs
        .iter()
        .filter(|n| found.contains_key(n))
        .map(|&n| image_loss("image-src-unknown", UNKNOWN_SRC, n))
        .collect();
    let mut nodes: AddrMap<usize, V<'_>> = AddrMap::default();
    if !wanted.is_empty() {
        let mut all = vec![doc];
        node::descendants(doc, &mut all);
        for n in all {
            if wanted.contains(&id(n)) {
                nodes.insert(id(n), n);
            }
        }
    }
    // C2-W-124: a raw block written as text reads back as a paragraph, so its one report stands at the node. The writer
    // itself keeps the field: a lost node would excuse what reads back wrong behind it.
    let raw_losses: AddrMap<usize, state::Loss> = nodes
        .iter()
        .filter(|(_, node)| raw_text::is_text(**node))
        .map(|(&n, node)| (n, state::Loss::of_node(*node)))
        .collect();
    let losses = w.sp.losses.iter().filter_map(|loss| {
        let raw = loss.node.and_then(|n| raw_losses.get(&n));
        match (raw, loss.step.as_deref()) {
            (Some(raw), Some("/format")) => Some(raw),
            (Some(_), Some("/value")) => None,
            _ => Some(loss),
        }
    });
    let losses = losses.chain(&alt_losses).chain(&src_losses);
    let mut keys = Vec::new();
    let mut entries: Vec<Entry> = losses
        .map(|l| {
            let place = l.node.and_then(|n| found.get(&n));
            keys.push(place.map(|(_, rank)| (*rank, usize::from(l.step.is_some()))));
            let mut path =
                place.map(|(p, _)| p.clone()).unwrap_or_default() + l.step.as_deref().unwrap_or("");
            if let Some(at) = l.at.filter(|_| text_at) {
                path = format!("{path}{TEXT_AT}{at}");
            }
            let range = place
                .and(l.node)
                .and_then(|n| nodes.get(&n).copied())
                .and_then(span)
                .map(|(start_offset, end_offset)| ByteRange {
                    start_offset,
                    end_offset,
                });
            Entry {
                mark: if l.holds_fallback {
                    WriterMark::Fallback
                } else {
                    WriterMark::None
                },
                ..loss_entry(l.code, l.message.clone(), path, range)
            }
        })
        .collect();
    root_metadata_losses(doc, &mut entries);
    // The fields of the document stand before its blocks.
    keys.resize(entries.len(), Some((0, 1)));
    if entries.len() < 2 {
        return entries;
    }
    if keys.iter().all(Option::is_some) {
        let mut keyed: Vec<_> = keys.into_iter().zip(entries).collect();
        keyed.sort_by_key(|(key, _)| *key);
        return keyed.into_iter().map(|(_, e)| e).collect();
    }
    in_document_order(doc, entries)
}

/// C2-W-158 for entries that carry only their paths: each sorts on the node its path names. An entry
/// resumes from the deepest node its path shares with the entry before it.
pub(crate) fn in_document_order(doc: V<'_>, entries: Vec<Entry>) -> Vec<Entry> {
    if entries.len() < 2 {
        return entries;
    }
    // The nodes on the previous path, each with the byte length of its pointer.
    let mut stack = vec![(0, doc)];
    let mut previous = "";
    let mut places = Vec::with_capacity(entries.len());
    for e in &entries {
        let path = e.path.as_deref().unwrap_or("");
        let shared = previous
            .bytes()
            .zip(path.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        while stack.len() > 1
            && stack.last().is_some_and(|(end, _)| {
                *end > shared || !(*end == path.len() || path.as_bytes().get(*end) == Some(&b'/'))
            })
        {
            stack.pop();
        }
        let (mut at, mut n) = stack.last().copied().unwrap_or((0, doc));
        let rest: Vec<&str> = path.get(at..).unwrap_or("").split('/').skip(1).collect();
        let mut used = 0;
        while let Some((c, k)) = rest.get(used..).and_then(|s| node::descend(n, s)) {
            at += rest
                .iter()
                .skip(used)
                .take(k)
                .map(|s| s.len() + 1)
                .sum::<usize>();
            used += k;
            n = c;
            stack.push((at, n));
        }
        places.push((id(n), used < rest.len()));
        previous = path;
    }
    let wanted: AddrSet<usize> = places.iter().map(|(n, _)| *n).collect();
    let ranks = node::places(doc, &wanted);
    let mut keyed: Vec<_> = places
        .into_iter()
        .map(|(n, field)| (ranks.get(&n).map_or(0, |(_, rank)| *rank), field))
        .zip(entries)
        .collect();
    keyed.sort_by_key(|(key, _)| *key);
    keyed.into_iter().map(|(_, e)| e).collect()
}

pub(super) fn loss_entry(
    code: &str,
    message: String,
    path: String,
    range: Option<ByteRange>,
) -> Entry {
    Entry {
        code: code.into(),
        severity: "warning".into(),
        channel: "render-loss".into(),
        message,
        path: Some(path),
        range,
        file: None,
        foreign_type: None,
        assessment: None,
        included_by: Vec::new(),
        mark: WriterMark::None,
    }
}

/// C2-A-193, C2-W-117: the fields of the document node, none of which has a spelling (`resources`: C2-A-131).
pub(super) fn root_metadata_losses(doc: V<'_>, out: &mut Vec<Entry>) {
    let mut lose = |path: String| {
        let name = path.replacen('/', ".", 1);
        let message = format!("Carve source cannot spell the document {name}");
        out.push(loss_entry(
            "field-unspellable",
            message,
            format!("/{path}"),
            None,
        ));
    };
    if let Some(metadata) = doc.get("metadata") {
        metadata.each(&mut |name, _| lose(format!("metadata/{name}")));
    }
    for name in ["attrs", "lang", "dir", "resources"] {
        if doc.get(name).is_some() {
            lose(name.to_string());
        }
    }
    let identity = node::declares_identity(doc);
    if let Some(data) = doc.get("data") {
        data.each(&mut |name, _| {
            if !node::is_standard_data(name, identity) {
                lose(format!("data/{}", node::escaped_key(name)));
            }
        });
    }
}
