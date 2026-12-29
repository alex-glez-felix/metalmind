//! Operadores, pegados y undo: lo que lee y escribe registros o recorre el
//! historial.

use metalmind_buffer::{Buffer, PerSelection, Selections};

use super::Vim;
use super::block::put_block;
use crate::Target;
use crate::dot::{Change, Dot, MarkJump, Subject};
use crate::insert::{self, Typed};
use crate::markdown::LazyStyles;
use crate::object::Object;
use crate::operator::{Operand, Outcome};
use crate::register::{Clipboard, Register, RegisterName, Shape, Write};
use crate::search::Query;
use crate::travel::Travel;
use crate::{Indent, InsertAt, Operator, PaneState, PasteSide, VimError, paste};

/// Un operador ya tecleado, con lo que `.` necesita para repetirlo.
pub(super) struct Operation {
    pub operator: Operator,
    pub subject: Subject,
    pub count: Option<usize>,
    pub register: Option<RegisterName>,
}

impl Vim {
    pub(super) fn operate(
        &mut self,
        operator: Operator,
        subject: Subject,
        t: &mut Target<'_>,
    ) -> Result<(), VimError> {
        let object = self.object_of(&subject, t);
        self.operate_on(operator, subject, object, t)
    }

    /// Sobre qué actúa un operador; `None` si no hay `;` o `n` que repetir o
    /// la mark no existe.
    pub(super) fn object_of(&self, subject: &Subject, t: &Target<'_>) -> Option<Object> {
        match *subject {
            Subject::Object(ref object) => Some(object.clone()),
            Subject::RepeatFind { reversed } => self
                .last_find
                .map(|find| Object::Find(find.repeat(reversed))),
            Subject::SearchNext { reversed } => self.search.query().map(|query| {
                Object::Search(Query {
                    backward: query.backward != reversed,
                    ..query
                })
            }),
            Subject::Mark(MarkJump { name, exact }) => {
                let offset = self.mark_offset(name, t)?;
                Some(Object::Mark { offset, exact })
            }
        }
    }

    /// `object` es `subject` ya resuelto; `None` si no se pudo.
    pub(super) fn operate_on(
        &mut self,
        operator: Operator,
        subject: Subject,
        object: Option<Object>,
        t: &mut Target<'_>,
    ) -> Result<(), VimError> {
        let count = self.take_count();
        let register = self.selected.take();
        self.reset();
        let Some(object) = object else {
            self.fail();
            return Ok(());
        };
        let operands = {
            let styles = LazyStyles::new(t.doc.styles_mut());
            t.selections.map_to(|selection| Operand {
                selection: *selection,
                target: object.target(t.buffer, selection, operator, count, t.pane, &styles),
            })
        };
        let operation = Operation {
            operator,
            subject,
            count,
            register,
        };
        self.finish_operator(operation, &operands, t)
    }

    /// Aplica el operador sobre lo ya resuelto, guarda lo copiado o borrado
    /// en los registros y graba el cambio para `.`.
    pub(super) fn finish_operator(
        &mut self,
        operation: Operation,
        operands: &PerSelection<Operand>,
        t: &mut Target<'_>,
    ) -> Result<(), VimError> {
        let Operation {
            operator,
            subject,
            count,
            register,
        } = operation;
        let always_numbered = subject.always_numbered();
        // Como en vim, `".dw` no borra nada: no hay dónde guardar lo borrado.
        if operator.cuts() && register.is_some_and(|name| !name.is_writable()) {
            *t.selections = operator.rejected(t.buffer, operands, t.pane.viewport.columns());
            self.fail();
            return Ok(());
        }
        // Como en vim, `>` y `<` corren tantos niveles como el count en
        // Visual, y uno fuera de él, donde el count es del objeto.
        let levels = match subject {
            Subject::Object(Object::Visual(_)) => count.unwrap_or(1),
            _ => 1,
        };
        let outcome = operator.apply(
            t.buffer,
            operands,
            t.pane.viewport.columns(),
            levels,
            self.indent,
        )?;
        let (applied, written, spans_lines) = match outcome {
            Outcome::Missed(moved) => {
                *t.selections = moved;
                self.fail();
                return Ok(());
            }
            Outcome::Applied {
                selections,
                register,
                spans_lines,
            } => (selections, register, spans_lines),
        };
        *t.selections = applied;
        if let Some(written) = written {
            // Solo `y`, `d` y `c` copian lo que abarcan.
            let write = match operator {
                Operator::Yank => Write::Yank,
                _ => Write::Delete {
                    spans_lines,
                    always_numbered,
                },
            };
            self.registers
                .write(register, written, write, t.clipboard.as_deref_mut());
        }
        let dot = Dot::new(Change::Operate(operator, subject), count, register);
        match operator {
            Operator::Change => self.start_insert(dot, t.buffer.len().get()),
            Operator::Yank => {}
            _ => self.last_change = Some(dot),
        }
        Ok(())
    }

    pub(super) fn paste(&mut self, side: PasteSide, t: &mut Target<'_>) -> Result<(), VimError> {
        let count = self.take_count();
        let register = self.selected.take();
        self.reset();
        if register == Some(RegisterName::LastInsert) {
            return self.reinsert(side, count, t);
        }
        // Como en vim, `.` repite un `p` aunque el registro estuviera vacío.
        self.last_change = Some(Dot::new(Change::Paste(side), count, register));
        let times = count.unwrap_or(1);
        let Some(content) = self.read_register(register, t.clipboard.as_deref_mut()) else {
            self.fail();
            return Ok(());
        };
        match content.shape {
            Shape::Block { width } => {
                put_block(&content, width, side, times, t)?;
            }
            Shape::Chars | Shape::Lines => {
                *t.selections = paste::paste(t.buffer, t.selections, &content, side, times)?;
            }
        }
        Ok(())
    }

    /// `"/` es el último patrón, de una búsqueda o de `:s`.
    pub(super) fn read_register(
        &self,
        name: Option<RegisterName>,
        clipboard: Option<&mut (dyn Clipboard + '_)>,
    ) -> Option<Register> {
        if name != Some(RegisterName::LastSearch) {
            return self.registers.read(name, clipboard);
        }
        let pattern = self.search.pattern.as_ref()?;
        Some(Register::chars(pattern.source()))
    }

    /// `".p` y `".P` vuelven a teclear lo último insertado, como `a` o `i`
    /// seguido del texto y `<Esc>` (`stuff_inserted` de vim): `.` repite
    /// esa pasada por Insert. Si el count pide demasiado, queda una vez.
    fn reinsert(
        &mut self,
        side: PasteSide,
        count: Option<usize>,
        t: &mut Target<'_>,
    ) -> Result<(), VimError> {
        let Some(typed) = self.last_insert.clone() else {
            self.fail();
            return Ok(());
        };
        let at = match side {
            PasteSide::After => InsertAt::After,
            PasteSide::Before => InsertAt::Before,
        };
        // A diferencia de un `a` tecleado, `u` vuelve a donde se tecleó `".p`.
        t.buffer.begin_transaction(t.selections.clone())?;
        *t.selections = insert::insertion_points(t.buffer, t.selections, at);
        let change = Change::Insert { at, list: false };
        self.start_insert(Dot::new(change, None, None), t.buffer.len().get());
        self.retype(&typed, t)?;
        let cursors = t.selections.iter().len();
        let times = count.unwrap_or(1);
        let fits = match &self.insert {
            Some(session) => session.check_repeats(t.buffer, times, cursors, cursors),
            None => Ok(()),
        };
        if fits.is_ok() {
            for _ in 1..times {
                self.retype(&typed, t)?;
            }
        }
        self.finish_insert(t)?;
        fits
    }

    pub(super) fn retype(&mut self, typed: &[Typed], t: &mut Target<'_>) -> Result<(), VimError> {
        for piece in typed {
            self.type_in_insert(piece, t)?;
        }
        Ok(())
    }

    pub(super) fn travel(&mut self, travel: Travel, t: &mut Target<'_>) -> Result<(), VimError> {
        let times = self.count.take().unwrap_or(1);
        self.reset();
        match travel.run(t.buffer, times)? {
            Some(restored) => *t.selections = restored,
            None => self.fail(),
        }
        Ok(())
    }
}

/// Aplica el operador sin grabar nada para `.` ni tocar los registros, y
/// devuelve dónde quedan las selecciones.
pub(super) fn run(
    operator: Operator,
    object: &Object,
    buffer: &mut Buffer,
    selections: &Selections,
    pane: &PaneState,
    indent: Indent,
    styles: &LazyStyles,
) -> Result<Selections, VimError> {
    let operands = selections.map_to(|selection| Operand {
        selection: *selection,
        target: object.target(buffer, selection, operator, None, pane, styles),
    });
    let outcome = operator.apply(buffer, &operands, pane.viewport.columns(), 1, indent)?;
    Ok(match outcome {
        Outcome::Missed(selections) | Outcome::Applied { selections, .. } => selections,
    })
}
