#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "en tests, un unwrap que falla es un test que falla"
)]

//! Un count enorme no agota la memoria ni deja al motor sin responder. nvim
//! sí intenta casi todos estos: su tope son 2 GB.

#[allow(
    dead_code,
    reason = "cada binario de test usa solo una parte del soporte compartido"
)]
mod support;

use metalmind_syntax::Rows;
use metalmind_vim::{CommandError, DocState, KeyOutcome};
use pretty_assertions::assert_eq;
use rstest::rstest;

const TOO_LONG: KeyOutcome = KeyOutcome::InvalidCommand(CommandError::TextTooLong);

/// Lo que no cabe no edita nada y sale a Normal.
#[rstest]
#[case::p("|ab", "yl", "99999999p", "|ab")]
#[case::p_por_lineas("|ab", "yy", "99999999P", "|ab")]
#[case::p_de_una_linea_vacia("|\nab", "yy", "99999999p", "|\nab")]
#[case::p_de_un_bloque("|ab\ncd", "<C-v>jy", "99999999p", "|ab\ncd")]
#[case::count_por_count("|ab", "yl9999", "\"a9999\"\"p", "|ab")]
#[case::p_en_visual("a|bcd", "ylvl", "99999999p", "a|bcd")]
#[case::p_por_lineas_en_visual("ab\n|cd", "yyV", "99999999p", "ab\n|cd")]
#[case::p_de_un_bloque_en_visual("|ab\ncd", "<C-v>jyvl", "99999999p", "|ab\ncd")]
#[case::p_sobre_un_bloque("|ab\ncd", "yl<C-v>j", "99999999p", "|ab\ncd")]
#[case::p_de_un_bloque_sobre_otro("|ab\ncd", "<C-v>jy<C-v>j", "99999999p", "|ab\ncd")]
#[case::sangria("a|b\ncd", "Vj", "99999999>", "a|b\ncd")]
#[case::sangria_de_un_bloque("a|b\ncd", "<C-v>j", "99999999>", "a|b\ncd")]
#[case::p_de_caracteres_en_v("|ab", "ylV", "4194304p", "|ab")]
#[case::p_de_un_registro_vacio_en_v("|ab", "qaqV", "\"a99999999p", "|ab")]
#[case::punto("|ab", "ylp", "99999999.", "a|ab")]
#[case::digitos_de_mas("|ab", "yl", "99999999999999999999999999p", "|ab")]
fn a_count_that_does_not_fit_edits_nothing(
    #[case] before: &str,
    #[case] setup: &str,
    #[case] keys: &str,
    #[case] after: &str,
) {
    let mut editor = support::Editor::new(before);
    editor.keys(setup);
    assert_eq!(editor.keys(keys), Some(TOO_LONG));
    assert_eq!(editor.cursors(), after);
    assert_eq!(support::mode_name(editor.vim.mode()), "n");
    assert!(!editor.buffer.has_open_transaction());
}

/// Al salir de Insert, lo tecleado queda una sola vez.
#[rstest]
#[case::insert("|ab", "99999999ixy<Esc>", "x|yab")]
#[case::linea_nueva("|ab", "99999999ox<Esc>", "ab\n|x")]
#[case::item_de_lista("- |ab", "99999999ox<Esc>", "- ab\n- |x")]
#[case::bloque("|ab\ncd", "<C-v>j99999999Ix<Esc>", "|xab\nxcd")]
#[case::lo_ultimo_insertado("|ab", "ix<Esc>99999999\".p", "x|xab")]
#[case::pegado("|ab", "99999999i<PasteStart>xy<PasteEnd><Esc>", "x|yab")]
fn an_insert_count_that_does_not_fit_types_once(
    #[case] before: &str,
    #[case] keys: &str,
    #[case] after: &str,
) {
    let mut editor = support::Editor::new(before);
    assert_eq!(editor.keys(keys), Some(TOO_LONG));
    assert_eq!(editor.cursors(), after);
    assert_eq!(support::mode_name(editor.vim.mode()), "n");
    assert!(!editor.buffer.has_open_transaction());
}

/// Lo escrito en un bloque queda en todas sus líneas: se cuentan todas.
#[test]
fn a_block_counts_every_line_it_fills() {
    let lines = vec!["ab"; 2000].join("\n");
    let mut editor = support::Editor::new(&format!("|{lines}"));
    assert_eq!(editor.keys("<C-v>G5000Ix<Esc>"), Some(TOO_LONG));
    assert_eq!(editor.buffer.len().get(), lines.len() + 2000);
}

/// Un ítem que sigue copia su marcador y sus espacios en cada línea.
#[rstest]
#[case::abre_un_item("$10000o<Esc>")]
#[case::parte_un_item("$10000i<CR>x<Esc>")]
#[case::lo_ultimo_insertado("$i<CR>x<Esc>10000\".p")]
fn a_continued_list_counts_its_marker(#[case] keys: &str) {
    let item = format!("-{}ab", " ".repeat(1 << 16));
    let mut editor = support::Editor::new(&format!("|{item}"));
    assert_eq!(editor.keys(keys), Some(TOO_LONG));
    assert!(editor.buffer.len().get() < 4 * item.len());
}

/// El texto cabe, pero cada ítem relee la lista: tardaría horas.
#[rstest]
#[case::abre_items("- |ab", "500000ox<Esc>", "- ab\n- |x")]
#[case::numerada("1. |ab", "500000o<Esc>", "1. ab\n2.| ")]
#[case::parte_items("- a|b", "500000i<CR>x<Esc>", "- a\n- |xb")]
fn a_list_does_not_open_items_for_hours(
    #[case] before: &str,
    #[case] keys: &str,
    #[case] after: &str,
) {
    let mut editor = support::Editor::new(before);
    assert_eq!(editor.keys(keys), Some(TOO_LONG));
    assert_eq!(editor.cursors(), after);
}

/// Sin count no se repite nada: no hay nada que rechazar, tampoco con `.` ni
/// en una macro.
#[test]
fn a_list_typed_once_in_a_long_note_always_fits() {
    let mut editor = support::Editor::new(&format!("|- ab{}", "\n\nab".repeat(25_000)));
    // Pintado, como en la app: sin eso cada ítem calcula el estilo de cero.
    editor.doc = DocState::painted(&editor.buffer, Rows::uniform(1));
    let lines = editor.buffer.line_count();
    let typed = format!("A{}<Esc>", "<CR>x".repeat(90));
    for (times, keys) in [&*typed, ".", "qa.q", "@a"].iter().enumerate() {
        assert_ne!(editor.keys(keys), Some(TOO_LONG), "en la vuelta {times}");
        assert_eq!(editor.buffer.line_count(), lines + 90 * (times + 1));
    }
}

/// Con `tabstop` 8 y `shiftwidth` 7, dos niveles son un tab y seis espacios.
#[rstest]
#[case::lineas("VG2>")]
#[case::bloque("<C-v>G2>")]
fn an_uneven_indent_counts_its_spaces(#[case] keys: &str) {
    let lines = vec!["a"; 610_000].join("\n");
    let mut editor = support::Editor::new(&format!("|{lines}"));
    editor.vim.set_indent(metalmind_vim::Indent {
        shiftwidth: std::num::NonZeroUsize::new(7).unwrap(),
        expandtab: false,
    });
    assert_eq!(editor.keys(keys), Some(TOO_LONG));
    assert_eq!(editor.buffer.len().get(), lines.len());
}

/// Con tabs, un nivel de 64 columnas son 8 bytes: se cuentan los bytes.
#[test]
fn a_wide_indent_with_tabs_counts_bytes() {
    let lines = vec!["a"; 40_000].join("\n");
    let mut editor = support::Editor::new(&format!("|{lines}"));
    editor.vim.set_indent(metalmind_vim::Indent {
        shiftwidth: std::num::NonZeroUsize::new(64).unwrap(),
        expandtab: false,
    });
    editor.keys("VG2>");
    assert_eq!(editor.buffer.len().get(), lines.len() + 16 * 40_000);
}

#[test]
fn a_large_count_that_fits_still_runs() {
    let mut editor = support::Editor::new("|ab");
    editor.keys("yl1000000p");
    assert_eq!(editor.buffer.len().get(), 1_000_002);
    editor.keys("u1000000ix<Esc>");
    assert_eq!(editor.buffer.len().get(), 1_000_002);
}

/// Una sola vez siempre cabe, por grande que sea el registro.
#[test]
fn pasting_once_has_no_limit() {
    let text = "x".repeat(5 << 20);
    let mut editor = support::Editor::new(&format!("|{text}"));
    editor.keys("yyp");
    assert_eq!(editor.buffer.len().get(), 2 * text.len() + 1);
}

/// Aquí el count es chico, pero cada vuelta duplica el texto.
#[rstest]
#[case::macro_("qaVggyGpGq", "40@a")]
#[case::macro_en_normal("qaVggyGpGq", ":normal 40@a<CR>")]
#[case::normal("", ":1,40normal ggyGGp<CR>")]
#[case::global("", ":g/x/normal ggyGGp<CR>")]
fn what_doubles_the_text_stops(#[case] setup: &str, #[case] keys: &str) {
    let mut editor = support::Editor::new(&format!("|{}", vec!["x"; 40].join("\n")));
    editor.keys(setup);
    assert_eq!(editor.keys(keys), Some(TOO_LONG));
    let len = editor.buffer.len().get();
    assert!((1 << 22..1 << 24).contains(&len), "quedó en {len} bytes");
    assert!(!editor.buffer.has_open_transaction());
}

/// Dar 99 999 999 pasos de uno en uno tardaría horas.
#[rstest]
#[case::n("n")]
#[case::hacia_atras("N")]
#[case::palabra("*")]
#[case::palabra_hacia_atras("#")]
fn searching_skips_whole_turns(#[case] key: &str) {
    for text in ["|ab x ab ab", "ab x |ab ab", "ab\n\n|ab b\nx ab"] {
        // 99 999 999 es múltiplo de 3: da lo mismo que 3, 6 o 99.
        let found = |count: usize| {
            let mut editor = support::Editor::new(text);
            editor.keys(&format!("/ab<CR>{count}{key}"));
            editor.cursors()
        };
        assert_eq!(found(99_999_999), found(3), "{key} en {text:?}");
        assert_eq!(found(100), found(1), "{key} en {text:?}");
        assert_eq!(found(1001), found(2), "{key} en {text:?}");
    }
}

/// La entrada de un fallo del fuzz target `vim_keys`: el `?` se lo lleva la
/// `t`, y lo que era un patrón llega como comandos.
#[test]
fn the_fuzz_input_that_ran_out_of_memory() {
    let mut editor = support::Editor::new("|");
    editor.keys("t?中中1Yu3V333333333>>\ta<CR>");
    assert!(editor.buffer.len().get() < 100);
}

/// Una macro que se pausa en cada `:w` sigue contando desde donde empezó.
#[test]
fn a_macro_keeps_its_limit_across_pauses() {
    let mut editor = support::Editor::app(&format!("|{}", "x".repeat(1 << 20)));
    editor.keys("yyqap:w<CR>q");
    editor.keys("100@a");
    let mut pauses = 1;
    while editor
        .run(metalmind_vim::Vim::resume_macro)
        .unwrap()
        .is_some()
    {
        pauses += 1;
    }
    assert!(pauses < 8, "siguió {pauses} veces");
}

/// También si en cada pausa cambia a otro buffer, más chico.
#[test]
fn a_macro_keeps_its_limit_across_buffers() {
    let mut editor = support::Editor::app(&format!("|{}", "x".repeat(1 << 20)));
    editor.keys("yyqap:w<CR>q");
    editor.keys("100@a");
    let mut pauses = 1;
    loop {
        editor.buffer = metalmind_buffer::Buffer::from("");
        editor.selections = support::parse("|").1;
        if editor
            .run(metalmind_vim::Vim::resume_macro)
            .unwrap()
            .is_none()
        {
            break;
        }
        pauses += 1;
    }
    assert!(pauses < 8, "siguió {pauses} veces");
}

/// Si se corta a medio Insert, sale como con `<Esc>`: `u` deshace todo.
#[test]
fn a_macro_cut_inside_insert_leaves_it() {
    // `p` agrega justo 4 MiB, que caben; la `x` ya no.
    let line = "a".repeat((1 << 22) - 1);
    let mut editor = support::Editor::new(&format!("|{line}"));
    editor.keys("yyqapix<Esc>q");
    let recorded = editor.buffer.len();
    assert_eq!(editor.keys("9@a"), Some(TOO_LONG));
    assert_eq!(support::mode_name(editor.vim.mode()), "n");
    assert!(!editor.buffer.has_open_transaction());
    assert_eq!(editor.buffer.len().get(), recorded.get() + (1 << 22) + 1);
    editor.keys("u");
    assert_eq!(editor.buffer.len(), recorded);
}

/// Un cursor a media letra sería un bug, pero no debe colgar la app.
#[rstest]
fn words_end_with_the_cursor_inside_a_letter(
    #[values("diw", "yaw", "w", "b", "e", "ge", "viw<Esc>", "diW")] keys: &str,
    #[values(1, 2, 4, 5)] at: usize,
) {
    use metalmind_buffer::{ByteOffset, Selection, Selections};

    let mut editor = support::Editor::new("|日本");
    editor.selections = Selections::new([Selection::cursor(ByteOffset::new(at))]).unwrap();
    editor.keys(keys);
}
