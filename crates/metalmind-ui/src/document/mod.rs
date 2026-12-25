//! Una nota abierta, sin nada de GPUI: su texto con el historial y el
//! archivo donde se guarda. Los cursores son de cada panel y el estado de
//! vim es uno solo para todos (ver [`Workspace`](crate::workspace::Workspace)).

mod board;
mod line_ending;
mod save;

use std::fmt;
use std::path::{Path, PathBuf};

use metalmind_buffer::{Buffer, BufferError, HistorySeq};
use metalmind_syntax::{Rows, note_name};
use metalmind_vault::{ContentHash, FileError, TextEdit};
use metalmind_vim::DocState;

pub use self::board::BoardEditError;
use self::board::EngineScratch;
use self::line_ending::LineEnding;

/// Como el `fixeol` de vim: en disco cada línea termina en su salto, y en el
/// buffer la última no lo lleva.
const EOL: &str = "\n";

/// Lo que vim muestra en lugar de la ruta de un buffer sin archivo.
const NO_NAME: &str = "[No Name]";

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("E32: No file name")]
    NoFileName,
    #[error("E13: File exists (add ! to override)")]
    Exists,
    /// Vim lo pregunta; aquí se niega y `:w!` escribe igual.
    #[error("WARNING: The file has been changed since reading it!!!")]
    ChangedOnDisk,
    #[error(transparent)]
    File(#[from] FileError),
    #[error(transparent)]
    Write(#[from] metalmind_vault::SaveError),
}

impl SaveError {
    /// Por qué no se guardó, sin la ruta del archivo; los errores de vim van
    /// con su texto.
    #[must_use]
    pub fn cause(&self) -> String {
        match self {
            Self::File(error) => error.cause(),
            Self::Write(error) => error.cause(),
            Self::NoFileName | Self::Exists | Self::ChangedOnDisk => self.to_string(),
        }
    }

    /// Es un error de vim, que se avisa con su texto original.
    #[must_use]
    pub fn is_vim(&self) -> bool {
        matches!(self, Self::NoFileName | Self::Exists | Self::ChangedOnDisk)
    }
}

/// Tamaño del archivo, para avisarlo como vim (`"a.md" 3L, 20B`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileStats {
    pub lines: usize,
    pub bytes: usize,
}

impl fmt::Display for FileStats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}L, {}B", self.lines, self.bytes)
    }
}

/// Lo que el motor toma prestado de un documento mientras edita.
pub(crate) struct Editable<'a> {
    pub buffer: &'a mut Buffer,
    pub state: &'a mut DocState,
}

/// Qué versión del texto tiene un documento: basta con compararla para saber
/// si cambió, editándolo o releyéndolo del disco.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Revision {
    version: u64,
    on_disk: Option<ContentHash>,
}

#[derive(Debug)]
pub struct Document {
    /// La ruta como se escribió, para mostrarla y guardar ahí; `None` en
    /// un buffer sin archivo, como el de abrir un vault sin nota.
    path: Option<PathBuf>,
    buffer: Buffer,
    /// En una pizarra, lo que el motor edita en lugar del archivo.
    board_scratch: Option<EngineScratch>,
    /// Lo que el motor guarda del documento (sus marks, el estilo de cada
    /// línea y lo que mide), que le presta en cada tecla.
    state: DocState,
    /// Estado del historial que coincide con el disco; `None` si se guardó
    /// a mitad de una transacción y ningún estado coincide.
    saved: Option<HistorySeq>,
    /// [`Buffer::version`] cuando se leyó o se escribió por última vez.
    written: u64,
    /// Lo que hay en disco según lo último que se leyó o escribió: el hash
    /// del archivo, o `None` si no existía.
    on_disk: Option<ContentHash>,
    /// El archivo cambió fuera de Metalmind desde entonces.
    changed_on_disk: bool,
    /// El archivo era una sola línea vacía. Vim distingue "sin líneas" de
    /// "una línea vacía", y el buffer vacío no: sin esto, `:w` lo vaciaría.
    blank_line: bool,
    /// Al archivo le faltaba el `\n` final y todavía no se guardó.
    noeol: bool,
    line_ending: LineEnding,
}

impl Document {
    /// Abre `path`; si no existe, empieza vacío y se crea al guardar. El `\n`
    /// final del archivo no entra al buffer: lo vuelve a poner `save`.
    ///
    /// # Errors
    /// Si existe pero no se puede leer como texto.
    pub fn open(path: &Path) -> Result<Self, FileError> {
        let text = metalmind_vault::read(path)?;
        let on_disk = text.as_deref().map(ContentHash::of);
        let text = text.unwrap_or_default();
        let line_ending = LineEnding::of(&text);
        let text = line_ending.to_buffer(text);
        let lines = text.strip_suffix(EOL);
        let mut document = Self::new(path, lines.unwrap_or(&text));
        document.on_disk = on_disk;
        document.blank_line = text == EOL;
        document.noeol = lines.is_none() && !text.is_empty();
        document.line_ending = line_ending;
        Ok(document)
    }

    #[must_use]
    pub fn new(path: &Path, text: &str) -> Self {
        Self::with_path(Some(path.to_owned()), text)
    }

    /// Un buffer vacío sin archivo: `:w` pide una ruta, como en vim.
    #[must_use]
    pub fn unnamed() -> Self {
        Self::with_path(None, "")
    }

    fn with_path(path: Option<PathBuf>, text: &str) -> Self {
        let buffer = Buffer::from(text);
        Self {
            board_scratch: path.as_deref().and_then(scratch_for),
            path,
            saved: Some(buffer.history_seq()),
            written: buffer.version(),
            on_disk: None,
            changed_on_disk: false,
            state: DocState::painted(&buffer, Rows::uniform(1)),
            buffer,
            blank_line: false,
            noeol: false,
            line_ending: LineEnding::default(),
        }
    }

    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// La ruta para mostrar, o `[No Name]` como vim.
    #[must_use]
    pub fn display_name(&self) -> String {
        self.path
            .as_deref()
            .map_or_else(|| NO_NAME.to_owned(), |path| path.display().to_string())
    }

    /// `path` nombra el archivo de este documento, aunque se escriba de
    /// otra forma (relativa, con `..` o por un enlace). Se resuelven las dos
    /// rutas ahora, porque guardar sigue los enlaces como estén al guardar.
    #[must_use]
    pub fn is_file(&self, path: &Path) -> bool {
        self.resolved_path().is_some_and(|own| own == resolve(path))
    }

    /// La ruta absoluta y sin enlaces de su archivo, si tiene.
    #[must_use]
    pub fn resolved_path(&self) -> Option<PathBuf> {
        self.path.as_deref().map(resolve)
    }

    /// La ruta absoluta de la entrada en su carpeta, con las carpetas sin
    /// enlaces pero sin seguir el último: si el archivo es un enlace, la del
    /// enlace. Es lo que se mueve al renombrar o mover una carpeta.
    #[must_use]
    pub fn entry_path(&self) -> Option<PathBuf> {
        self.path.as_deref().map(entry_path)
    }

    /// Su archivo pasó a llamarse `path`: se renombró desde nota.
    pub(crate) fn set_path(&mut self, path: PathBuf) {
        self.board_scratch = scratch_for(&path);
        self.path = Some(path);
    }

    /// Si se muestra como pizarra y no como texto.
    #[must_use]
    pub fn is_board(&self) -> bool {
        self.board_scratch.is_some()
    }

    #[must_use]
    pub fn revision(&self) -> Revision {
        Revision {
            version: self.buffer.version(),
            on_disk: self.on_disk,
        }
    }

    #[must_use]
    pub fn exists_on_disk(&self) -> bool {
        self.on_disk.is_some()
    }

    /// Representa el mismo archivo en disco que `other`: si existe, su texto
    /// y sus saltos de línea finales, que el texto del buffer no distingue.
    #[must_use]
    pub fn same_on_disk(&self, other: &Self) -> bool {
        self.exists_on_disk() == other.exists_on_disk()
            && self.blank_line == other.blank_line
            && self.noeol == other.noeol
            && self.line_ending == other.line_ending
            && self.buffer.to_string() == other.buffer.to_string()
    }

    /// Lo que ocuparía en disco al guardarlo ahora.
    #[must_use]
    pub fn stats(&self) -> FileStats {
        if self.final_eol().is_empty() {
            return FileStats { lines: 0, bytes: 0 };
        }
        let lines = self.buffer.line_count();
        let extra = self.line_ending.as_str().len() - EOL.len();
        FileStats {
            lines,
            bytes: self.buffer.len().get() + EOL.len() + lines * extra,
        }
    }

    /// Como lo avisa vim al abrir: sin el `\n` que le falta al archivo, si
    /// le falta (`noeol`).
    #[must_use]
    pub fn opened_stats(&self) -> FileStats {
        let stats = self.stats();
        if self.noeol() {
            // Sin cambios, el buffer es el texto del archivo, que no está vacío.
            FileStats {
                bytes: stats.bytes - self.line_ending.as_str().len(),
                ..stats
            }
        } else {
            stats
        }
    }

    /// Al archivo le falta el `\n` final y el buffer sigue como en disco.
    #[must_use]
    pub fn noeol(&self) -> bool {
        self.noeol && !self.is_modified()
    }

    /// Un buffer vacío no lleva `\n`, salvo que se abriera de una línea vacía.
    fn final_eol(&self) -> &'static str {
        if self.buffer.is_empty() && !self.blank_line {
            ""
        } else {
            EOL
        }
    }

    /// Como vim, depende del estado del historial y no del texto: volver a
    /// lo guardado con `u` o `g-` lo limpia, pero llegar al mismo texto por
    /// otra edición no.
    #[must_use]
    pub fn is_modified(&self) -> bool {
        // Sin ediciones desde que se leyó o se escribió, el disco tiene lo
        // mismo: también a mitad de un Insert guardado.
        if self.buffer.version() == self.written {
            return false;
        }
        self.buffer.has_uncommitted_edits() || self.saved != Some(self.buffer.history_seq())
    }

    /// Lo que el motor guarda del documento, para pintarlo.
    #[must_use]
    pub fn state(&self) -> &DocState {
        &self.state
    }

    #[must_use]
    pub fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    /// `edits`, sobre [`Document::file_text`], sobre el texto del buffer.
    pub(crate) fn edits_in_buffer(&self, edits: &[TextEdit]) -> Vec<TextEdit> {
        self.line_ending.edits_in_buffer(&self.file_text(), edits)
    }

    /// Este documento, releído de disco, se queda con las marks de `old`
    /// en su línea y columna, como vim al releer un archivo.
    ///
    /// # Errors
    /// Solo si una mark no cae en el buffer de `old`, lo que sería un bug.
    pub(crate) fn keep_marks_of(&mut self, old: &Self) -> Result<(), BufferError> {
        if let (Some(new), Some(old)) = (&mut self.board_scratch, &old.board_scratch) {
            new.state
                .keep_marks_of(&old.state, &old.buffer, &mut new.buffer)?;
        }
        self.state
            .keep_marks_of(&old.state, &old.buffer, &mut self.buffer)
    }

    /// Lo que mide una línea de texto y cada heading.
    pub(crate) fn set_rows(&mut self, rows: &Rows) {
        self.state.set_rows(rows.clone());
    }

    /// El buffer para editarlo y lo que el motor guarda del documento, para
    /// prestárselo.
    pub(crate) fn editable(&mut self) -> Editable<'_> {
        match &mut self.board_scratch {
            Some(scratch) => Editable {
                buffer: &mut scratch.buffer,
                state: &mut scratch.state,
            },
            None => Editable {
                buffer: &mut self.buffer,
                state: &mut self.state,
            },
        }
    }

    /// Lo que [`Document::editable`] le presta al motor, para leer: de ahí son
    /// sus marks y sus saltos.
    pub(crate) fn engine_view(&self) -> (&DocState, &Buffer) {
        match &self.board_scratch {
            Some(scratch) => (&scratch.state, &scratch.buffer),
            None => (&self.state, &self.buffer),
        }
    }

    /// # Errors
    /// Solo si el buffer está inconsistente, lo que sería un bug.
    pub fn line_text(&self, line: usize) -> Result<String, BufferError> {
        let range = self.buffer.line_start(line)..self.buffer.line_end(line);
        self.buffer.text_in(range)
    }
}

fn scratch_for(path: &Path) -> Option<EngineScratch> {
    let name = path.file_name()?.to_str()?;
    note_name::is_board(name).then(|| EngineScratch::holding(""))
}

/// Absoluta y sin enlaces; de un archivo que todavía no existe se resuelve
/// la carpeta. Si ni eso existe, se queda con la ruta absoluta tal cual.
fn resolve(path: &Path) -> PathBuf {
    if let Ok(file) = path.canonicalize() {
        return file;
    }
    entry_path(path)
}

/// Absoluta, con su carpeta sin enlaces y el nombre tal cual: la de la
/// entrada, aunque sea un enlace. Si la carpeta no existe, la ruta
/// absoluta tal cual.
pub(crate) fn entry_path(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    match (absolute.parent(), absolute.file_name()) {
        (Some(parent), Some(name)) => parent
            .canonicalize()
            .map_or_else(|_| absolute.clone(), |parent| parent.join(name)),
        _ => absolute,
    }
}

#[cfg(test)]
mod tests;
