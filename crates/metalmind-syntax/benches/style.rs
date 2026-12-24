//! El estilo de las líneas para el editor: calcularlo de cero (abrir una
//! nota e ir al final) y lo que cuesta una tecla. Objetivos en
//! `docs/performance.md`. Correr con `cargo bench -p metalmind-syntax --bench style`.

use divan::Bencher;
use metalmind_syntax::{Advances, DisplayLine, Lines, ScreenLine, Styles};

#[path = "../tests/support/styled.rs"]
mod styled;

use styled::{NoteLines, StyledNote, WINDOW};

fn main() {
    divan::main();
}

#[divan::bench(args = [5_000, 50_000])]
fn estilo_de_cero(bencher: Bencher, lines: usize) {
    let note = NoteLines::new(&metalmind_perf::note(lines));
    bencher.bench(|| {
        let mut styles = Styles::new(note.line_count());
        styles.ensure(usize::MAX, &note);
        styles
    });
}

#[divan::bench(args = [5_000, 50_000])]
fn tecla_en_un_parrafo(bencher: Bencher, lines: usize) {
    let note = StyledNote::new(&metalmind_perf::note(lines));
    bencher
        .with_inputs(|| note.clone())
        .bench_local_refs(StyledNote::type_in_the_middle);
}

#[divan::bench(args = [5_000, 50_000])]
fn abrir_una_cerca_arriba(bencher: Bencher, lines: usize) {
    let note = StyledNote::new(&metalmind_perf::note(lines));
    bencher
        .with_inputs(|| note.clone())
        .bench_local_refs(StyledNote::open_a_fence_at_the_top);
}

/// El estilo de una nota con 200 fórmulas, de cero: lo que se paga al
/// abrirla.
#[divan::bench]
fn estilo_de_200_formulas(bencher: Bencher) {
    let note = NoteLines::new(&metalmind_perf::math_note(200));
    bencher.bench(|| {
        let mut styles = Styles::new(note.line_count());
        styles.ensure(usize::MAX, &note);
        styles
    });
}

/// Un párrafo de 5 k líneas sin ninguna en blanco: una tecla repinta todo
/// el párrafo, porque el código inline de una línea puede cerrar en otra.
#[divan::bench]
fn tecla_en_un_parrafo_de_5k(bencher: Bencher) {
    let note = StyledNote::new(&long_paragraph(5_000));
    bencher
        .with_inputs(|| note.clone())
        .bench_local_refs(StyledNote::type_in_the_middle);
}

/// Lo que mide una fila en columnas.
const COLUMNS: f32 = 80.0;

/// Decidir qué se ve de cada línea de una ventana densa en marcado: lo que
/// suma el live preview en cada frame.
#[divan::bench]
fn componer_una_ventana_densa(bencher: Bencher) {
    let note = StyledNote::new(&metalmind_perf::markup_note(WINDOW));
    let screens: Vec<ScreenLine> = (0..WINDOW)
        .map(|index| {
            let text = note.lines.line(index);
            let advances = Advances::monospace(&text, 1.0);
            ScreenLine::new(&text, advances, note.styles.line(index), Some(COLUMNS))
        })
        .collect();
    bencher.bench(|| {
        let composed = screens.iter().enumerate().filter_map(|(index, screen)| {
            let style = note.styles.line(index)?;
            let len = screen.len();
            Some(DisplayLine::composed(
                len,
                style,
                Some(screen),
                COLUMNS,
                |_| None,
            ))
        });
        composed.collect::<Vec<_>>()
    });
}

fn long_paragraph(lines: usize) -> String {
    (0..lines)
        .map(|i| format!("línea {i} con **negrita** y [[link-{i}]] #tag"))
        .collect::<Vec<_>>()
        .join("\n")
}
