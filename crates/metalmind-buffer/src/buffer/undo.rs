//! Recorrer el historial: undo, redo, `g-` y `g+`. Cada uno devuelve las
//! selecciones que deja la última transacción recorrida, sobre el texto de
//! ahora, o `None` si no había a dónde ir.

use super::{Buffer, locate, splice};
use crate::history::{Direction, Step};
use crate::{BufferError, Selection, Selections};

impl Buffer {
    /// Vuelve al estado anterior en la rama actual.
    ///
    /// # Errors
    /// [`BufferError::TransactionAlreadyOpen`] si hay una transacción abierta.
    pub fn undo(&mut self) -> Result<Option<Selections>, BufferError> {
        let steps = self.history.undo()?;
        self.travel(&steps)
    }

    /// Rehace la transacción deshecha o visitada más recientemente desde el
    /// estado actual.
    ///
    /// # Errors
    /// [`BufferError::TransactionAlreadyOpen`] si hay una transacción abierta.
    pub fn redo(&mut self) -> Result<Option<Selections>, BufferError> {
        let steps = self.history.redo()?;
        self.travel(&steps)
    }

    /// Retrocede `steps` estados en orden cronológico, aunque estén en otra
    /// rama, como `g-` en vim.
    ///
    /// # Errors
    /// [`BufferError::TransactionAlreadyOpen`] si hay una transacción abierta.
    pub fn earlier(&mut self, steps: usize) -> Result<Option<Selections>, BufferError> {
        let steps = self.history.earlier(steps)?;
        self.travel(&steps)
    }

    /// Avanza `steps` estados en orden cronológico, aunque estén en otra
    /// rama, como `g+` en vim.
    ///
    /// # Errors
    /// [`BufferError::TransactionAlreadyOpen`] si hay una transacción abierta.
    pub fn later(&mut self, steps: usize) -> Result<Option<Selections>, BufferError> {
        let steps = self.history.later(steps)?;
        self.travel(&steps)
    }

    fn travel(&mut self, steps: &[Step]) -> Result<Option<Selections>, BufferError> {
        let Some((last, rest)) = steps.split_last() else {
            return Ok(None);
        };
        for step in rest {
            self.cross(step)?;
        }
        let Some(transaction) = self.history.transaction(last.seq) else {
            return Ok(None);
        };
        let before = transaction.selections_before();
        let (selections, point) = match last.direction {
            Direction::Undo => (before.clone(), None),
            Direction::Redo if transaction.redoes_to_after() => {
                (transaction.selections_after().clone(), None)
            }
            Direction::Redo => {
                let cursor = before.primary().head;
                let moves = transaction.edits_before(cursor);
                let point = moves.then(|| self.point_at(cursor)).transpose()?;
                (Selections::single(Selection::cursor(cursor)), point)
            }
        };
        self.cross(last)?;
        Ok(Some(match point {
            Some(point) => Selections::single(Selection::cursor(self.offset_at_point(point))),
            None => selections,
        }))
    }

    /// Deshace o rehace una transacción. Como en vim, deja las anclas donde
    /// estaban del otro lado.
    fn cross(&mut self, step: &Step) -> Result<(), BufferError> {
        let Some(transaction) = self.history.transaction(step.seq) else {
            return Ok(());
        };
        let anchors_before = self.anchors.clone();
        let edits = transaction.edits();
        match step.direction {
            Direction::Undo => {
                for edit in edits.iter().rev() {
                    let spots = locate(&self.rope, edit.start, edit.inserted.len())?;
                    splice(
                        &mut self.rope,
                        &mut self.anchors,
                        &mut self.marked,
                        &mut self.changes,
                        spots,
                        &edit.deleted,
                        None,
                    )?;
                }
            }
            Direction::Redo => {
                for edit in edits {
                    let spots = locate(&self.rope, edit.start, edit.deleted.len())?;
                    splice(
                        &mut self.rope,
                        &mut self.anchors,
                        &mut self.marked,
                        &mut self.changes,
                        spots,
                        &edit.inserted,
                        None,
                    )?;
                }
            }
        }
        self.version += 1;
        let saved = self.history.swap_anchors(step.seq, anchors_before);
        self.anchors.restore(&saved);
        Ok(())
    }
}
