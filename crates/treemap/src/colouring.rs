//! What the map's data is coloured by: the file's category or its age (`docs/screens.md` § 4.5 «Colours: Age»), and
//! the colours each choice needs, handed in by the interface from the tokens.

use crate::render::Palette;

/// Number of age buckets, the length of an [`AgeRamp`] (`docs/slint.md` › Colour «Data: age»).
pub const AGES: usize = 6;

const DAY: u32 = 86_400;
/// The upper edge of every age bucket but the oldest, in seconds before now: 7 days, 1 month, 6 months, 1 year,
/// 3 years (`docs/slint.md` › Colour «Data: age»). A month counts 30 days and a year 365, as the written filter
/// `age:` counts them.
const AGE_EDGES: [u32; AGES - 1] = [7 * DAY, 30 * DAY, 180 * DAY, 365 * DAY, 3 * 365 * DAY];

/// The map's «Colours» choice (§ 4.4 options menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Colouring {
    /// By the file's category, and its extension's shade.
    Category,
    /// By the age bucket of the last-modified date, counted back from `now` (Unix seconds, as `Tree::mtime`).
    Age { now: u32 },
}

/// The age ramp, `0xRRGGBB`, newest bucket first: `Data.age` of `d7`, `m1`, `m6`, `y1`, `y3`, `older`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgeRamp(pub [u32; AGES]);

/// The age bucket of a date `mtime` at `now`, both Unix seconds: 0 (within 7 days) to 5 (older than 3 years). An
/// edge belongs to the newer bucket; a date after `now` (a clock set wrong) is the newest.
pub fn age_bucket(mtime: u32, now: u32) -> usize {
    let age = now.saturating_sub(mtime);
    AGE_EDGES.partition_point(|&edge| age > edge)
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

#[cfg(test)]
mod tests {
    use super::{DAY, age_bucket};

    /// 2026-12-27 00:00 UTC.
    const NOW: u32 = 1_798_329_600;

    #[test]
    fn a_date_falls_in_its_age_bucket_and_an_edge_in_the_newer() {
        let ago = |days: u32| NOW - days * DAY;
        let cases = [
            (NOW, 0),
            (ago(7), 0),
            (ago(7) - 1, 1),
            (ago(30), 1),
            (ago(31), 2),
            (ago(180), 2),
            (ago(181), 3),
            (ago(365), 3),
            (ago(366), 4),
            (ago(3 * 365), 4),
            (ago(3 * 365) - 1, 5),
            (0, 5),
        ];
        for (mtime, bucket) in cases {
            assert_eq!(age_bucket(mtime, NOW), bucket, "{} days ago", (NOW - mtime) / DAY);
        }
        assert_eq!(age_bucket(NOW + DAY, NOW), 0, "a date in the future is recent");
    }
}
