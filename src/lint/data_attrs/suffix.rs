//! Nested attribute candidates share both valid and failed part tails.
//! A candidate can be considered even if the last brace is malformed.
use super::{BlockScan, byte, read_part, skip_spaces};
use crate::hash::AddrMap;

#[derive(Default)]
struct Suffixes {
    known: AddrMap<usize, bool>,
    path: Vec<usize>,
    scan: BlockScan,
}

impl Suffixes {
    fn accepts(&mut self, text: &str, from: usize) -> bool {
        let bytes = text.as_bytes();
        let mut at = skip_spaces(bytes, from + 1, text.len());
        let valid = loop {
            if let Some(&known) = self.known.get(&at) {
                break known;
            }
            self.path.push(at);
            let Some(end) = read_part(text, at, text.len(), &mut self.scan) else {
                break false;
            };
            at = skip_spaces(bytes, end, text.len());
            if byte(bytes, at) == b'}' {
                break at + 1 == text.len();
            }
            if at == end {
                break false;
            }
        };
        self.known.extend(self.path.drain(..).map(|p| (p, valid)));
        valid
    }
}

pub(in crate::lint) fn starts(attribute: &str) -> Vec<usize> {
    let mut suffixes = Suffixes::default();
    let mut starts = vec![0];
    for (at, _) in attribute.match_indices('{').skip(1) {
        if !crate::pair_marks::escaped(attribute, at) && suffixes.accepts(attribute, at) {
            starts.push(at);
        }
    }
    starts
}
