//! The columns that cells cover in the rows below them, kept as ranges.

use std::ops::Range;

/// Ranges of columns, each covered to before a row, in any order and with any
/// overlap. Both calls take logarithmic time in the highest column.
#[derive(Default)]
pub(super) struct CoveredColumns {
    root: Option<Stretch>,
}

impl CoveredColumns {
    /// `columns` ends at or below `usize::MAX / 2 + 1`.
    pub(super) fn cover(&mut self, columns: &Range<usize>, end_row: usize) {
        if columns.is_empty() {
            return;
        }
        let mut root = self.root.take().unwrap_or_else(|| Stretch::new(0, 1));
        while root.end < columns.end {
            root = root.doubled();
        }
        root.cover(columns, end_row);
        self.root = Some(root);
    }

    /// The first column from `column` on that no range covers in `row`.
    pub(super) fn first_free(&self, column: usize, row: usize) -> usize {
        self.root
            .as_ref()
            .map_or(column, |root| root.first_free(column, row))
    }
}

/// The columns `start` to before `end`, halved only where a range covers a
/// part of them.
struct Stretch {
    start: usize,
    end: usize,
    /// Every column is covered in the rows before this one.
    end_row: usize,
    halves: Option<Box<[Stretch; 2]>>,
}

impl Stretch {
    const fn new(start: usize, end: usize) -> Self {
        Self { start, end, end_row: 0, halves: None }
    }

    fn doubled(self) -> Self {
        let (middle, end) = (self.end, self.end * 2);
        Self {
            halves: Some(Box::new([self, Self::new(middle, end)])),
            ..Self::new(0, end)
        }
    }

    fn cover(&mut self, columns: &Range<usize>, end_row: usize) {
        if end_row <= self.end_row || columns.end <= self.start || columns.start >= self.end {
            return;
        }
        if columns.start <= self.start && columns.end >= self.end {
            self.end_row = end_row;
            return;
        }
        let (start, end) = (self.start, self.end);
        let [left, right] = &mut **self.halves.get_or_insert_with(|| {
            let middle = start.midpoint(end);
            Box::new([Self::new(start, middle), Self::new(middle, end)])
        });
        left.cover(columns, end_row);
        right.cover(columns, end_row);
        self.end_row = self.end_row.max(left.end_row.min(right.end_row));
    }

    fn first_free(&self, column: usize, row: usize) -> usize {
        if column >= self.end {
            return column;
        }
        if self.end_row > row {
            return self.end;
        }
        let Some([left, right]) = self.halves.as_deref() else {
            return column;
        };
        let at = left.first_free(column, row);
        if at < right.start { at } else { right.first_free(at, row) }
    }
}
