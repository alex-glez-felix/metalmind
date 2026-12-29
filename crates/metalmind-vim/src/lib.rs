//! Motor vim de Metalmind, sin GUI ni I/O.
//!
//! Las teclas pasan por un [`Keymap`] declarativo que las traduce a
//! [`Action`]s con nombre; [`Vim`] las ejecuta sobre el [`Target`] que le
//! presta quien lo aloja en cada tecla: un [`metalmind_buffer::Buffer`], sus
//! selecciones y lo que el motor guarda del documento ([`DocState`]) y del
//! panel ([`PaneState`]). La paleta invoca las mismas acciones con
//! [`Vim::execute`]. El motor solo conoce sus acciones de
//! edición: los atajos y los comandos de `:` que quien lo aloja le agrega al
//! keymap (guardar, abrir, los paneles) vuelven como un [`ActionName`] en
//! [`KeyOutcome::Dispatch`]. `:s` y la búsqueda (`/`, `n`, `*`) los resuelve
//! el motor, que deja el patrón activo en [`Vim::search_highlight`] para que
//! la UI lo resalte.

mod action;
mod argument;
mod block;
mod case;
mod columns;
mod command;
mod command_names;
mod cursor;
mod doc;
mod dot;
mod error;
mod ex;
mod find;
mod history;
mod indent;
mod insert;
mod jumplist;
mod key;
mod keymap;
mod limit;
mod lines;
mod macros;
mod mark;
mod markdown;
mod matching;
mod mode;
mod motion;
mod object;
mod operator;
mod pane;
mod paste;
mod register;
mod screen_motion;
mod scroll;
mod search;
mod shift;
mod span;
mod substitute;
mod target;
mod text_object;
mod transform;
mod travel;
mod vim;
mod visual;
mod word;

pub use action::{Action, InsertAt, PasteSide};
pub use argument::{ArgumentWord, argument_words, escape_argument, file_name};
pub use block::VisualBlock;
pub use command::{ActionName, ArgumentKind, CommandError, HostCommand, Invocation, RangeRule};
pub use command_names::CommandName;
pub use doc::{DocState, Layout};
pub use error::VimError;
pub use ex::GlobalMiss;
pub use find::CharSearch;
pub use indent::Indent;
pub use jumplist::{FileId, Jump, JumpList, Landing};
pub use key::Key;
pub use keymap::{Binding, Bound, Context, Keymap};
pub use mark::PlacedMark;
pub use markdown::Markdown;
pub use mode::{Mode, Prompt, VisualKind};
pub use motion::Motion;
pub use operator::Operator;
pub use pane::PaneState;
pub use register::{Clipboard, SystemRegister};
pub use screen_motion::ScreenMotion;
pub use scroll::{LineHeights, Place, Scroll, Sideways, Uniform, Viewport};
pub use search::{Pattern, SearchError, Wrap};
pub use substitute::Substitution;
pub use target::Target;
pub use text_object::TextObject;
pub use vim::{KeyOutcome, TypedArgument, TypedCommand, Vim};
