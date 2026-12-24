//! Arma una línea ya medida: sus filas con su texto y sus fórmulas, en su
//! lugar.

use std::ops::Range;

use gpui_kit::{Bounds, Pixels, SharedString, point, px, size};
use metalmind_syntax::{
    Advances, DisplayLine, MathPlace, MathSpot, Replacement, Show, wide_graphemes,
};

use super::shaped_slicer::ShapedSlicer;
use super::{Line, MathFrame, Measured, RowBox};
use crate::editor::layout::{FormulaError, LaidLine, LaidRow, Piece};
use crate::math::{FormulaBox, Geometry, ImageKey, MathError, half};

/// Arma una línea de arriba abajo y cada fila de izquierda a derecha.
pub(super) struct Builder<'l, 'm> {
    pub(super) line: &'l Line<'l>,
    pub(super) math: &'l MathFrame<'m>,
    pub(super) laid: LaidLine,
    /// Las imágenes que esperan sus fórmulas, por índice en `laid.formulas`.
    pub(super) keys: Vec<(usize, ImageKey)>,
    /// La letra de la línea, para su línea base.
    pub(super) baseline: Geometry,
}

impl Builder<'_, '_> {
    /// La fila `row` con lo de `display` que cae en ella: el texto recortado
    /// a sus bytes y las fórmulas que empiezan ahí.
    pub(super) fn row(
        &mut self,
        row: &RowBox,
        display: &DisplayLine,
        measured: &[Measured<'_>],
        slicer: &mut ShapedSlicer<'_>,
        advances: Option<&Advances>,
    ) {
        let mut laid = LaidRow {
            source: row.source.clone(),
            top: row.top,
            height: row.height,
            pieces: Vec::new(),
        };
        let mut x = px(0.);
        let (start, end) = (row.source.start, row.source.end);
        for segment in display.segments() {
            let source = &segment.source;
            match segment.show {
                Show::Hidden => {}
                Show::Text => {
                    let range = source.start.max(start)..source.end.min(end);
                    if !range.is_empty() || (range.start == start && start == end) {
                        let cut = Cut {
                            text: self.line.text,
                            advances,
                        };
                        x = cut.text(&mut laid, range, x, slicer);
                    }
                }
                Show::Replaced(Replacement::Formula(index)) => {
                    if let Some((spot, Ok(formula))) = measured
                        .get(index)
                        .filter(|_| row.source.contains(&source.start))
                    {
                        x = self.formula(&mut laid, index, spot, *formula, source.clone(), x);
                    } else if let Some(piece) = self.continued(source, start) {
                        x = piece.x + piece.width;
                        laid.pieces.push(piece);
                    }
                }
            }
        }
        self.laid.rows.push(laid);
    }

    /// El trozo de una fila que empieza en el byte `start` dentro de una
    /// fórmula partida, igual al de la fila de arriba: toda la imagen es la
    /// misma fórmula para el ratón y los resaltados.
    fn continued(&self, source: &Range<usize>, start: usize) -> Option<Piece> {
        let above = self.laid.rows.last()?;
        let piece = above.pieces.iter().find(|piece| piece.source == *source);
        piece.filter(|_| source.contains(&start)).cloned()
    }

    /// La fórmula `index` en lugar de su fuente: alineada con el texto de su
    /// fila o, si es un bloque solo en su línea, centrada. La que es la línea
    /// entera empieza en la primera fila y, si hay más, va sobre todas.
    fn formula(
        &mut self,
        row: &mut LaidRow,
        index: usize,
        spot: &MathSpot,
        formula: FormulaBox,
        source: Range<usize>,
        x: Pixels,
    ) -> Pixels {
        let width = px(formula.width);
        let alone = spot.place == MathPlace::Alone;
        let split = self.line.measured.splits(index);
        let height = f32::from(if split {
            self.line.rows_height()
        } else {
            row.height
        });
        let left = if alone {
            centered(self.line.width, width)
        } else {
            x
        };
        let top = if alone || split {
            self.math.geometry.top(formula, MathPlace::Alone, height)
        } else {
            self.baseline.baseline(height) - formula.height
        };
        row.pieces.push(Piece {
            source,
            x: left,
            width,
            text: None,
        });
        self.place(spot, formula, left, row.top + px(top));
        left + width
    }

    /// La fórmula de un bloque, centrada debajo de las filas del texto.
    pub(super) fn below(&mut self, spot: &MathSpot, formula: FormulaBox) {
        let rows = self.line.rows_height();
        let space = f32::from(self.laid.height - rows);
        let top = rows + px(self.math.geometry.top(formula, spot.place, space));
        let left = centered(self.line.width, px(formula.width));
        self.place(spot, formula, left, top);
    }

    fn place(&mut self, spot: &MathSpot, formula: FormulaBox, left: Pixels, top: Pixels) {
        let key = ImageKey::new(&spot.latex, spot.display, self.math.look);
        self.keys.push((self.laid.formulas.len(), key));
        let padding = px(self.math.look.padding);
        let placed = self.line.place_formula(formula, left, top, padding);
        self.laid.formulas.push(placed);
    }

    /// Lo que ocupa en cada fila la fuente de una fórmula que no compone:
    /// el ratón muestra su mensaje en cualquiera de ellas.
    pub(super) fn error(&mut self, spot: &MathSpot, error: &MathError) {
        let message: SharedString = error.to_string().into();
        let range = &spot.range;
        let touched = self
            .laid
            .rows
            .iter()
            .filter(|row| row.source.start < range.end && range.start < row.source.end);
        let errors: Vec<FormulaError> = touched
            .map(|row| {
                let origin = self.laid.row_origin(row);
                let left = row.x_for_index(range.start.max(row.source.start));
                let right = if range.end <= row.source.end {
                    row.x_for_index(range.end)
                } else {
                    row.width()
                };
                FormulaError {
                    bounds: Bounds::new(
                        point(origin.x + left, origin.y),
                        size(right - left, row.height),
                    ),
                    message: message.clone(),
                }
            })
            .collect();
        self.laid.errors.extend(errors);
    }
}

/// Cómo se corta el texto de una línea en trozos: cada carácter ancho va
/// en el suyo, en las dos celdas que le dan sus `advances`. Una línea sin
/// anchos no los trae.
struct Cut<'a> {
    text: &'a str,
    advances: Option<&'a Advances>,
}

impl Cut<'_> {
    /// El texto de `range` en la fila, desde `x`; devuelve dónde termina.
    fn text(
        &self,
        row: &mut LaidRow,
        range: Range<usize>,
        mut x: Pixels,
        slicer: &mut ShapedSlicer<'_>,
    ) -> Pixels {
        for piece in self.pieces(range) {
            let shaped = match slicer.take(piece.clone()) {
                Ok(shaped) => shaped,
                Err(error) => {
                    log::error!("{error}");
                    return x;
                }
            };
            let width = self.advances.map_or(shaped.width(), |advances| {
                px(advances.x(piece.end) - advances.x(piece.start))
            });
            row.pieces.push(Piece {
                source: piece,
                x,
                width,
                text: Some(shaped),
            });
            x += width;
        }
        x
    }

    /// `range` partido antes y después de cada carácter ancho; vacío, un
    /// solo trozo vacío.
    fn pieces(&self, range: Range<usize>) -> Vec<Range<usize>> {
        if self.advances.is_none() {
            return vec![range];
        }
        let offset = range.start;
        let mut pieces = Vec::new();
        let mut at = range.start;
        let wide = self
            .text
            .get(range.clone())
            .into_iter()
            .flat_map(wide_graphemes)
            .map(|wide| wide.start + offset..wide.end + offset);
        for wide in wide {
            if at < wide.start {
                pieces.push(at..wide.start);
            }
            at = wide.end;
            pieces.push(wide);
        }
        if at < range.end || pieces.is_empty() {
            pieces.push(at..range.end);
        }
        pieces
    }
}

/// Centrada en `area`; si no cabe, desde el borde izquierdo, como el texto
/// que pasa del borde.
fn centered(area: Pixels, width: Pixels) -> Pixels {
    px(half(f32::from(area - width))).max(px(0.))
}

/// La letra de un heading es más grande: su línea base baja con ella.
pub(super) fn scaled(geometry: Geometry, factor: f32) -> Geometry {
    Geometry {
        ascent: geometry.ascent * factor,
        descent: geometry.descent * factor,
        ..geometry
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::px;
    use pretty_assertions::assert_eq;

    use super::centered;

    #[test]
    fn una_formula_mas_ancha_que_el_area_empieza_en_el_borde() {
        assert_eq!(centered(px(100.), px(40.)), px(30.));
        assert_eq!(centered(px(100.), px(300.)), px(0.));
    }
}
