//! C2-W-012: a write that loses only the blocks of table cells has nothing that its last steps could find.

use super::LOSS_SEARCHES;
use crate::api::{Carve, Error, ImportFormat, ImportOptions, WriteOptions};

const ROW: &str = "<tr><td><code>employee_0</code></td><td>it's ~x~ =x= <b>bold</b></td></tr>";

/// How often the last steps search the whole source in an import of `lossy` beside other rows, and in a write of its tree.
fn searches(lossy: &str) -> Result<(usize, usize), Error> {
    let html = format!(
        "<ul><li>x</li></ul><table>{lossy}{}</table>",
        ROW.repeat(20)
    );
    let count = || LOSS_SEARCHES.with(std::cell::Cell::get);
    let before = count();
    let options = ImportOptions::new(ImportFormat::Html);
    let imported = Carve::new().import_document(&html, &options)?;
    let between = count();
    let written = Carve::new().write_with_diagnostics(&imported.tree, &WriteOptions::default())?;
    assert_eq!(written.source, imported.source);
    Ok((between - before, count() - between))
}

#[test]
fn a_cell_with_blocks_adds_no_search_of_the_source() -> Result<(), Error> {
    for blocks in [
        "<p>a</p><p>b</p>",
        "<ul><li>a</li><li>b</li></ul>",
        "<pre>a\n  b</pre>",
        "<h3>~x~</h3><p>=x= <i>c </i></p>",
        "<table><tr><td>a</td><td>b</td></tr></table>",
    ] {
        let row = format!("<tr><td>{blocks}</td><td>x</td></tr>");
        assert_eq!(searches(&row)?, (0, 0), "{blocks}");
    }
    Ok(())
}

/// Two code spans with nothing between them are one in the source, which can hide another loss.
#[test]
fn another_loss_keeps_the_last_steps() -> Result<(), Error> {
    let row = "<tr><td><p>a</p><p>b</p></td><td><code>a</code><code>b</code></td></tr>";
    let (import, write) = searches(row)?;
    assert!(import > 0 && write > 0, "{import} and {write}");
    Ok(())
}
