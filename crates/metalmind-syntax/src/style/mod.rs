//! Cómo se ve cada línea de una nota en el editor: qué tramos son sintaxis
//! (que se atenúa y, en el live preview, se podrá ocultar), qué es un
//! heading, un link, un tag o código. Sale del mismo scanner que el índice,
//! recorrido por tramos que empiezan en un estado conocido, así que el
//! editor nunca ve un link donde el índice no lo ve.
//!
//! [`Styles`] guarda el estilo de cada línea y lo recalcula por tramos al
//! editar, solo hasta donde se pide y hasta que el estado vuelve a coincidir.

mod block;
mod cache;
mod display;
mod emphasis;
mod fence;
mod flatten;
mod frontmatter;
mod inline;
mod paragraph;
mod pieces;
mod region;
mod rows;
mod screen;
mod typed_link;

#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::ops::Range;

use crate::{TagPlace, TagSpot};

pub(crate) use block::{BlockKind, block_line};
pub use cache::Styles;
pub use display::{DisplayLine, Replacement, Segment, Show};
pub use rows::{FormulaRows, LineRows, Rows};
pub use screen::{Advances, Screen, ScreenLine, ScreenLines, wide_graphemes};
pub use typed_link::TypedWikilink;

/// Dónde termina el prefijo de cita de `line` (`> `, `> > `), como lo ve
/// el estilo; 0 si no es una cita.
#[must_use]
pub fn quote_prefix_len(line: &str) -> usize {
    block::quote_end(line)
}

/// Si `line` es una regla horizontal (`---`, `* * *`, `- - -`, también
/// dentro de una cita), que no es un ítem de lista aunque empiece con `-`
/// o `*`.
#[must_use]
pub fn is_thematic_break(line: &str) -> bool {
    block::is_rule(line)
}

/// De dónde sale el texto de cada línea: el buffer del editor o, en tests,
/// un `&str`.
pub trait Lines {
    fn line_count(&self) -> usize;
    /// La línea `index`, sin el salto.
    fn line(&self, index: usize) -> Cow<'_, str>;
}

/// Las líneas de un texto, partidas por `\n` como las de un buffer.
#[derive(Debug, Clone)]
pub struct TextLines<'t> {
    lines: Vec<&'t str>,
}

impl<'t> TextLines<'t> {
    #[must_use]
    pub fn new(text: &'t str) -> Self {
        Self {
            lines: text.split('\n').collect(),
        }
    }
}

impl Lines for TextLines<'_> {
    fn line_count(&self) -> usize {
        self.lines.len()
    }

    fn line(&self, index: usize) -> Cow<'_, str> {
        Cow::Borrowed(self.lines.get(index).copied().unwrap_or_default())
    }
}

/// El estilo de una línea.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineStyle {
    pub kind: LineKind,
    /// Cuántos `>` de cita la abren.
    pub quote: u8,
    /// Tramos con estilo, en bytes desde el inicio de la línea, en orden y
    /// sin solaparse. Lo que no cubren es texto normal.
    pub spans: Vec<Span>,
    /// Los links de la línea, para pintar distinto los que no llevan a
    /// ninguna nota. Un [`Span`] apunta aquí con [`Span::link`].
    pub links: Vec<LinkSpot>,
    /// Las fórmulas que se componen en esta línea, en orden.
    pub math: Vec<MathSpot>,
}

impl LineStyle {
    /// El tag del cuerpo que cubre el byte `at` de la línea, contando el `#`
    /// y el byte justo después del nombre, como [`crate::Scan::tag_at`]; el
    /// estilo ya deja fuera el código. En el frontmatter, `None`: ahí lo
    /// sabe `Scan::tag_at`, que ve en qué campo está.
    #[must_use]
    pub fn tag_at(&self, at: usize) -> Option<TagSpot> {
        if self.kind == LineKind::Frontmatter {
            return None;
        }
        let tag = self.spans.iter().find(|span| {
            span.style.role == Role::Tag && span.range.start <= at && at <= span.range.end
        })?;
        let name = tag.range.start + '#'.len_utf8()..tag.range.end;
        Some(TagSpot {
            name: name.clone(),
            replace: name,
            place: TagPlace::Inline,
        })
    }
}

/// Lo que cambia la línea entera: su alto, su fondo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LineKind {
    #[default]
    Text,
    /// Un heading ATX, del 1 al 6.
    Heading(u8),
    /// `---`, `***` o `___`.
    Rule,
    /// Una línea de un bloque de código cercado.
    Fence(FencePart),
    /// Una línea del frontmatter, delimitadores incluidos.
    Frontmatter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FencePart {
    Open,
    Body,
    Close,
}

/// Un tramo de una línea con su estilo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub style: Style,
    /// Qué hará el live preview con este tramo de sintaxis cuando el
    /// cursor no esté en la línea. Hoy solo se atenúa.
    pub conceal: Option<Conceal>,
    /// El link de [`LineStyle::links`] que pinta este tramo.
    pub link: Option<usize>,
}

/// Cómo se pinta un tramo: un color (`role`) y lo que se le suma.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Style {
    pub role: Role,
    pub decorations: Decorations,
}

/// Lo que se suma al color de un tramo; pueden ir varias juntas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Decorations(u8);

impl Decorations {
    pub const STRONG: Self = Self(1);
    pub const EMPHASIS: Self = Self(1 << 1);
    pub const STRIKE: Self = Self(1 << 2);
    /// `==resaltado==`: lleva fondo.
    pub const MARK: Self = Self(1 << 3);
    /// Código inline: lleva fondo.
    pub const CODE: Self = Self(1 << 4);

    #[must_use]
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// De qué es el texto, que decide su color.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Role {
    #[default]
    Text,
    /// Los marcadores de la sintaxis: `#`, `**`, `[[`, `` ` ``, `>`, `\`.
    Markup,
    Heading,
    /// El texto de un link markdown a una nota o archivo del vault.
    Link,
    /// El texto de un link markdown que sale del vault.
    Url,
    Wikilink,
    Embed,
    Tag,
    Code,
    Quote,
    ListMarker,
    Checkbox,
    /// El texto de una tarea marcada.
    TaskDone,
    Comment,
    BlockId,
    Frontmatter,
    FrontmatterKey,
    /// El lenguaje tras la cerca de un bloque de código.
    FenceInfo,
    /// Dentro de un bloque de código de un lenguaje conocido.
    Token(Token),
    /// El LaTeX de una fórmula, sin sus `$`.
    Math,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Token {
    Keyword,
    String,
    Number,
    Comment,
}

/// Lo que el live preview (paso 2) hace con un tramo de sintaxis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Conceal {
    /// Se oculta: `**`, `#` de un heading, los backticks del código inline.
    Hide,
    /// Lo que no es el texto de un link: `[[`, `destino|`, `](url)`. Lleva el
    /// número del link entre los de su línea, para ocultarlo entero o nada;
    /// cuenta también los que salen del vault, que no están en
    /// [`LineStyle::links`].
    Link(usize),
    /// Los delimitadores de un embed, `![[…]]` o `![…](…)`.
    Embed,
    /// El `-`, `*` o `+` de un ítem se ve como viñeta.
    Bullet,
    /// `[ ]` o `[x]` se ve como casilla.
    Checkbox { checked: bool },
    /// Cada `>` de una cita se ve como una barra.
    QuoteBar,
    /// Una regla horizontal se ve como una línea.
    Rule,
    /// El LaTeX de una fórmula de una sola línea: el tramo, con sus `$`,
    /// se reemplaza por la fórmula compuesta ([`MathSpot`]). Un bloque de
    /// varias líneas no se reemplaza: su fórmula va debajo de su cierre.
    Math { display: bool },
}

/// Una fórmula que se compone en una línea.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MathSpot {
    /// Lo que ocupa en la línea, con sus `$`. En la línea que cierra un
    /// bloque de varias líneas, hasta su `$$`.
    pub range: Range<usize>,
    /// El LaTeX, sin los `$`; el de todas las líneas de un bloque.
    pub latex: String,
    /// `$$…$$`: se compone como bloque, con los operadores grandes.
    pub display: bool,
    pub place: MathPlace,
}

/// Dónde va una fórmula compuesta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MathPlace {
    /// Reemplaza su tramo, alineada con el texto de la línea.
    Inline,
    /// Una `$…$` que es lo único de su línea: como `Inline`, pero partida en
    /// filas se compone igual, sobre todas ellas.
    InlineAlone,
    /// Un bloque `$$…$$` que es lo único de su línea: la reemplaza entera,
    /// centrado, también si su fuente se parte en filas.
    Alone,
    /// Un bloque de varias líneas que abrió `above` líneas arriba: va
    /// debajo de la línea que lo cierra, centrado, y su fuente se sigue
    /// viendo.
    Below { above: usize },
}

impl MathSpot {
    /// Si va debajo de la línea en vez de reemplazar su tramo.
    #[must_use]
    pub fn below(&self) -> bool {
        matches!(self.place, MathPlace::Below { .. })
    }

    /// Si es lo único de su línea: partida en filas se compone sobre ellas,
    /// porque no deja huecos entre texto.
    #[must_use]
    pub fn fills_line(&self) -> bool {
        matches!(self.place, MathPlace::Alone | MathPlace::InlineAlone)
    }
}

/// Un link de una línea: dónde está y a qué apunta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkSpot {
    /// Todo el link, en bytes desde el inicio de la línea.
    pub range: Range<usize>,
    /// El destino como lo resuelve el vault (`Link::target_text`); vacío si
    /// apunta a la misma nota (`[[#Heading]]`).
    pub target: String,
    pub embed: bool,
}
