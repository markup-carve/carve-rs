//! carve-rs: what closes the paragraph of a lazy line besides its containers: a div's closing
//! line and a link definition that goes on.

use super::{IdentifiedBlock, Kind, Lazy, Path, is_space};

/// carve-rs: the divs the lazy reader saw open, outermost first: how many markers each stands
/// behind and how many colons close it. `path` holds the markers of the innermost one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct OpenDivs {
    path: Path,
    open: u8,
    divs: [(u8, usize); Lazy::DEPTH as usize],
}

impl OpenDivs {
    pub(super) fn push(&mut self, colons: usize, path: Path) {
        if let Some(div) = self.divs.get_mut(usize::from(self.open)) {
            *div = (path.depth, colons);
            self.open += 1;
            self.path = path;
        }
    }

    /// Closes the outermost div `rest` closes, with all in it, and returns its marker count.
    fn close(&mut self, level: u8, rest: &str) -> Option<u8> {
        let text = rest.trim_start_matches([' ', '\t']);
        let colons = text.bytes().take_while(|c| *c == b':').count();
        if colons < 3 || !text[colons..].trim_matches(is_space).is_empty() {
            return None;
        }
        let at = self.divs[..usize::from(self.open)]
            .iter()
            .position(|(depth, width)| {
                *depth <= level && !self.quoted(*depth, level) && *width <= colons
            })?;
        self.open = at as u8;
        Some(self.divs[at].0)
    }

    /// Whether a quote stands between `depth` and `level` markers: a div outside the quote reads
    /// its marker, not the colons behind it.
    fn quoted(&self, depth: u8, level: u8) -> bool {
        (depth..level).any(|marker| self.path.quotes & (1 << marker) != 0)
    }

    /// Drops the divs behind more markers than the `level` a line repeats.
    fn leave(&mut self, level: u8) {
        while self.open > 0 && self.divs[usize::from(self.open) - 1].0 > level {
            self.open -= 1;
        }
    }
}

impl Lazy {
    /// Whether the line closes an open div, and with it whatever the div holds. djot.js asks the
    /// outermost div first, and none while a code block is open.
    pub(super) fn closes_div(&mut self, content: &str, base: usize) -> bool {
        if self.fence.is_some() {
            return false;
        }
        let Some(mut divs) = self.divs.take() else {
            return false;
        };
        let (level, at) = divs.path.walk(content, base);
        let closed = divs.close(level, &content[at..]);
        if let Some(depth) = closed {
            *self = Self {
                content_col: self.content_col,
                open: (depth > 0).then(|| divs.path.prefix(depth)),
                ..Self::default()
            };
        } else if !(self.allows() && matches!(IdentifiedBlock::new(content).kind, Kind::Paragraph)) {
            divs.leave(level);
        }
        self.divs = (divs.open > 0).then_some(divs);
        closed.is_some()
    }

    /// Whether the line holds the destination of the link definition above it, which leaves no
    /// paragraph open.
    pub(super) fn goes_on_in_definition(&mut self, content: &str, base: usize) -> bool {
        let Some(definition) = self.definition.take() else {
            return false;
        };
        let (path, column) = *definition;
        let (level, at) = path.walk(content, base);
        let text = content[at..].trim_start_matches([' ', '\t']);
        let goes_on = level == path.depth
            && base + content.len() - text.len() > column
            && !text.trim_matches(is_space).is_empty()
            && IdentifiedBlock::link_definition_line("", text);
        self.definition = goes_on.then_some(definition);
        goes_on
    }
}
