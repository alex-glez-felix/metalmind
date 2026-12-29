//! Escribir en varios bloques a la vez con `I`, `A` o `c`: cada cursor mide
//! su primera línea como si los demás no escribieran en ella.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Range;

use metalmind_buffer::{Buffer, ByteOffset, Edit, Selections};

use super::insert::{Insertion, Pending};
use crate::columns::Columns;
use crate::lines::at_byte_column;

/// Los bloques en los que se escribe, uno por cursor y en su orden.
#[derive(Debug)]
pub(crate) struct Writers {
    blocks: Vec<Pending>,
    /// Las líneas donde escribe más de un cursor, como estaban antes.
    shared: BTreeMap<usize, String>,
}

/// Lo que un bloque repite en sus demás líneas al salir de Insert, y dónde
/// queda el cursor si cambia.
#[derive(Default)]
pub(crate) struct Finish {
    pub edits: Vec<Edit>,
    pub cursor: Option<ByteOffset>,
}

impl Writers {
    /// Antes de escribir nada en `buffer`, tampoco el relleno de `A`.
    pub fn new(buffer: &Buffer, blocks: impl IntoIterator<Item = Pending>) -> Self {
        let mut blocks: Vec<Pending> = blocks.into_iter().collect();
        blocks.sort_by_key(|block| (block.first_line(), block.at()));
        let shared = blocks
            .chunk_by(|a, b| a.first_line() == b.first_line())
            .filter(|together| together.len() > 1)
            .map(|together| {
                let line = together[0].first_line();
                (line, buffer.line_text(line).into_owned())
            })
            .collect();
        Self { blocks, shared }
    }

    /// En cuántas líneas queda lo escrito.
    pub fn line_count(&self) -> usize {
        self.blocks.iter().map(Pending::line_count).sum()
    }

    /// Lo escrito en el primer bloque; ver [`Pending::written`].
    pub fn written(&self, buffer: &Buffer, columns: Columns) -> Option<Range<ByteOffset>> {
        Some(self.blocks.first()?.written(buffer, columns))
    }

    /// `None` si dos cursores se juntaron. Como vim, un bloque no repite nada
    /// si su cursor dejó la primera línea tras `I` o `A`.
    pub fn finish(
        &self,
        buffer: &Buffer,
        cursors: &Selections,
        columns: Columns,
    ) -> Option<Vec<Finish>> {
        if self.blocks.len() != cursors.iter().len() {
            return None;
        }
        let writers: Vec<Writer<'_>> = self
            .blocks
            .iter()
            .zip(cursors)
            .map(|(block, cursor)| Writer::new(buffer, block, cursor.head))
            .collect();
        let finishes = (0..writers.len()).map(|index| {
            self.finish_one(buffer, &writers[..index], &writers[index], columns)
                .unwrap_or_default()
        });
        Some(finishes.collect())
    }

    /// Lo que repite `writer`, con los que escriben antes que él.
    fn finish_one(
        &self,
        buffer: &Buffer,
        before: &[Writer<'_>],
        writer: &Writer<'_>,
        columns: Columns,
    ) -> Option<Finish> {
        let block = writer.block;
        if block.insertion() != Insertion::Change && writer.column.is_none() {
            return None;
        }
        let line = block.first_line();
        // Dónde escribía cada uno de los demás en esta línea, y dónde va.
        let mut others = before
            .iter()
            .rev()
            .take_while(|other| other.block.first_line() == line)
            .filter_map(|other| Some((other.block.at(), other.column?)))
            .peekable();
        let text = buffer.line_text(line);
        let text = match (self.shared.get(&line), writer.column) {
            (Some(original), Some(column)) => {
                let (from, now) = others.peek().copied().unwrap_or_default();
                let before = original.get(..from)?;
                let own = text.get(now..column)?;
                let after = original.get(block.at()..)?;
                Cow::Owned(format!("{before}{own}{after}"))
            }
            _ => text,
        };
        let (edits, corner) = block.finish(buffer, &text, columns)?;
        let cursor = corner.map(|corner| {
            let shifted = others.find(|(at, _)| *at < corner);
            let corner = shifted.map_or(corner, |(at, now)| (corner + now).saturating_sub(at));
            at_byte_column(buffer, line, corner)
        });
        Some(Finish { edits, cursor })
    }
}

/// Un cursor y el bloque en el que escribe.
struct Writer<'a> {
    block: &'a Pending,
    /// El byte del cursor en la primera línea del bloque, si sigue en ella.
    column: Option<usize>,
}

impl<'a> Writer<'a> {
    fn new(buffer: &Buffer, block: &'a Pending, cursor: ByteOffset) -> Self {
        let line = block.first_line();
        let column =
            (buffer.line_of(cursor) == line).then(|| cursor.get() - buffer.line_start(line).get());
        Self { block, column }
    }
}
