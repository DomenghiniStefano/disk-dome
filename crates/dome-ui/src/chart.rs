//! The charts' geometry Slint cannot compute, since its functions have no loops
//! (`crates/dome-ui/ui/components/chart/chart-path.slint`): the tallest bar a bar chart scales to, where each segment of
//! a stacked bar starts and how wide it is, and the line of a sparkline. Pure functions; `chart_path!` wires them to an
//! app's `ChartPath` global.

/// The tallest of `values`: 0 with none, with every value 0 or below, or for a value that is not a number.
pub fn highest(values: impl Iterator<Item = f32>) -> f32 {
    values.fold(0.0, f32::max)
}

/// Where each segment of a stacked bar `width` wide starts and how wide it is, `(x, width)` in whole pixels, with `gap`
/// between two segments drawn. A segment's width is its share of the sum of the values; a value of 0 or below, or not
/// a number, takes no width and no gap. A segment above 0 is at least 1 px wide, so it can be seen and clicked; a gap
/// beside such a sliver may then be 1 px short, or gone at the bar's end. Nothing to share (no value above 0, or no
/// room) gives every segment a width of 0 at x = 0.
pub fn spans(values: &[f32], width: f32, gap: f32) -> Vec<(f32, f32)> {
    let drawn = |value: &f32| value.is_finite() && *value > 0.0;
    let count = values.iter().filter(|value| drawn(*value)).count();
    let total: f32 = values.iter().filter(|value| drawn(*value)).sum();
    let gaps = gap * count.saturating_sub(1) as f32;
    let room = width - gaps;
    if total <= 0.0 || room <= 0.0 {
        return vec![(0.0, 0.0); values.len()];
    }
    let mut before = 0.0;
    let mut gaps_before = 0.0;
    values
        .iter()
        .map(|value| {
            let start = (before / total * room).round() + gaps_before;
            if !drawn(value) {
                return (start.min(width), 0.0);
            }
            // A sliver at the far end still gets its pixel, taken from the gap before it.
            let start = start.min(width - 1.0).max(0.0);
            before += value;
            let end = ((before / total * room).round() + gaps_before)
                .max(start + 1.0)
                .min(width);
            gaps_before += gap;
            (start, (end - start).max(0.0))
        })
        .collect()
}

/// The `Path` commands of a sparkline `width` × `height` over `values`, in its own pixels (drawn with `fit: preserve`):
/// the values spread evenly from the left edge to the right one, the lowest at the bottom and the highest at the top,
/// `inset` inside every edge so a stroke as wide as twice `inset` is not cut. All values equal (one value too) draw a
/// flat line across the middle. No values, or no room, draw nothing. A value that is not a number is drawn as the
/// lowest.
pub fn sparkline(values: &[f32], width: f32, height: f32, inset: f32) -> String {
    let span_x = width - 2.0 * inset;
    let span_y = height - 2.0 * inset;
    if values.is_empty() || span_x <= 0.0 || span_y < 0.0 {
        return String::new();
    }
    let finite = values.iter().copied().filter(|value| value.is_finite());
    let low = finite.clone().fold(f32::INFINITY, f32::min);
    let high = finite.fold(f32::NEG_INFINITY, f32::max);
    let range = high - low;
    let y = |value: f32| {
        if range.is_nan() || range <= 0.0 {
            height / 2.0
        } else if value.is_finite() {
            inset + (high - value) / range * span_y
        } else {
            inset + span_y
        }
    };
    let points: Vec<(f32, f32)> = if values.len() == 1 {
        vec![(inset, y(values[0])), (width - inset, y(values[0]))]
    } else {
        let step = span_x / (values.len() - 1) as f32;
        values
            .iter()
            .enumerate()
            .map(|(index, value)| (inset + step * index as f32, y(*value)))
            .collect()
    };
    points
        .iter()
        .enumerate()
        .map(|(index, (x, y))| format!("{} {x:.2} {y:.2}", if index == 0 { "M" } else { "L" }))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Writes `pub fn install_chart_path(window)` in the calling module: it wires a window's `ChartPath` global
/// (`crates/dome-ui/ui/components/chart/chart-path.slint`) to [`crate::chart`], reading the models with tracking so a
/// chart is drawn again when a value changes:
///
/// ```ignore
/// use crate::generated::{ChartBar, ChartPath, ChartSegment, ChartSpan};
/// dome_ui::chart_path!(ChartPath, ChartBar, ChartSegment, ChartSpan);
/// ```
#[macro_export]
macro_rules! chart_path {
    ($path:ident, $bar:ident, $segment:ident, $span:ident) => {
        /// Wires the window's `ChartPath` global to `dome_ui::chart`.
        pub fn install_chart_path<'a, T>(window: &'a T)
        where
            T: slint::ComponentHandle,
            $path<'a>: slint::Global<'a, T>,
        {
            let path = window.global::<$path>();
            path.on_highest(|bars: slint::ModelRc<$bar>| {
                $crate::chart::highest(
                    $crate::model::tracked(&bars)
                        .into_iter()
                        .map(|bar| bar.value),
                )
            });
            path.on_spans(|segments: slint::ModelRc<$segment>, width, gap| {
                let values: Vec<f32> = $crate::model::tracked(&segments)
                    .into_iter()
                    .map(|segment| segment.value)
                    .collect();
                let spans: Vec<$span> = $crate::chart::spans(&values, width, gap)
                    .into_iter()
                    .map(|(x, width)| $span { x, width })
                    .collect();
                slint::ModelRc::new(slint::VecModel::from(spans))
            });
            path.on_sparkline(|values: slint::ModelRc<f32>, width, height, inset| {
                $crate::chart::sparkline(&$crate::model::tracked(&values), width, height, inset)
                    .into()
            });
        }
    };
}

#[cfg(test)]
mod tests {
    use super::{highest, spans, sparkline};

    #[test]
    fn the_tallest_bar_ignores_what_is_not_above_zero() {
        assert_eq!(highest([3.0, 9.5, 1.0].into_iter()), 9.5);
        assert_eq!(highest([-4.0, 0.0].into_iter()), 0.0);
        assert_eq!(highest([f32::NAN, 2.0].into_iter()), 2.0);
        assert_eq!(highest(std::iter::empty()), 0.0);
    }

    #[test]
    fn segments_share_the_width_minus_the_gaps() {
        // 103 px, two gaps of 1: 101 px shared 1 : 2 : 2 gives 20.2, 40.4, 40.4, rounded at their ends.
        assert_eq!(
            spans(&[1.0, 2.0, 2.0], 103.0, 1.0),
            vec![(0.0, 20.0), (21.0, 41.0), (63.0, 40.0)]
        );
    }

    #[test]
    fn a_segment_of_nothing_takes_no_width_and_no_gap() {
        assert_eq!(
            spans(&[1.0, 0.0, 1.0, -2.0, f32::NAN], 21.0, 1.0),
            vec![
                (0.0, 10.0),
                (11.0, 0.0),
                (11.0, 10.0),
                (21.0, 0.0),
                (21.0, 0.0)
            ]
        );
    }

    #[test]
    fn a_sliver_is_still_one_pixel_wide() {
        let drawn = spans(&[1000.0, 1.0], 100.0, 1.0);
        assert_eq!(drawn[1].1, 1.0, "a tiny share still shows");
        assert!(drawn[1].0 + drawn[1].1 <= 100.0, "and stays inside the bar");
    }

    #[test]
    fn nothing_to_share_draws_nothing() {
        assert_eq!(spans(&[0.0, 0.0], 100.0, 1.0), vec![(0.0, 0.0); 2]);
        assert_eq!(spans(&[1.0, 1.0], 0.0, 1.0), vec![(0.0, 0.0); 2]);
        assert!(spans(&[], 100.0, 1.0).is_empty());
    }

    #[test]
    fn a_sparkline_spans_its_box_inside_the_stroke() {
        // 100 × 20, inset 1: x from 1 to 99, the lowest at y 19 and the highest at y 1.
        assert_eq!(
            sparkline(&[0.0, 10.0, 5.0], 100.0, 20.0, 1.0),
            "M 1.00 19.00 L 50.00 1.00 L 99.00 10.00"
        );
    }

    #[test]
    fn equal_values_draw_a_flat_line_through_the_middle() {
        assert_eq!(
            sparkline(&[4.0, 4.0], 10.0, 20.0, 1.0),
            "M 1.00 10.00 L 9.00 10.00"
        );
        assert_eq!(
            sparkline(&[4.0], 10.0, 20.0, 1.0),
            "M 1.00 10.00 L 9.00 10.00"
        );
    }

    #[test]
    fn no_values_or_no_room_draw_nothing() {
        assert_eq!(sparkline(&[], 100.0, 20.0, 1.0), "");
        assert_eq!(sparkline(&[1.0, 2.0], 2.0, 20.0, 1.0), "");
    }
}
