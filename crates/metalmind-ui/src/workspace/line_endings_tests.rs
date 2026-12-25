//! Abrir un archivo con saltos `\r\n`, editarlo y guardarlo: en disco quedan
//! los mismos bytes que con nvim.

use std::fs;

use pretty_assertions::assert_eq;
use tempfile::TempDir;

use super::panes_oracle;
use super::test_session::Session;

/// `(archivo, teclas, archivo guardado)`.
const CASES: &[(&str, &str, &str)] = &[
    // todos CRLF
    ("uno\r\ndos\r\n", "", "uno\r\ndos\r\n"),
    ("uno\r\ndos\r\n", "$x", "un\r\ndos\r\n"),
    ("uno\r\ndos\r\n", "$~", "unO\r\ndos\r\n"),
    ("uno\r\ndos\r\n", "Ax<Esc>", "unox\r\ndos\r\n"),
    ("uno\r\ndos\r\n", "onuevo<Esc>", "uno\r\nnuevo\r\ndos\r\n"),
    ("uno\r\ndos\r\n", "cchola<Esc>", "hola\r\ndos\r\n"),
    ("uno\r\ndos\r\n", "li<CR><Esc>", "u\r\nno\r\ndos\r\n"),
    ("uno\r\ndos\r\n", "yyGp", "uno\r\ndos\r\nuno\r\n"),
    ("uno\r\ndos\r\n", "vjd", "os\r\n"),
    ("uno\r\ndos\r\n", ":%s/$/!/<CR>", "uno!\r\ndos!\r\n"),
    ("uno\r\ndos\r\n", ":s/o$/X/<CR>", "unX\r\ndos\r\n"),
    ("uno\r\ndos\r\n", "dGix<Esc>", "x\r\n"),
    ("uno\r\ndos\r\n", "$xu", "uno\r\ndos\r\n"),
    ("uno\r\ndos\r\n", "$x:w<CR>Ay<Esc>", "uny\r\ndos\r\n"),
    // sin salto final
    ("uno\r\ndos", "", "uno\r\ndos\r\n"),
    ("\r\n", "", "\r\n"),
    // un `\r` que no es del salto es texto
    ("a\r\r\nb\r\n", "jx", "a\r\r\n\r\n"),
    // mezclados: cada `\r` se queda donde estaba
    ("uno\r\ndos\ntres\r\n", "", "uno\r\ndos\ntres\r\n"),
    ("uno\r\ndos\ntres\r\n", "jx", "uno\r\nos\ntres\r\n"),
    (
        "uno\r\ndos\ntres\r\n",
        "onuevo<Esc>",
        "uno\r\nnuevo\ndos\ntres\r\n",
    ),
    ("uno\ndos\r\n", "yyp", "uno\nuno\ndos\r\n"),
];

fn note(file: &str) -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("a.md"), file).unwrap();
    dir
}

#[test]
fn editar_y_guardar_conserva_los_saltos() {
    for (file, keys, saved) in CASES {
        let dir = note(file);
        let path = dir.path().join("a.md");
        let typed = keys.replace("<Esc>", "⎋").replace("<CR>", "⏎");
        Session::open(&path).keys(&format!("{typed}:w⏎"));
        let written = fs::read_to_string(&path).unwrap();
        assert_eq!(&written, saved, "{file:?} con {keys}");
    }
}

#[test]
#[cfg_attr(not(nvim_available), ignore = "nvim no está en el PATH")]
fn nvim_deja_los_mismos_bytes() {
    for (file, keys, saved) in CASES {
        let dir = note(file);
        panes_oracle::run(dir.path(), "a.md", &format!("{keys}:w<CR>"));
        let written = fs::read_to_string(dir.path().join("a.md")).unwrap();
        assert_eq!(&written, saved, "{file:?} con {keys}");
    }
}

/// Otro programa cambió solo los saltos, como git con `autocrlf`.
#[test]
fn releer_un_archivo_que_solo_cambio_de_saltos_los_toma() {
    let dir = note("uno\r\ndos\r\n");
    let path = dir.path().join("a.md");
    let mut session = Session::open(&path);
    fs::write(&path, "uno\ndos\n").unwrap();
    session.workspace.file_changed(&path);
    session.keys("Ax⎋:w⏎");
    assert_eq!(fs::read_to_string(&path).unwrap(), "unox\ndos\n");
}

/// El aviso del propio guardado no relee el archivo, aunque lo guardado ya no
/// diga el tipo de salto con el que se abrió: `u` tiene que devolver el texto.
#[test]
fn tras_guardar_se_puede_deshacer() {
    let emptied = ("uno\r\ndos\r\n", "dG", "");
    let uniform = ("uno\r\ndos\ntres\r\n", "jdd", "uno\r\ntres\r\n");
    for (file, keys, saved) in [emptied, uniform] {
        let dir = note(file);
        let path = dir.path().join("a.md");
        let mut session = Session::open(&path);
        session.keys(&format!("{keys}:w⏎"));
        assert_eq!(fs::read_to_string(&path).unwrap(), saved);
        session.workspace.file_changed(&path);
        session.keys("u:w⏎");
        assert_eq!(fs::read_to_string(&path).unwrap(), file, "{keys}");
    }
}
