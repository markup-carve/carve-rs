//! The HTML of deeply nested blocks, held apart until the document is complete: moving it once per level around it
//! would take the cube of the depth.

use super::Diff;
use super::layout::indent_html;
use super::outline::SHALLOW;
use std::cell::RefCell;

const OPEN: &str = "<carve-body n=\"";
const CLOSE: &str = "\"></carve-body>";

#[derive(Default)]
pub(super) struct Bodies(RefCell<Vec<String>>);

impl Bodies {
    /// Holds `html` and returns the block line that stands for it.
    fn hold(&self, html: String) -> String {
        let mut held = self.0.borrow_mut();
        held.push(html);
        format!("{OPEN}{}{CLOSE}", held.len() - 1)
    }

    /// `html` with every held body at its place.
    pub(super) fn written(&self, html: String) -> String {
        let held = self.0.borrow();
        if held.is_empty() {
            return html;
        }
        let mut lines = Vec::new();
        write(&html, 0, &held, &mut lines);
        lines.join("\n")
    }
}

fn write(html: &str, level: usize, held: &[String], out: &mut Vec<String>) {
    let html = indent_html(html, i32::try_from(level).unwrap_or(i32::MAX));
    for line in html.split('\n') {
        let name = line.trim_start_matches(' ');
        let number = name
            .strip_prefix(OPEN)
            .and_then(|rest| rest.strip_suffix(CLOSE));
        match number.and_then(|at| held.get(at.parse::<usize>().ok()?)) {
            Some(body) => write(body, (line.len() - name.len()) / 2, held, out),
            None => out.push(line.to_string()),
        }
    }
}

impl Diff<'_> {
    /// `html`, or what stands for it deep in the document. HTML of an author or a host can name or leave open any
    /// element, so it stays in place.
    pub(super) fn held(&self, html: String) -> String {
        let own = !self.opts.raw_html
            && self.opts.code_block_renderer.is_none()
            && self.host.extensions.is_empty();
        if own && self.nested.get() >= SHALLOW && html.contains('\n') {
            self.bodies.hold(html)
        } else {
            html
        }
    }
}
