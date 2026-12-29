//! Escribir en varios bloques a la vez con `I`, `A` o `c`: cada cursor mide
//! su primera línea como si los demás no escribieran en ella.

use std::ops::Range;

use metalmind_buffer::{Buffer, ByteOffset, Edit, Selection, Selections};

use super::insert::{Insertion, Pending};
use crate::columns::Columns;
use crate::lines::at_byte_column;

/// Los bloques en los que se escribe, uno por cursor y en su orden.
#[derive(Debug)]
pub(crate) struct Writers(Vec<Pending>);

/// Lo que un bloque repite en sus demás líneas al salir de Insert, y dónde
/// queda el cursor si cambia.
#[derive(Default)]
pub(crate) struct Finish {
    pub edits: Vec<Edit>,
    pub cursor: Option<ByteOffset>,
}

impl Writers {
    /// Los bloques y sus cursores, cada uno donde empieza a escribir.
    pub fn new(
        starts: impl IntoIterator<Item = (ByteOffset, Pending)>,
    ) -> Option<(Selections, Self)> {
        let mut starts: Vec<_> = starts.into_iter().collect();
        starts.sort_by_key(|(at, _)| *at);
        let (cursors, blocks): (Vec<_>, Vec<_>) = starts.into_iter().unzip();
        let cursors = Selections::new(cursors.into_iter().map(Selection::cursor))?;
        Some((cursors, Self(blocks)))
    }

    /// En cuántas líneas queda lo escrito.
    pub fn line_count(&self) -> usize {
        self.0.iter().map(Pending::line_count).sum()
    }

    /// Lo escrito en el primer bloque; ver [`Pending::written`].
    pub fn written(&self, buffer: &Buffer, columns: Columns) -> Option<Range<ByteOffset>> {
        Some(self.0.first()?.written(buffer, columns))
    }

    /// `None` si dos cursores se juntaron. Como vim, un bloque no repite nada
    /// si su cursor dejó la primera línea tras `I` o `A`.
    pub fn finish(
        &self,
        buffer: &Buffer,
        cursors: &Selections,
        columns: Columns,
    ) -> Option<Vec<Finish>> {
        if self.0.len() != cursors.iter().len() {
            return None;
        }
        let writers: Vec<Writer<'_>> = self
            .0
            .iter()
            .zip(cursors)
            .map(|(block, cursor)| Writer::new(buffer, block, cursor.head))
            .collect();
        let finishes = (0..writers.len()).map(|index| {
            finish(buffer, &writers[..index], &writers[index], columns).unwrap_or_default()
        });
        Some(finishes.collect())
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

/// Lo que repite `writer`, con los que escriben antes que él.
fn finish(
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
    let others: Vec<(usize, usize)> = before
        .iter()
        .filter(|other| other.block.first_line() == line)
        .filter_map(|other| Some((other.block.at, other.column?)))
        .collect();
    let text = buffer.line_text(line);
    let text = match writer.column {
        Some(column) => alone(&text, block, others.last().copied(), column)?,
        None => text.into_owned(),
    };
    let (edits, corner) = block.finish(buffer, &text, columns)?;
    let cursor = corner.map(|corner| {
        let shifted = others.iter().rev().find(|(at, _)| *at < corner);
        let corner = shifted.map_or(corner, |(at, now)| (corner + now).saturating_sub(*at));
        at_byte_column(buffer, line, corner)
    });
    Some(Finish { edits, cursor })
}

/// `text`, la primera línea de `block`, con solo lo que escribió el cursor
/// que va en `column`: lo suyo empieza donde va el cursor anterior.
fn alone(
    text: &str,
    block: &Pending,
    previous: Option<(usize, usize)>,
    column: usize,
) -> Option<String> {
    let (from, now) = previous.unwrap_or_default();
    let before = block.line.get(..from)?;
    let own = text.get(now..column)?;
    let after = block.line.get(block.at..)?;
    Some(format!("{before}{own}{after}"))
}
