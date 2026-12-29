use metalmind_buffer::BufferError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum VimError {
    #[error(transparent)]
    Buffer(#[from] BufferError),
    /// Un count pide más texto del que cabe, y no se editó nada. No sale del
    /// motor: la tecla termina en
    /// [`CommandError::TextTooLong`](crate::CommandError::TextTooLong).
    #[error("el texto quedaría demasiado largo")]
    TextTooLong,
}
