//! `~` en Normal, como `n_swapchar` de vim sin `tildeop`.

use std::ops::Range;

use super::Vim;
use crate::Target;
use crate::VimError;
use crate::dot::{Change, Dot};
use crate::motion::step_right;
use crate::operator::union;
use crate::transform::{Transform, cursor_on};

impl Vim {
    /// Desde cada cursor, sin tocar los registros. Falla, sin grabarse para
    /// `.`, si todos están en una línea vacía.
    pub(super) fn toggle_case_right(&mut self, t: &mut Target<'_>) -> Result<(), VimError> {
        let count = self.take_count();
        self.reset();
        let ranges = t.selections.map_to(|selection| {
            let line_end = t.buffer.line_end(t.buffer.line_of(selection.head));
            selection.head..step_right(t.buffer, selection.head, count.unwrap_or(1), line_end)
        });
        if ranges.iter().all(Range::is_empty) {
            self.fail();
            return Ok(());
        }
        self.last_change = Some(Dot::new(Change::ToggleCaseRight, count, None));
        let ends = ranges.map(|range| (t.buffer.line_of(range.end), t.buffer.column_of(range.end)));
        let edits = Transform::ToggleCase.edits(t.buffer, union(ranges.iter().cloned()))?;
        let changes = !edits.is_empty();
        if changes {
            t.buffer.begin_transaction(t.selections.clone())?;
            t.buffer.apply(edits)?;
        }
        let after = ends.to_selections(|&end| cursor_on(t.buffer, end));
        if changes {
            t.buffer.commit_transaction(after.clone())?;
        }
        *t.selections = after;
        Ok(())
    }
}
