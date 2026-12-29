//! The writer does the same work for each block that loses content, however many stand in the document. The tests
//! count allocated bytes instead of time.

use carve::api::{Carve, Error, FormatOptions, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;

thread_local! {
    pub(super) static BYTES: Cell<usize> = const { Cell::new(0) };
    static LIVE: Cell<isize> = const { Cell::new(0) };
}

fn count(size: usize) {
    let _ = BYTES.try_with(|bytes| bytes.set(bytes.get() + size));
    hold(size.cast_signed());
}

fn hold(size: isize) {
    let _ = LIVE.try_with(|live| live.set(live.get() + size));
}

// SAFETY: every call goes to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size());
        unsafe { System.alloc(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count(size);
        hold(-layout.size().cast_signed());
        unsafe { System.realloc(ptr, layout, size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        hold(-layout.size().cast_signed());
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The bytes that a write of `blocks` allocates, and its source and the paths of its losses.
fn write(blocks: &[Value]) -> Result<(usize, String, Vec<String>), Error> {
    let tree = json!({"type": "document", "astVersion": "3.0", "children": blocks});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let carve = Carve::new();
    let before = BYTES.get();
    let written = carve.write_with_diagnostics(&tree, &WriteOptions::default())?;
    let bytes = BYTES.get() - before;
    let losses = written.diagnostics.iter();
    let losses = losses.map(|loss| format!("{} {}", loss.code, loss.path.as_deref().unwrap_or("")));
    Ok((bytes, written.source, losses.collect()))
}

fn paragraph(first: &Value) -> Value {
    json!({"type": "paragraph", "children": [first, {"type": "text", "value": " *x* yy"}]})
}

fn raw() -> Value {
    json!({"type": "raw_inline", "format": "html", "value": "a\n\nb"})
}

/// Twice the blocks may allocate at most 2.1 times the bytes.
fn assert_linear(block: &Value) -> Result<(), Error> {
    let bytes = |count: usize| write(&vec![block.clone(); count]).map(|written| written.0);
    let (short, long) = (bytes(300)?, bytes(600)?);
    assert!(
        long * 10 <= short * 21,
        "{block}: {short} and {long} bytes for twice the blocks"
    );
    Ok(())
}

#[test]
fn paragraphs_that_read_back_as_two_blocks() -> Result<(), Error> {
    let math = json!({"type": "math", "display": false, "value": "a\n\nb"});
    let text = json!({"type": "text", "value": "a\n\nb"});
    for first in [raw(), math, text] {
        assert_linear(&paragraph(&first))?;
    }
    Ok(())
}

/// A trial write of one block copies no losses of the blocks before it.
#[test]
fn trials_after_other_losses() -> Result<(), Error> {
    let text = json!({"type": "text", "value": "p"});
    let link = json!({"type": "link", "href": "u\nv", "children": [text]});
    assert_linear(&paragraph(&link))?;
    assert_linear(&json!({"type": "leaf_extension", "name": "toc", "children": [link]}))
}

#[test]
fn each_raw_inline_over_a_blank_line_is_reported() -> Result<(), Error> {
    let (_, source, losses) = write(&vec![paragraph(&raw()); 3])?;
    assert_eq!(source, ["`a\n\nb`{=html} \\*x* yy\n"; 3].join("\n"));
    let paths = (0..3).map(|at| format!("structure-unspellable /children/{at}/children/0"));
    assert_eq!(losses, paths.collect::<Vec<_>>());
    Ok(())
}

/// The nightly fuzz run found that `fmt` kept its copy of a tree with a blank before a CR.
#[test]
fn a_format_frees_everything_it_allocates() -> Result<(), Error> {
    let carve = Carve::new();
    for source in [
        "a \r",
        "= a \r\r- b \r  c\t\r",
        "- a\n\n  b\n- c\n",
        "a b\n",
    ] {
        let run = || {
            carve
                .format_with_diagnostics(source, &FormatOptions::default())
                .map(drop)
        };
        run()?;
        let before = LIVE.get();
        (0..50).try_for_each(|_| run())?;
        assert_eq!(LIVE.get(), before, "{source:?}");
    }
    Ok(())
}

/// carve#8957: each link behind a copied citation is written again with a backslash in front of the citation.
#[test]
fn many_links_behind_citations_take_linear_work() -> Result<(), Error> {
    let citation = json!({"type": "citation", "key": "j", "namespace": "citation"});
    let group =
        json!({"type": "citation_group", "raw": "[@k, \\] [OK](ka)]", "children": [citation]});
    let ok = json!({"type": "text", "value": "OK"});
    let link = json!({"type": "link", "href": "ka", "children": [ok]});
    let paragraph = json!({"type": "paragraph", "children": [group, link]});
    let (small, source, losses) = write(&vec![paragraph.clone(); 20])?;
    assert!(
        source.starts_with("\\[@k, \\] [OK](ka)][OK](ka)\n"),
        "{source}"
    );
    assert_eq!(losses.len(), 20);
    let (large, ..) = write(&vec![paragraph; 160])?;
    assert!(large < small * 12, "{small} bytes for 20, {large} for 160");
    Ok(())
}

/// The items behind a lone CR read back as the text of its paragraph, so the writer tries their authored source
/// (carve#8978). A block whose source is its spelling costs no write of the whole group.
#[test]
fn items_behind_a_lone_cr_are_written_at_a_linear_cost() -> Result<(), Error> {
    for line in ["- a\n", "- }\n"] {
        let bytes = |count: usize| -> Result<usize, Error> {
            let source = format!("- \r\r\n{}", line.repeat(count));
            let carve = Carve::new();
            let before = BYTES.get();
            let formatted = carve.format_with_diagnostics(&source, &FormatOptions::default())?;
            assert_eq!(formatted.diagnostics.len(), 1, "{source:?}");
            Ok(BYTES.get() - before)
        };
        let (small, large) = (bytes(100)?, bytes(400)?);
        assert!(large < small * 6, "{line:?}: {small} to {large} bytes");
    }
    Ok(())
}
