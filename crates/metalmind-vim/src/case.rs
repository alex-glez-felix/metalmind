//! La mayúscula y la minúscula de un carácter, siempre de uno solo, como en
//! nvim.

use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::sync::LazyLock;

/// Las mayúsculas que `char::to_uppercase` escribe con varios caracteres
/// (`ß` → `SS`) y que sí existen como uno: el que tiene a `c` de minúscula
/// (`ẞ`). Todas están en el plano básico; recorrer el resto sería diez veces
/// más lento.
static CAPITALS: LazyLock<HashMap<char, char>> = LazyLock::new(|| capitals('\0'..='\u{FFFF}'));

fn capitals(among: RangeInclusive<char>) -> HashMap<char, char> {
    among
        .filter_map(|capital| Some((single(capital.to_lowercase())?, capital)))
        .filter(|&(small, capital)| small != capital && single(small.to_uppercase()).is_none())
        .collect()
}

pub(crate) fn upper(c: char) -> char {
    single(c.to_uppercase())
        .or_else(|| CAPITALS.get(&c).copied())
        .unwrap_or(c)
}

/// Como `gu` de nvim, deja igual lo que tiene mayúscula, también `ǅ`.
pub(crate) fn lower(c: char) -> char {
    if upper(c) != c {
        return c;
    }
    // Solo `İ` da más de uno: la `i` y su punto suelto.
    c.to_lowercase().next().unwrap_or(c)
}

pub(crate) fn toggled(c: char) -> char {
    let capital = upper(c);
    if capital == c { lower(c) } else { capital }
}

fn single(mut chars: impl Iterator<Item = char>) -> Option<char> {
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_faltan_mayusculas_fuera_del_plano_basico() {
        assert_eq!(*CAPITALS, capitals('\0'..=char::MAX));
    }
}
