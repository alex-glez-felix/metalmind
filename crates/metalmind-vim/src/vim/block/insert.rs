//! `I`, `A` y `c` sobre un bloque: se escribe en la primera línea de cada
//! uno y, al salir de Insert con `<Esc>`, lo escrito se copia a las demás.

use metalmind_buffer::{Bias, Buffer, ByteOffset, PerSelection, Selection, Selections};

use super::{Vim, at_corners, corners, cursors_at, primary_size};
use crate::Target;
use crate::VimError;
use crate::block::{self, Block, BlockEdit, Pending, Writers};
use crate::dot::{BlockChange, Change, Dot};
use crate::insert::left_of;
use crate::lines::{at_byte_column, clamp_normal};

/// La línea de `offset` y su byte en ella.
fn line_and_byte(buffer: &Buffer, offset: ByteOffset) -> (usize, usize) {
    let line = buffer.line_of(offset);
    (line, offset.get() - buffer.line_start(line).get())
}

impl Vim {
    /// `I` o `A`; con count, lo escrito se repite antes de copiarse a las
    /// demás líneas.
    pub(in crate::vim) fn insert_in_block(
        &mut self,
        append: bool,
        t: &mut Target<'_>,
    ) -> Result<(), VimError> {
        let count = self.take_count();
        let blocks = self.finish_block(t);
        self.start_block_insert(append, count, &blocks, t)
    }

    /// Al salir de Insert con `<Esc>`, lo escrito en la primera línea de cada
    /// bloque se repite en las demás. Devuelve dónde quedan los cursores: con
    /// `I` o `A`, en la esquina del bloque; si no, como en vim, en el mismo
    /// byte de su línea aunque una copia haya corrido el texto.
    pub(in crate::vim) fn replicate_in_block(
        &mut self,
        t: &mut Target<'_>,
    ) -> Result<Option<Selections>, VimError> {
        let columns = t.pane.viewport.columns();
        let Some(finishes) = self
            .block_insert
            .take()
            .and_then(|writers| writers.finish(t.buffer, t.selections, columns))
        else {
            return Ok(None);
        };
        let (edits, cursors): (Vec<_>, Vec<_>) = finishes
            .into_iter()
            .zip(t.selections.iter())
            .map(|(finish, selection)| {
                let left = line_and_byte(t.buffer, left_of(t.buffer, selection.head));
                (finish.edits, (finish.cursor, left))
            })
            .unzip();
        let edits = edits.into_iter().flatten();
        // Lo repetido no trae saltos de línea: las líneas siguen siendo las mismas.
        let map = t.buffer.apply(block::without_overlaps(edits))?;
        let cursors = cursors
            .into_iter()
            .map(|(corner, (line, byte))| match corner {
                Some(corner) => map.map(corner, Bias::Before),
                None => at_byte_column(t.buffer, line, byte),
            });
        Ok(cursors_at(t.buffer, cursors.collect()))
    }

    pub(super) fn start_block_insert(
        &mut self,
        append: bool,
        count: Option<usize>,
        blocks: &PerSelection<Block>,
        t: &mut Target<'_>,
    ) -> Result<(), VimError> {
        let columns = t.pane.viewport.columns();
        let starts = blocks.map(|block| Pending::insert(t.buffer, *block, append, columns));
        // Como vim, `u` vuelve a donde empezó a escribirse.
        t.buffer
            .begin_transaction(starts.to_selections(|start| Selection::cursor(start.at)))?;
        let writers = Writers::new(t.buffer, starts.iter().map(|start| start.pending));
        let paddings = starts.iter().filter_map(|start| start.padding.clone());
        let map = t.buffer.apply(block::without_overlaps(paddings))?;
        let cursors = starts.to_selections(|s| Selection::cursor(map.map(s.at, Bias::After)));
        let change = Change::Block(BlockChange::Insert { append }, primary_size(blocks));
        self.enter_block_insert(cursors, writers, Dot::new(change, count, None), t);
        Ok(())
    }

    /// `c`: borra cada bloque y escribe donde empezaba en su primera línea.
    pub(super) fn change_blocks(
        &mut self,
        blocks: &PerSelection<Block>,
        dot: Dot,
        t: &mut Target<'_>,
    ) -> Result<(), VimError> {
        let columns = t.pane.viewport.columns();
        let corners: Vec<usize> = corners(blocks, t.buffer, columns)
            .into_iter()
            .zip(blocks.iter())
            .map(|(corner, block)| corner.get() - t.buffer.line_start(block.first).get())
            .collect();
        let plans: Vec<_> = blocks
            .iter()
            .map(|block| block::edit(t.buffer, block, BlockEdit::Delete, columns))
            .collect();
        t.buffer
            .begin_transaction(at_corners(blocks, t.buffer, t.pane.viewport.columns()))?;
        let columns_before: Vec<usize> = plans
            .iter()
            .map(|plan| line_and_byte(t.buffer, plan.at).1)
            .collect();
        let (cursors, map) = block::apply(t.buffer, &plans)?;
        let (cursors, pending): (Vec<_>, Vec<_>) = blocks
            .iter()
            .zip(cursors.into_iter().zip(corners))
            .zip(plans.iter().zip(columns_before))
            .map(|((block, (cursor, corner)), (plan, column))| {
                // Lo que otro bloque borró antes en la misma línea corre la esquina.
                let (_, now) = line_and_byte(t.buffer, map.map(plan.at, Bias::Before));
                let corner = corner.saturating_sub(column.saturating_sub(now));
                let cursor = clamp_normal(t.buffer, cursor);
                let start = Pending::change(t.buffer, *block, cursor, corner, columns);
                (Selection::cursor(start.at), start.pending)
            })
            .unzip();
        let writers = Writers::new(t.buffer, pending);
        let cursors = Selections::new(cursors).unwrap_or_else(|| t.selections.clone());
        self.enter_block_insert(cursors, writers, dot, t);
        Ok(())
    }

    /// Pasa a Insert con un cursor donde empieza cada bloque.
    fn enter_block_insert(
        &mut self,
        cursors: Selections,
        writers: Writers,
        dot: Dot,
        t: &mut Target<'_>,
    ) {
        *t.selections = cursors;
        self.block_insert = Some(writers);
        self.start_insert(dot, t.buffer.len().get());
    }
}
