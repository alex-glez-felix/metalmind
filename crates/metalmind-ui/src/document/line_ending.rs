//! El salto de línea de un archivo, como el `fileformat` de vim: en el
//! buffer cada línea termina en `\n` y al guardar vuelve el del archivo.

use metalmind_vault::TextEdit;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum LineEnding {
    #[default]
    Lf,
    CrLf,
}

impl LineEnding {
    /// El de `file`. Uno con saltos mezclados es `Lf`, como en vim: sus `\r`
    /// son texto y se guardan donde estaban.
    pub fn of(file: &str) -> Self {
        let breaks = file.matches('\n').count();
        if breaks > 0 && file.matches("\r\n").count() == breaks {
            Self::CrLf
        } else {
            Self::Lf
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }

    pub fn to_buffer(self, file: String) -> String {
        match self {
            Self::Lf => file,
            Self::CrLf => file.replace("\r\n", "\n"),
        }
    }

    pub fn to_file(self, buffer: String) -> String {
        match self {
            Self::Lf => buffer,
            Self::CrLf => buffer.replace('\n', "\r\n"),
        }
    }

    /// `edits`, en orden y sobre `file`, sobre su texto en el buffer.
    pub fn edits_in_buffer(self, file: &str, edits: &[TextEdit]) -> Vec<TextEdit> {
        if self == Self::Lf {
            return edits.to_vec();
        }
        let (mut seen, mut dropped) = (0, 0);
        let mut in_buffer = |at: usize| {
            dropped += file[seen..at].matches("\r\n").count();
            // Entre el `\r` y su `\n`, donde termina una línea sin su salto.
            let inside = splits_break(file, at);
            seen = if inside { at - 1 } else { at };
            at - dropped - usize::from(inside)
        };
        edits
            .iter()
            .map(|edit| {
                let range = in_buffer(edit.range.start)..in_buffer(edit.range.end);
                let own_break = splits_break(file, edit.range.end);
                let text = |text: &str| {
                    let text = text
                        .strip_suffix('\r')
                        .filter(|_| own_break)
                        .unwrap_or(text);
                    text.replace("\r\n", "\n")
                };
                TextEdit {
                    range,
                    old: text(&edit.old),
                    new: text(&edit.new),
                    line: edit.line,
                }
            })
            .collect()
    }
}

fn splits_break(file: &str, at: usize) -> bool {
    file[..at].ends_with('\r') && file[at..].starts_with('\n')
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use rstest::rstest;

    use super::*;

    /// La misma respuesta que `set fileformat?` en nvim 0.12.6.
    #[rstest]
    #[case::todos("a\r\nb\r\n", LineEnding::CrLf)]
    #[case::sin_salto_final("a\r\nb", LineEnding::CrLf)]
    #[case::una_linea_vacia("\r\n", LineEnding::CrLf)]
    #[case::con_un_cr_de_mas("a\r\r\nb\r\n", LineEnding::CrLf)]
    #[case::con_un_cr_suelto("a\rb\r\n", LineEnding::CrLf)]
    #[case::mezclado("a\r\nb\nc\r\n", LineEnding::Lf)]
    #[case::mezclado_desde_la_primera("a\nb\r\n", LineEnding::Lf)]
    #[case::sin_saltos("a\r", LineEnding::Lf)]
    #[case::vacio("", LineEnding::Lf)]
    fn el_tipo_es_el_que_ve_nvim(#[case] file: &str, #[case] expected: LineEnding) {
        assert_eq!(LineEnding::of(file), expected);
        let buffer = expected.to_buffer(file.to_owned());
        assert_eq!(expected.to_file(buffer), file, "ida y vuelta");
    }

    fn edit(file: &str, range: std::ops::Range<usize>, new: &str) -> TextEdit {
        TextEdit {
            old: file[range.clone()].to_owned(),
            range,
            new: new.to_owned(),
            line: 0,
        }
    }

    /// Aplicarlas al buffer y guardar da lo mismo que aplicarlas al archivo.
    #[rstest]
    #[case::dentro_de_cada_linea(&[(0..1, "xy"), (6..7, ""), (9..10, "z")])]
    #[case::una_linea_sin_su_salto(&[(3..8, "x\r")])]
    #[case::varias_lineas(&[(1..8, "x\r\ny\r")])]
    #[case::con_su_salto(&[(3..9, "x\r\ny\r\n"), (9..10, "z")])]
    #[case::inserta_al_inicio_de_una_linea(&[(3..3, "nueva\r\n"), (9..9, "otra\r\n")])]
    #[case::une_dos_lineas(&[(1..3, "")])]
    #[case::toca_dos_veces_el_mismo_salto(&[(0..2, "x\r"), (2..4, "\ny")])]
    #[case::hasta_el_final(&[(9..13, "fin\r\n")])]
    fn las_ediciones_llegan_igual_al_buffer(#[case] edits: &[(std::ops::Range<usize>, &str)]) {
        let file = "a\r\nbñ!\r\nc?\r\n";
        let edits: Vec<TextEdit> = edits
            .iter()
            .map(|(range, new)| edit(file, range.clone(), new))
            .collect();
        let apply = |text: &str, edits: &[TextEdit]| {
            let mut text = text.to_owned();
            for edit in edits.iter().rev() {
                assert_eq!(text[edit.range.clone()], edit.old);
                text.replace_range(edit.range.clone(), &edit.new);
            }
            text
        };
        let ending = LineEnding::CrLf;
        let buffer = apply(
            &ending.to_buffer(file.to_owned()),
            &ending.edits_in_buffer(file, &edits),
        );
        assert_eq!(ending.to_file(buffer), apply(file, &edits));
    }
}
