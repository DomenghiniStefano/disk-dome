//! The widths a row's children hand over (`crates/dome-ui/ui/primitives/child-widths.slint`), which Slint cannot add
//! up itself since its functions have no loops: the breadcrumb's segments and the toolbar's items, each measured by
//! the Slint half. `child_widths!` wires them to an app's `ChildWidths` global. The breadcrumb's and the toolbar's
//! fits read the widths and test the room through it too (`widths`, `fits`).

/// Lengths from Slint's layout are floats: a row this close to its width still fits.
const FIT_TOLERANCE: f32 = 0.01;

/// The widths Slint measured, as plain numbers.
pub fn widths(widths: &slint::ModelRc<f32>) -> Vec<f32> {
    slint::Model::iter(widths).collect()
}

/// Whether a row `width` long fits in `available`.
pub(crate) fn fits(width: f32, available: f32) -> bool {
    width <= available + FIT_TOLERANCE
}

/// The first `count` widths, those missing (not yet measured) as 0.
pub(crate) fn padded(widths: &[f32], count: usize) -> Vec<f32> {
    (0..count)
        .map(|index| widths.get(index).copied().unwrap_or(0.0))
        .collect()
}

/// `widths` with the one at `index` set to `width`, grown with zeros to reach it. The Slint half keeps its widths with
/// it, one child at a time, as each one is measured.
pub fn with_width(widths: &[f32], index: i32, width: f32) -> Vec<f32> {
    let mut out = widths.to_vec();
    if let Ok(index) = usize::try_from(index) {
        if out.len() <= index {
            out.resize(index + 1, 0.0);
        }
        out[index] = width;
    }
    out
}

/// The first `count` children's width, every one shown: the row's preferred length.
pub fn total(widths: &[f32], count: usize) -> f32 {
    padded(widths, count).iter().sum()
}

/// Writes `pub fn install_child_widths(window)` in the calling module: it wires a window's `ChildWidths` global
/// (`crates/dome-ui/ui/primitives/child-widths.slint`) to [`crate::child_widths`], as [`crate::menu_nav!`] does for
/// menus:
///
/// ```ignore
/// use crate::generated::ChildWidths;
/// dome_ui::child_widths!(ChildWidths);
/// ```
#[macro_export]
macro_rules! child_widths {
    ($widths:ident) => {
        /// Wires the window's `ChildWidths` global to `dome_ui::child_widths`.
        pub fn install_child_widths<'a, T>(window: &'a T)
        where
            T: slint::ComponentHandle,
            $widths<'a>: slint::Global<'a, T>,
        {
            let global = window.global::<$widths>();
            global.on_with_width(|widths, index, width| {
                let widths = $crate::child_widths::with_width(
                    &$crate::child_widths::widths(&widths),
                    index,
                    width,
                );
                slint::ModelRc::new(slint::VecModel::from(widths))
            });
            global.on_total(|widths, count| {
                $crate::child_widths::total(
                    &$crate::child_widths::widths(&widths),
                    $crate::to_count(count),
                )
            });
            // Last: the children built before this call hand their widths over again.
            global.set_wired(true);
        }
    };
}

#[cfg(test)]
mod tests {
    use super::{total, with_width};

    #[test]
    fn the_total_adds_the_first_widths() {
        assert_eq!(total(&[10.0, 20.0, 30.0], 2), 30.0);
    }

    #[test]
    fn widths_not_yet_measured_count_as_nothing() {
        assert_eq!(total(&[10.0, 20.0], 4), 30.0);
    }

    #[test]
    fn a_width_is_kept_at_its_index() {
        assert_eq!(with_width(&[], 2, 5.0), vec![0.0, 0.0, 5.0]);
        assert_eq!(with_width(&[1.0, 2.0], 0, 7.0), vec![7.0, 2.0]);
        assert_eq!(with_width(&[1.0], -1, 7.0), vec![1.0]);
    }
}
