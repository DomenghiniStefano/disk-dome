//! The map's drawing (`docs/screens.md` § 4.4, § 4.5): the layout in the shape chosen, the Rings' legend, the buffer with
//! what the highlight or the filters leave out dimmed, and the names placed on it.

use diskdome_core::FileCategory;
use diskdome_core::stats::Extension;
use diskdome_treemap::{
    Dim, Fill, Label, LabelMetrics, LayersLayout, LayoutOptions, MapRect, MapSource, NamesMode,
    Rect, RectKind, RingsLayout, Shape, Tier, age_bucket,
};
use slint::{Rgba8Pixel, SharedPixelBuffer, SharedString};

use super::{Colours, DriveRead, LegendRow, MapView, UNDATED, pixel_buffer, rect};
use crate::file_types::{Highlight, ui_category};
use crate::generated::{FileCategory as UiCategory, TreemapLabel, TreemapLabelTier};
use crate::table_cells::size_text;

impl MapView {
    /// Lays the zoom root out over the current size in the shape chosen and draws it. The rectangles take the style's
    /// layout and, at the drive's root, the free space beside the data (§ 4.4: zoomed into a folder it is not shown).
    pub fn draw(&mut self, colours: &Colours) -> SharedPixelBuffer<Rgba8Pixel> {
        let ((width, height), root) = (self.size, self.root());
        {
            let drive = self.drive.read();
            let options = self.options;
            match options.shape {
                Shape::Rectangles => {
                    let free_space = if root == drive.tree().root {
                        options.free_space
                    } else {
                        0
                    };
                    self.layout.compute(
                        &drive,
                        root,
                        width,
                        height,
                        &LayoutOptions {
                            free_space,
                            ..options.style.layout_options()
                        },
                    );
                }
                Shape::Rings => {
                    self.rings = RingsLayout::new(&drive, root, width, height, options.scale);
                }
                Shape::Layers => {
                    self.layers = LayersLayout::new(&drive, root, width, height, options.scale);
                }
            }
        }
        self.lay_legend();
        self.hover = None;
        self.placed = None;
        self.paint(colours)
    }

    /// The Rings' legend: the zoom root's level-1 arcs, largest first, a row each down the first band beside the disc,
    /// then the second, as many as fit; none in another shape, or where a band is narrower than a row worth drawing
    /// (owner's rule «no empty space»: the bands carry what the rings show).
    fn lay_legend(&mut self) {
        self.legend.clear();
        if self.options.shape != Shape::Rings {
            return;
        }
        let metrics = self.options.legend;
        let px = |length: f32| (length * self.options.scale).round() as i32;
        let (row, swatch, gap, pad, least) = (
            px(metrics.row),
            px(metrics.swatch),
            px(metrics.gap),
            px(metrics.pad),
            px(metrics.least),
        );
        if row <= 0 {
            return;
        }
        let disc = self.rings.disc();
        let (width, height) = (
            i32::try_from(self.size.0).unwrap_or(0),
            i32::try_from(self.size.1).unwrap_or(0),
        );
        let bands = if width > height {
            [
                Rect::new(0, 0, disc.x0, height),
                Rect::new(disc.x1, 0, width, height),
            ]
        } else {
            [
                Rect::new(0, 0, width, disc.y0),
                Rect::new(0, disc.y1, width, height),
            ]
        };
        let mut arcs = self
            .rings
            .arcs()
            .iter()
            .enumerate()
            .filter(|(_, arc)| arc.level == 1);
        for band in bands {
            let (x0, x1) = (band.x0 + pad, band.x1 - pad);
            if x1 - x0 < least {
                continue;
            }
            let mut y = band.y0 + pad;
            while y + row <= band.y1 - pad {
                let Some((k, arc)) = arcs.next() else {
                    return;
                };
                let top = y + (row - swatch) / 2;
                self.legend.push(LegendRow {
                    arc: k,
                    entry: arc.entry,
                    row: Rect::new(x0, y, x1, y + row),
                    swatch: Rect::new(x0, top, x0 + swatch, top + swatch),
                    text: Rect::new(x0 + swatch + gap, y, x1, y + row),
                });
                y += row;
            }
        }
    }

    /// Draws the layout in its shape, every item the side panel's highlight or the filters leave out blended toward
    /// `bg` (§ 4.4): the only place the buffer is made. One redraw however many files the highlight keeps (card 219).
    /// The Rings draw their outlines into it too: the selection, and the arc under the pointer or else the cursor's.
    pub fn paint(&mut self, colours: &Colours) -> SharedPixelBuffer<Rgba8Pixel> {
        let (width, height) = self.size;
        let kept = self.kept();
        let dim = kept.as_deref().map(|keep| Dim {
            keep,
            opacity: colours.dimmed,
        });
        self.age_ink = colours.age_ink;
        self.pixels.clear();
        self.pixels.resize(width as usize * height as usize, 0);
        let fill = Fill::new(self.colouring(), &colours.palette, &colours.ramp);
        match self.options.shape {
            Shape::Rectangles => self.renderer.render_by(
                &self.layout,
                self.options.style,
                &colours.theme,
                fill,
                dim.as_ref(),
                &mut self.pixels,
            ),
            Shape::Rings => {
                let outlined = self.outlined();
                self.rings.render(
                    &mut self.pixels,
                    &colours.theme,
                    fill,
                    dim.as_ref(),
                    outlined,
                    &self.selected,
                );
                self.painted = (self.selected.clone(), outlined);
                self.paint_legend(fill);
            }
            Shape::Layers => {
                self.layers
                    .render(&mut self.pixels, &colours.theme, fill, dim.as_ref());
            }
        }
        pixel_buffer(&self.pixels, width, height)
    }

    /// The legend's swatches, each in its arc's colour.
    fn paint_legend(&mut self, fill: Fill) {
        let width = self.size.0 as usize;
        for row in &self.legend {
            let colour = self.rings.colour(row.arc, fill);
            let s = row.swatch;
            for y in s.y0.max(0)..s.y1 {
                let start = y as usize * width;
                if let Some(line) = self
                    .pixels
                    .get_mut(start + s.x0.max(0) as usize..start + s.x1.max(0) as usize)
                {
                    line.fill(colour);
                }
            }
        }
    }

    /// The arc the Rings outline as the pointer's: the one under it, or else the keyboard cursor's.
    fn outlined(&self) -> Option<u32> {
        self.hover.map(|hit| hit.entry).or(self.cursor)
    }

    /// Whether the buffer's outlines no longer show the selection or the arc under the pointer (only the Rings draw them
    /// into it): the screen paints it again.
    pub fn outlines_stale(&self) -> bool {
        self.options.shape == Shape::Rings
            && (self.painted.0 != self.selected || self.painted.1 != self.outlined())
    }

    /// The names the layout has room for, at the screen's `scale` (the window's scale factor: the layout is in
    /// physical pixels, the names' sizes in logical ones, § 4.4), faded on the items the highlight dims. The rectangles'
    /// are placed again only when the layout (a resize, a zoom), the «Names» choice or the scale changed; a highlight
    /// reuses them. Under the Folders style every header gets its folder's name and size (§ 4.4). The Rings and the
    /// Layers name what their own rules say (§ 4.5, § 4.7); none with «Names: None», headers included; the Rings'
    /// legend names its arcs whatever the choice.
    pub fn labels(&mut self, scale: f32) -> Vec<TreemapLabel> {
        let kept = self.kept();
        let faded = |item: u32| {
            kept.as_ref()
                .is_some_and(|keep| !keep.get(item as usize).copied().unwrap_or(false))
        };
        let named = self.options.names != NamesMode::None;
        let drive = self.drive.read();
        match self.options.shape {
            Shape::Rectangles => {
                if self.placed != Some((self.options.names, scale)) {
                    self.placer.place(
                        &self.layout,
                        &drive,
                        self.options.names,
                        &LabelMetrics::at_scale(scale),
                    );
                    self.placed = Some((self.options.names, scale));
                }
                // Each frame is laid just before its header, in the same order: the name fades as its frame does.
                let metrics = LabelMetrics::at_scale(scale);
                let frames = (0u32..)
                    .zip(self.layout.rects())
                    .filter(|(_, r)| named && r.kind == RectKind::Frame)
                    .map(|(item, _)| item);
                let headers =
                    frames
                        .zip(self.layout.headers())
                        .map(|(item, header)| TreemapLabel {
                            text: SharedString::from(drive.name(header.entry)),
                            detail: SharedString::from(size_text(drive.size(header.entry) as f64)),
                            tier: TreemapLabelTier::Header,
                            category: UiCategory::Other,
                            rect: rect(header.text_rect(&metrics)),
                            folder: false,
                            faded: faded(item),
                        });
                self.placer
                    .labels()
                    .iter()
                    .map(|label| self.treemap_label(&drive, label, faded(label.item)))
                    .chain(headers)
                    .collect()
            }
            Shape::Rings => {
                let arcs = if named {
                    self.rings.labels()
                } else {
                    Vec::new()
                };
                arcs.iter()
                    .map(|label| self.treemap_label(&drive, label, faded(label.item)))
                    .chain(self.legend.iter().map(|row| TreemapLabel {
                        text: SharedString::from(drive.name(row.entry)),
                        detail: SharedString::from(size_text(drive.size(row.entry) as f64)),
                        tier: TreemapLabelTier::Header,
                        category: UiCategory::Other,
                        rect: rect(row.text),
                        folder: false,
                        faded: faded(u32::try_from(row.arc).unwrap_or(u32::MAX)),
                    }))
                    .collect()
            }
            Shape::Layers => {
                if !named {
                    return Vec::new();
                }
                self.layers
                    .labels()
                    .iter()
                    .map(|label| self.treemap_label(&drive, label, faded(label.item)))
                    .collect()
            }
        }
    }

    fn treemap_label(&self, drive: &DriveRead<'_>, label: &Label, faded: bool) -> TreemapLabel {
        // A folder drawn as one piece is named with the folder icon (§ 4.4 «Names»); the arcs and the layers are not.
        let (category, folder) = match self.options.shape {
            Shape::Rectangles => {
                let item = self.layout.rects().get(label.item as usize);
                (
                    item.map_or(0, |item| item.category),
                    item.is_some_and(|item| item.kind == RectKind::Piece),
                )
            }
            Shape::Rings | Shape::Layers => (drive.category(label.entry), false),
        };
        // The ink reads on the colour as drawn: the age's under «Colours: Age», the neutral colour's with no date.
        let ink = if self.options.by_age {
            age_of(drive.mtime(label.entry), self.drive.now())
                .map_or(UNDATED, |bucket| self.age_ink[bucket])
        } else {
            FileCategory::ALL
                .get(usize::from(category))
                .copied()
                .unwrap_or(FileCategory::Other)
        };
        let (tier, detail) = match label.tier {
            Tier::NameSize => (
                TreemapLabelTier::NameSize,
                size_text(drive.size(label.entry) as f64),
            ),
            Tier::Name => (TreemapLabelTier::Name, String::new()),
            Tier::Small => (TreemapLabelTier::Small, String::new()),
        };
        TreemapLabel {
            text: SharedString::from(drive.name(label.entry)),
            detail: SharedString::from(detail),
            tier,
            category: ui_category(ink),
            rect: rect(label.rect),
            folder,
            faded,
        }
    }

    /// Per item of the shape's layout, in its order, whether it keeps its colour: under the side panel's highlight the
    /// files of its extension, category or age (§ 4.4: choosing one there dims the rest), under the filters what passes
    /// them (§ 6.6), under both what both keep; none when nothing is highlighted or filtered.
    pub fn kept(&self) -> Option<Vec<bool>> {
        if self.highlight.is_none() && self.dim.is_none() {
            return None;
        }
        let drive = self.drive.read();
        let now = self.drive.now();
        let keeps = |entry: u32, file: bool, category: u8, mtime: u32| {
            let highlighted = self.highlight.is_none_or(|highlight| {
                file && covers(highlight, drive.name(entry), category, mtime, now)
            });
            highlighted && self.dim.as_ref().is_none_or(|dim| dim.passes(entry))
        };
        let item = |entry: u32| {
            keeps(
                entry,
                !drive.is_dir(entry),
                drive.category(entry),
                drive.mtime(entry),
            )
        };
        Some(match self.options.shape {
            Shape::Rectangles => self
                .layout
                .rects()
                .iter()
                .map(|r| keeps(r.entry, r.kind == RectKind::File, r.category, r.mtime))
                .collect(),
            Shape::Rings => self
                .rings
                .arcs()
                .iter()
                .map(|arc| item(arc.entry))
                .collect(),
            Shape::Layers => self
                .layers
                .items()
                .iter()
                .map(|layer| item(layer.entry))
                .collect(),
        })
    }

    /// Whether the file drawn as `r` is one of `highlight`'s: by its extension, the category its colour says and its age
    /// (none with no date).
    pub fn covered_by(&self, highlight: Highlight, r: &MapRect) -> bool {
        covers(
            highlight,
            self.drive.read().name(r.entry),
            r.category,
            r.mtime,
            self.drive.now(),
        )
    }
}

/// The age bucket of a file last modified at `mtime`, seen at `now`; none with no date (`mtime` 0), which «File ages»
/// leaves out (`diskdome_core::views::dates`) and the map paints in the neutral colour.
fn age_of(mtime: u32, now: u32) -> Option<usize> {
    (mtime != 0).then(|| age_bucket(mtime, now))
}

/// Whether the file named `name`, of the category its colour says and last modified at `mtime`, is one of
/// `highlight`'s, its age seen at `now`.
fn covers(highlight: Highlight, name: &str, category: u8, mtime: u32, now: u32) -> bool {
    FileCategory::ALL
        .get(usize::from(category))
        .is_some_and(|&category| {
            highlight.covers(&Extension::of(name), category, age_of(mtime, now))
        })
}
