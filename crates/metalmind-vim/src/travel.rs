use metalmind_buffer::{Buffer, BufferError, Selection, Selections};

use crate::lines::clamp_normal;

/// Cómo se mueve el cursor por el historial: `u`, `ctrl-r`, `g-`, `g+`.
#[derive(Clone, Copy)]
pub(crate) enum Travel {
    Undo,
    Redo,
    Earlier,
    Later,
}

impl Travel {
    /// Deja el cursor donde diga el historial, sin pasar del último carácter
    /// de la línea; `None` si no había historial que recorrer.
    pub(crate) fn run(
        self,
        buffer: &mut Buffer,
        times: usize,
    ) -> Result<Option<Selections>, BufferError> {
        let restored = match self {
            Self::Undo => repeat(buffer, times, Buffer::undo)?,
            Self::Redo => repeat(buffer, times, Buffer::redo)?,
            Self::Earlier => buffer.earlier(times)?,
            Self::Later => buffer.later(times)?,
        };
        Ok(restored.map(|restored| {
            restored.map(|selection| Selection::cursor(clamp_normal(buffer, selection.head)))
        }))
    }
}

/// Da `times` pasos con `step` mientras haya historial; devuelve lo que dejó
/// el último.
fn repeat(
    buffer: &mut Buffer,
    times: usize,
    step: fn(&mut Buffer) -> Result<Option<Selections>, BufferError>,
) -> Result<Option<Selections>, BufferError> {
    let mut restored = None;
    for _ in 0..times {
        let Some(selections) = step(buffer)? else {
            break;
        };
        restored = Some(selections);
    }
    Ok(restored)
}
