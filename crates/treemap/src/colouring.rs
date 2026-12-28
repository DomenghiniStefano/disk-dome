//! What the map's data is coloured by: the file's category or its age (`docs/screens.md` § 4.5 «Colours: Age»), and
//! the colours each choice needs, handed in by the interface from the tokens. The age buckets are core's
//! (`diskdome_core::age`), the same the side panel and the Timeline count.

pub use diskdome_core::{AGES, age_bucket};

use crate::render::Palette;

/// The map's «Colours» choice (§ 4.4 options menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Colouring {
    /// By the file's category, and its extension's shade.
    Category,
    /// By the age bucket of the last-modified date, counted back from `now` (Unix seconds, as `Tree::mtime`).
    Age { now: u32 },
}

/// The colours of «Colours: Age», `0xRRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgeRamp {
    /// Newest bucket first: `Data.age` of `d7`, `m1`, `m6`, `y1`, `y3`, `older`.
    pub ages: [u32; AGES],
    /// A file with no date (`mtime` 0) has no age: in no bucket, it is painted in this neutral colour.
    pub undated: u32,
}

/// What the data is painted with: the [`Colouring`] chosen, with the colours it needs.
#[derive(Debug, Clone, Copy)]
pub enum Fill<'a> {
    Category(&'a Palette),
    Age { now: u32, ramp: &'a AgeRamp },
}

impl<'a> Fill<'a> {
    /// The fill of `colouring`: the palette for categories, the ramp for ages.
    pub fn new(colouring: Colouring, palette: &'a Palette, ramp: &'a AgeRamp) -> Self {
        match colouring {
            Colouring::Category => Fill::Category(palette),
            Colouring::Age { now } => Fill::Age { now, ramp },
        }
    }
}
