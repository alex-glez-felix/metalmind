//! Teclas arbitrarias al motor vim sobre un texto arbitrario, con uno o
//! varios cursores, y comandos de varias teclas (Visual, registros, macros,
//! marks y búsqueda) que el fuzzer no armaría solo.

#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use metalmind_fuzz::{Host, Input};
use metalmind_vim::Vim;

#[derive(Debug, Arbitrary)]
struct Case {
    text: String,
    cursors: Vec<u16>,
    inputs: Vec<Input>,
}

fuzz_target!(|case: Case| {
    let mut host = Host::new(&case.text, &case.cursors);
    let mut vim = Vim::new();
    for input in &case.inputs {
        host.feed(&mut vim, input);
        if host.too_long() {
            return;
        }
    }
});
