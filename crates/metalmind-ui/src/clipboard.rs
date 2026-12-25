//! El portapapeles de GPUI como los registros `"+` y `"*` de `metalmind-vim`.

use gpui_kit::{App, ClipboardItem};
use metalmind_vim::{Clipboard, SystemRegister};

/// El texto de `item` con los saltos de línea del buffer, como `nvim_paste`:
/// lo copiado de otra app puede traer `\r\n`.
pub(crate) fn pasted_text(item: &ClipboardItem) -> Option<String> {
    item.text().map(|text| text.replace("\r\n", "\n"))
}

pub struct SystemClipboard<'a>(pub &'a App);

impl Clipboard for SystemClipboard<'_> {
    fn read(&mut self, register: SystemRegister) -> Option<String> {
        let item = match register {
            SystemRegister::Clipboard => self.0.read_from_clipboard(),
            SystemRegister::Primary => self.0.read_from_primary(),
        };
        item.and_then(|item| pasted_text(&item))
    }

    fn write(&mut self, register: SystemRegister, text: String) {
        let item = ClipboardItem::new_string(text);
        match register {
            SystemRegister::Clipboard => self.0.write_to_clipboard(item),
            SystemRegister::Primary => self.0.write_to_primary(item),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lo_pegado_trae_los_saltos_del_buffer() {
        let item = ClipboardItem::new_string("uno\r\ndos\n\rtres\r\n".to_owned());
        assert_eq!(pasted_text(&item).as_deref(), Some("uno\ndos\n\rtres\n"));
    }
}
