//! Qué se ve de una línea: su fuente tal cual o, compuesta, con lo que
//! reemplaza a cada tramo. Solo hay rangos de la fuente: quien pinta le da
//! forma a la línea entera una vez y la corta en estos tramos.

use std::ops::Range;

use super::rows::splits;
use super::{LineStyle, ScreenLine};

/// Una línea en tramos seguidos, que cubren su fuente entera.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayLine {
    segments: Vec<Segment>,
}

/// Un tramo de la fuente y qué se ve en su lugar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub source: Range<usize>,
    pub show: Show,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    Text,
    /// No se pinta ni ocupa ancho.
    Hidden,
    Replaced(Replacement),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Replacement {
    /// El índice en [`LineStyle::math`].
    Formula(usize),
}

impl DisplayLine {
    /// La línea de `len` bytes en fuente: un solo tramo de texto.
    #[must_use]
    pub fn source(len: usize) -> Self {
        Self::whole(len, Show::Text)
    }

    /// La línea compuesta en un área de `width`, partida como `screen` (sin
    /// él, en una sola fila). `formula_width` da lo que mide la imagen de
    /// cada fórmula de `style`, o `None` si no compone y se ve su fuente.
    #[must_use]
    pub fn composed(
        len: usize,
        style: &LineStyle,
        screen: Option<&ScreenLine>,
        width: f32,
        formula_width: impl Fn(usize) -> Option<f32>,
    ) -> Self {
        let rows = screen.map_or(1, ScreenLine::rows);
        let row_of = |byte| screen.map_or(0, |screen| screen.row_of(byte));
        let mut segments = Vec::new();
        let mut at = 0;
        for (index, spot) in style.math.iter().enumerate() {
            if spot.below() {
                continue;
            }
            let Some(formula) = formula_width(index) else {
                continue;
            };
            // Partida entre texto dejaría huecos: se ve su fuente.
            let fits = spot.fills_line() && formula <= width;
            if !fits && splits(spot, rows, row_of) {
                continue;
            }
            let show = Show::Replaced(Replacement::Formula(index));
            if spot.fills_line() {
                return Self::whole(len, show);
            }
            push_text(&mut segments, at..spot.range.start);
            segments.push(Segment {
                source: spot.range.clone(),
                show,
            });
            at = spot.range.end;
        }
        if segments.is_empty() {
            return Self::source(len);
        }
        push_text(&mut segments, at..len);
        Self { segments }
    }

    #[must_use]
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    fn whole(len: usize, show: Show) -> Self {
        Self {
            segments: vec![Segment {
                source: 0..len,
                show,
            }],
        }
    }
}

fn push_text(segments: &mut Vec<Segment>, source: Range<usize>) {
    if !source.is_empty() {
        segments.push(Segment {
            source,
            show: Show::Text,
        });
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;
    use crate::{Advances, Lines as _, Styles, TextLines};

    /// Lo que mide la imagen de cada fórmula de estas pruebas.
    const FORMULA: f32 = 50.0;

    /// La línea `line` de `text` compuesta en un área de `width`, con una
    /// fila nueva en cada byte de `breaks`: lo reemplazado va entre `⟦ ⟧`.
    /// Las fórmulas con `\bad` no componen.
    fn render(text: &str, line: usize, breaks: &[usize], width: f32) -> String {
        let lines = TextLines::new(text);
        let mut styles = Styles::new(lines.line_count());
        styles.ensure(usize::MAX, &lines);
        let source = lines.line(line);
        let style = styles.line(line).unwrap();
        let advances = Advances::monospace(&source, 1.0);
        let screen = ScreenLine::with_breaks(advances, breaks.iter().copied());
        let formula_width =
            |index: usize| (!style.math[index].latex.contains(r"\bad")).then_some(FORMULA);
        DisplayLine::composed(source.len(), style, Some(&screen), width, formula_width)
            .segments()
            .iter()
            .map(|segment| {
                let text = &source[segment.source.clone()];
                match segment.show {
                    Show::Text => text.to_owned(),
                    Show::Hidden => String::new(),
                    Show::Replaced(Replacement::Formula(_)) => format!("⟦{text}⟧"),
                }
            })
            .collect()
    }

    #[rstest::rstest]
    #[case::cada_formula_su_tramo("a $x$ b $y$", "a ⟦$x$⟧ b ⟦$y$⟧")]
    #[case::formula_sola("$x$", "⟦$x$⟧")]
    #[case::bloque_entre_texto("texto $$x$$ más", "texto ⟦$$x$$⟧ más")]
    #[case::bloque_solo_con_sangria("  $$x$$ ", "⟦  $$x$$ ⟧")]
    #[case::sola_con_sangria("  $x$ ", "⟦  $x$ ⟧")]
    #[case::una_no_compone(r"a $\bad$ b $y$", r"a $\bad$ b ⟦$y$⟧")]
    #[case::sola_y_no_compone(r"$$\bad$$", r"$$\bad$$")]
    #[case::vacia("", "")]
    #[case::enfasis_y_heading("# **a** *b* ~~c~~ ==d==", "# **a** *b* ~~c~~ ==d==")]
    #[case::links("[[a|b]] [c](d.md) ![[e]]", "[[a|b]] [c](d.md) ![[e]]")]
    #[case::lista("- [ ] a", "- [ ] a")]
    fn en_una_fila(#[case] text: &str, #[case] expected: &str) {
        assert_eq!(render(text, 0, &[], 100.0), expected);
    }

    #[test]
    fn el_cierre_de_un_bloque_queda_como_texto() {
        assert_eq!(render("$$\nx\n$$ y $z$", 2, &[], 100.0), "$$ y ⟦$z$⟧");
    }

    #[rstest::rstest]
    #[case::entre_texto_se_ve_su_fuente("a $xyz$ b $y$", &[4], 100.0, "a $xyz$ b ⟦$y$⟧")]
    #[case::partida_la_linea_y_no_la_formula("a $x$ b", &[2], 100.0, "a ⟦$x$⟧ b")]
    #[case::sola_y_cabe("$$xyz$$", &[4], 100.0, "⟦$$xyz$$⟧")]
    #[case::sola_y_mas_ancha_que_el_area("$$xyz$$", &[4], 40.0, "$$xyz$$")]
    #[case::sola_en_una_fila_no_se_mide("$$xyz$$", &[], 40.0, "⟦$$xyz$$⟧")]
    fn en_varias_filas(
        #[case] text: &str,
        #[case] breaks: &[usize],
        #[case] width: f32,
        #[case] expected: &str,
    ) {
        assert_eq!(render(text, 0, breaks, width), expected);
    }

    #[test]
    fn en_fuente_es_un_solo_tramo() {
        let expected = [Segment {
            source: 0..7,
            show: Show::Text,
        }];
        assert_eq!(DisplayLine::source(7).segments(), expected);
    }
}
