//! El motor no sabe qué se oculta: trabaja sobre la fuente
//! (`docs/research/10-live-preview.md` §2). Como depende de
//! `metalmind-syntax`, el compilador no impide que use `DisplayLine`.

#![allow(
    clippy::unwrap_used,
    reason = "en tests, un unwrap que falla es un test que falla"
)]

use std::fs;
use std::path::{Path, PathBuf};

use pretty_assertions::assert_eq;

fn sources(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .flat_map(|path| {
            if path.is_dir() {
                sources(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

#[test]
fn el_motor_no_nombra_lo_que_se_ve_de_una_linea() {
    let sources = sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    assert!(sources.len() > 1, "sin código que revisar");
    let named: Vec<&PathBuf> = sources
        .iter()
        .filter(|path| fs::read_to_string(path).unwrap().contains("DisplayLine"))
        .collect();
    assert_eq!(named, Vec::<&PathBuf>::new());
}
