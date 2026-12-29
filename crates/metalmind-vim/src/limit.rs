//! Hasta dónde multiplica un count: uno enorme no agota la memoria ni deja
//! al editor sin responder.

use crate::VimError;

/// El mayor count que se puede teclear, como en vim.
pub(crate) const MAX_COUNT: usize = 99_999_999;

/// Lo que puede crecer el texto con una tecla. Vim da `E1240` a los 2 GB,
/// cuando la memoria ya se pudo acabar.
pub(crate) const MAX_GROWTH: usize = 1 << 22;

/// Pasos de lo que se repite uno por uno y no se puede interrumpir: las
/// teclas de una macro o lo tecleado en Insert.
pub(crate) const MAX_STEPS: usize = 1 << 20;

/// Líneas que puede volver a leer lo que se repite en una lista: cada ítem
/// nuevo relee la lista entera, que para `metalmind-syntax` es un solo bloque.
const MAX_LINES_READ: usize = 1 << 22;

/// Si `times` veces `bytes` cabe en [`MAX_GROWTH`]. Una vez siempre cabe: es
/// texto que ya estaba en memoria.
pub(crate) fn check_growth(bytes: usize, times: usize) -> Result<(), VimError> {
    check(bytes, times, MAX_GROWTH)
}

pub(crate) fn check_steps(steps: usize, times: usize) -> Result<(), VimError> {
    check(steps, times, MAX_STEPS)
}

/// Si caben `items` ítems de lista más en cada uno de `cursors` cursores de
/// una nota de `lines` líneas.
pub(crate) fn check_list_items(items: usize, cursors: usize, lines: usize) -> Result<(), VimError> {
    let lines_on_average = lines.saturating_add(items.saturating_mul(cursors) / 2);
    check(lines_on_average, items, MAX_LINES_READ)
}

/// Lo que va creciendo el texto con un count, línea por línea.
pub(crate) struct Growth {
    /// Lo que queda; `None` si se hace una sola vez, que siempre cabe.
    left: Option<usize>,
}

impl Growth {
    pub fn repeating(times: usize) -> Self {
        Self {
            left: (times > 1).then_some(MAX_GROWTH),
        }
    }

    pub fn add(&mut self, bytes: usize) -> Result<(), VimError> {
        if let Some(left) = &mut self.left {
            *left = left.checked_sub(bytes).ok_or(VimError::TextTooLong)?;
        }
        Ok(())
    }
}

fn check(size: usize, times: usize, max: usize) -> Result<(), VimError> {
    if times > 1 && size.saturating_mul(times) > max {
        Err(VimError::TextTooLong)
    } else {
        Ok(())
    }
}
