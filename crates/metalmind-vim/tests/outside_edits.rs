#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "en tests, un unwrap que falla es un test que falla"
)]

//! Ediciones que llegan de fuera del motor ([`Vim::apply_edits`]), como
//! renombrar un tag en un buffer sin guardar. No van contra el oráculo:
//! nvim no tiene una edición que no salga de una tecla.

#[allow(
    dead_code,
    reason = "cada binario de test usa solo una parte del soporte compartido"
)]
mod support;

use metalmind_buffer::{ByteOffset, Edit, Point};
use metalmind_vim::Vim;
use pretty_assertions::assert_eq;
use support::Editor;

fn replace(start: usize, end: usize, text: &str) -> Edit {
    Edit {
        range: ByteOffset::new(start)..ByteOffset::new(end),
        text: text.to_owned(),
    }
}

/// `#rust` → `#lang` en dos sitios: el cursor sigue a su texto y `u` las
/// deshace juntas, con el cursor donde estaba.
#[test]
fn son_un_solo_paso_de_undo_y_el_cursor_sigue_al_texto() {
    let mut editor = Editor::new("#rust y\nmás |#rust\n");
    let edits = vec![replace(0, 5, "#lenguaje"), replace(13, 18, "#lenguaje")];
    editor.run(|vim, t| vim.apply_edits(edits, t)).unwrap();
    assert_eq!(editor.cursors(), "#lenguaje y\nmás |#lenguaje\n");
    editor.keys("u");
    assert_eq!(editor.cursors(), "#rust y\nmás |#rust\n");
    editor.keys("<C-r>");
    assert_eq!(editor.cursors(), "#lenguaje y\nmás |#lenguaje\n");
}

/// Rehacer un renglón insertado arriba deja el cursor en su texto, y la tecla
/// siguiente actúa ahí: antes quedaba a mitad de la `é`.
#[test]
fn rehacer_deja_el_cursor_en_su_texto() {
    let mut editor = Editor::new("L1ñ é\n|L2");
    editor.keys("Az<Esc>");
    editor
        .run(|vim, t| vim.apply_edits(vec![replace(0, 0, "V15\n")], t))
        .unwrap();
    editor.keys("u");
    assert_eq!(editor.cursors(), "L1ñ é\nL2|z");
    editor.keys("<C-r>");
    assert_eq!(editor.cursors(), "V15\nL1ñ é\nL2|z");
    editor.keys("1Gdd");
    assert_eq!(editor.cursors(), "L1|ñ é\nL2z");
}

/// Con el cursor dentro de lo reemplazado, rehacer lo deja donde lo dejó
/// aplicar, como a los otros paneles.
#[test]
fn rehacer_deja_el_cursor_donde_lo_dejo_aplicar() {
    let mut editor = Editor::new("a #ru|st b");
    editor
        .run(|vim, t| vim.apply_edits(vec![replace(2, 7, "#lenguaje")], t))
        .unwrap();
    assert_eq!(editor.cursors(), "a |#lenguaje b");
    editor.keys("u");
    assert_eq!(editor.cursors(), "a #ru|st b");
    editor.keys("<C-r>");
    assert_eq!(editor.cursors(), "a |#lenguaje b");
}

/// No es un cambio para `.`: repite lo último que se tecleó.
#[test]
fn punto_repite_lo_tecleado_no_lo_aplicado() {
    let mut editor = Editor::new("|abc #a\n");
    editor.keys("x");
    editor
        .run(|vim, t| vim.apply_edits(vec![replace(3, 5, "#b")], t))
        .unwrap();
    editor.keys(".");
    assert_eq!(editor.cursors(), "|c #b\n");
}

/// Lo pendiente se cancela, como al pegar: la `d` no se come lo siguiente.
#[test]
fn cancela_el_operador_pendiente() {
    let mut editor = Editor::new("|ab #a\n");
    editor.keys("d");
    editor
        .run(|vim, t| vim.apply_edits(vec![replace(3, 5, "#b")], t))
        .unwrap();
    editor.keys("l");
    assert_eq!(editor.cursors(), "a|b #b\n");
}

/// Las marks `A`–`Z` siguen al texto, como tras cualquier edición.
#[test]
fn mueve_las_marks_de_archivo() {
    let mut editor = Editor::new("#a\n|b\n");
    editor.keys("mAgg");
    editor
        .run(|vim, t| vim.apply_edits(vec![replace(0, 2, "#a\nnueva")], t))
        .unwrap();
    editor.keys("'A");
    assert_eq!(editor.cursors(), "#a\nnueva\n|b\n");
}

/// Con un Insert abierto no se aplica nada: el Insert ya tiene su
/// transacción, que se rompería.
#[test]
fn con_un_insert_abierto_no_aplica_nada() {
    let mut editor = Editor::new("|#a\n");
    editor.keys("ix");
    let result = editor.run(|vim, t| vim.apply_edits(vec![replace(1, 3, "#b")], t));
    assert!(result.is_err());
    editor.keys("<Esc>");
    assert_eq!(editor.text(), "x#a\n");
}

/// Una edición fuera del buffer no aplica ninguna y no deja nada a medias.
#[test]
fn una_edicion_invalida_no_aplica_ninguna() {
    let mut editor = Editor::new("|#a\n");
    let edits = vec![replace(0, 2, "#b"), replace(40, 41, "x")];
    assert!(editor.run(|vim, t| vim.apply_edits(edits, t)).is_err());
    assert_eq!(editor.text(), "#a\n");
    editor.keys("x");
    editor.keys("u");
    assert_eq!(editor.text(), "#a\n");
}

/// El modo no cambia: un Visual sigue con su selección, que sigue al texto.
#[test]
fn un_visual_sigue_con_su_seleccion() {
    let mut editor = Editor::new("#a |uno dos\n");
    editor.keys("vl");
    editor
        .run(|vim, t| vim.apply_edits(vec![replace(0, 2, "#abc")], t))
        .unwrap();
    assert_eq!(
        editor.vim.mode(),
        metalmind_vim::Mode::Visual(metalmind_vim::VisualKind::Char)
    );
    editor.keys("d");
    assert_eq!(editor.text(), "#abc o dos\n");
}

/// Quien aloja el motor saca los reemplazos solo con `Vim::settle`, que antes
/// los sigue: una edición que no pasó por el motor no se pierde para la
/// jumplist ni para las marks `A`–`Z`, ni se sigue dos veces.
#[test]
fn settle_sigue_lo_editado_por_fuera_antes_de_devolverlo() {
    let mut editor = Editor::new("uno\ndos\n|tres");
    editor.keys("mAgg");
    let tres = Point::new(2, 0);
    assert_eq!(editor.pane.jumps.entries()[0].point, tres, "el gg");

    let selections = editor.selections.clone();
    editor.buffer.begin_transaction(selections.clone()).unwrap();
    editor
        .buffer
        .apply(vec![replace(0, 0, "pegado\n")])
        .unwrap();
    editor.buffer.commit_transaction(selections).unwrap();

    let splices = editor.run(Vim::settle);
    assert_eq!(splices.len(), 1);
    let again = editor.run(Vim::settle);
    assert_eq!(again, [], "ya los sacó");

    let moved = Point::new(3, 0);
    assert_eq!(editor.pane.jumps.entries()[0].point, moved);
    let (doc, buffer) = (&editor.doc, &editor.buffer);
    let marks: Vec<_> = editor
        .vim
        .file_marks(|_| Some((doc, buffer)))
        .map(|(name, jump)| (name, jump.point))
        .collect();
    assert_eq!(marks, [('A', moved)]);
}
