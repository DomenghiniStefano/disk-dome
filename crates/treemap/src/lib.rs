//! Treemap layout and rendering.
//!
//! Squarified layout over the data model, drawn by the CPU into a pixel buffer split across cores.
//! It is redrawn only on resize, zoom, rescan, theme, style or option change; rectangles under 2 px
//! are merged into their folder's remainder. The interface shows the buffer as an image (Slint
//! `SharedPixelBuffer`) and draws the hover, the selection, the folder headers' text and the names
//! on top. See `docs/architecture.md` and `docs/screens.md` § 4.4.
//!
//! The pipeline, each step with reusable buffers (nothing allocated per rectangle per frame):
//!
//! 1. [`Layout::compute`] lays the files of a [`MapSource`] out for a [`MapStyle`].
//! 2. [`Renderer::render_by`] draws the layout into `u32` pixels, by category or by age ([`Fill`]).
//! 3. [`NamePlacer::place`] chooses which rectangles get a name, and how big.
//!
//! The two other [`Shape`]s are layouts of their own, each laid out, drawn, hit and named by itself:
//! [`RingsLayout`] (a sunburst, its hover and selection drawn into the buffer) and [`LayersLayout`] (an icicle).

mod colouring;
mod geom;
mod layers;
mod layout;
mod names;
mod nav;
mod render;
mod rings;
mod source;
mod style;
#[cfg(test)]
mod testing;

pub use colouring::{AGES, AgeRamp, Colouring, Fill, age_bucket};
pub use geom::Rect;
pub use layers::{LayerItem, LayersLayout};
pub use layout::{Header, Layout, MapRect, RectKind};
pub use names::{Label, LabelMetrics, NamePlacer, NamesMode, Tier};
pub use nav::{Direction, neighbour};
pub use render::{Dim, Palette, Renderer, Shade, Theme, rgba};
pub use rings::{RINGS, RingArc, RingsLayout};
pub use source::{CoreSource, MapSource, SimpleTree};
pub use style::{LayoutOptions, MapStyle, Shape};

/// Number of file categories, the length of a [`Palette`] (`docs/slint.md` › Colour).
pub const CATEGORIES: usize = diskdome_core::FileCategory::ALL.len();
/// Shades of a category, the length of each row of a [`Palette`]: the side panel gives the largest extensions of a
/// category their own shade, and their rectangles take the same (`docs/slint.md` › Colour «Shades per extension»).
pub const SHADES: usize = Shade::ALL.len();
