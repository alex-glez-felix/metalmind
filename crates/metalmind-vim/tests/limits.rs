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

use metalmind_vim::{CommandError, KeyOutcome};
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
#[case::lo_ultimo_insertado("|ab", "ix<Esc>", "99999999\".p", "|xab")]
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

#[test]
fn a_large_count_that_fits_still_runs() {
    let mut editor = support::Editor::new("|ab");
    editor.keys("yl1000000p");
    assert_eq!(editor.buffer.len().get(), 1_000_002);
    editor.keys("u100000ix<Esc>");
    assert_eq!(editor.buffer.len().get(), 100_002);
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
#[case::normal("", ":1,40normal ggyGGp<CR>")]
#[case::global("", ":g/x/normal ggyGGp<CR>")]
fn what_doubles_the_text_stops(#[case] setup: &str, #[case] keys: &str) {
    let mut editor = support::Editor::new(&format!("|{}", vec!["x"; 40].join("\n")));
    editor.keys(setup);
    editor.keys(keys);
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
