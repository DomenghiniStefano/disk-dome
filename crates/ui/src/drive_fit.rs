//! Where the drive tabs go in their bar (`crates/ui/ui/components/drive-tabs.slint`, its header), from the widths each
//! tab measures (`TabSize`): every tab whole when they fit; else the labels give way whole, the widest tab's first,
//! then folder and network names down to their narrowest, so the bar shrinks evenly as Edge's and Terminal's do; past
//! that the tabs that do not fit leave the bar for its «⋯» menu, the current one always shown; and where a dragged tab
//! lands. Slint has no loops: `DriveNav.fit` and `DriveNav.drop-index` answer here.

use slint::{Model, ModelExt, ModelRc, VecModel};

use crate::generated::{TabFit, TabPlace, TabRoom, TabSize};
use crate::to_int;

/// The halvings of the search for the widest cap: far below a pixel for any bar.
const SEARCH_STEPS: u32 = 32;

/// The rows a binding reads, each one tracked: a tab that measures itself again lays the bar out again, an operation
/// that advances counts again (`operations`).
pub fn tracked<T: Clone + 'static>(rows: &ModelRc<T>) -> Vec<T> {
    rows.model_tracker().track_row_count_changes();
    (0..rows.row_count())
        .filter_map(|row| rows.row_data_tracked(row))
        .collect()
}

/// An empty place per tab, for each tab to write its sizes in.
pub fn slots(count: i32) -> ModelRc<TabSize> {
    let count = usize::try_from(count).unwrap_or(0);
    ModelRc::new(VecModel::from(vec![TabSize::default(); count]))
}

/// Tabs `gap` apart take their widths and the gaps between them.
fn span(widths: impl Iterator<Item = f32>, gap: f32) -> f32 {
    let (sum, count) = widths.fold((0.0, 0u32), |(sum, count), width| (sum + width, count + 1));
    sum + gap * count.saturating_sub(1) as f32
}

/// The bar's least and full room: Start, the widest other tab at its narrowest and the «⋯», `gap` apart; every tab
/// whole.
pub fn room(sizes: &[TabSize], gap: f32, more: f32) -> TabRoom {
    let start = sizes.first().map_or(0.0, |size| size.least);
    let widest = sizes
        .iter()
        .skip(1)
        .map(|size| size.least)
        .fold(0.0, f32::max);
    let least = if sizes.len() > 1 {
        start + gap + widest + gap + more
    } else {
        start
    };
    TabRoom {
        least,
        full: span(sizes.iter().map(|size| size.full), gap),
    }
}

/// A tab's width under `cap`, and whether its label shows: whole when the whole tab fits under it, else without its
/// label, its name cut toward its narrowest.
fn width_under(size: &TabSize, cap: f32) -> (f32, bool) {
    if size.full <= cap {
        (size.full, true)
    } else {
        (cap.min(size.bare).max(size.least), false)
    }
}

/// Which tabs show: all when they fit at their narrowest; else the current one and, from the first on, the tabs that
/// still fit beside it with the «⋯» after them. Returns the room left for the shown tabs themselves.
fn shown(sizes: &[TabSize], room: f32, current: usize, gap: f32, more: f32) -> (Vec<bool>, f32) {
    if span(sizes.iter().map(|size| size.least), gap) <= room {
        return (vec![true; sizes.len()], room);
    }
    let room = room - gap - more;
    let mut shown = vec![false; sizes.len()];
    let mut used = sizes[current].least;
    shown[current] = true;
    for (at, size) in sizes.iter().enumerate().filter(|&(at, _)| at != current) {
        if used + gap + size.least > room {
            break;
        }
        used += gap + size.least;
        shown[at] = true;
    }
    (shown, room)
}

/// The tabs laid out in `room` (see the module's comment).
pub fn fit(sizes: &[TabSize], room: f32, current: i32, gap: f32, more: f32) -> TabFit {
    let Some(last) = sizes.len().checked_sub(1) else {
        return TabFit::default();
    };
    let current = usize::try_from(current).unwrap_or(0).min(last);
    let (shown, room) = shown(sizes, room, current, gap, more);
    let picked: Vec<&TabSize> = sizes
        .iter()
        .zip(&shown)
        .filter(|(_, on)| **on)
        .map(|(size, _)| size)
        .collect();
    let total = |cap: f32| span(picked.iter().map(|size| width_under(size, cap).0), gap);
    let widest = picked.iter().map(|size| size.full).fold(0.0, f32::max);
    // The widest cap whose tabs fit: the total only grows with the cap, so halving finds it.
    let cap = if total(widest) <= room {
        widest
    } else {
        let (mut low, mut high) = (0.0, widest);
        for _ in 0..SEARCH_STEPS {
            let middle = (low + high) / 2.0;
            if total(middle) <= room {
                low = middle;
            } else {
                high = middle;
            }
        }
        low
    };
    let mut x = 0.0;
    let mut end = 0.0;
    let places = sizes
        .iter()
        .zip(&shown)
        .map(|(size, &on)| {
            if !on {
                return TabPlace::default();
            }
            let (width, labelled) = width_under(size, cap);
            let place = TabPlace {
                x,
                width,
                shown: true,
                labelled,
            };
            end = x + width;
            x = end + gap;
            place
        })
        .collect::<Vec<_>>();
    TabFit {
        places: ModelRc::new(VecModel::from(places)),
        end,
        overflowing: shown.iter().any(|&on| !on),
    }
}

/// Where the tab dragged from `from` lands, its middle at `centre`: the farthest shown tab whose middle it has passed,
/// on either side, Start (0) never; `from` itself when it has passed none.
pub fn drop_index(places: &[TabPlace], from: i32, centre: f32) -> i32 {
    let middle = |place: &TabPlace| place.x + place.width / 2.0;
    places
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, place)| place.shown)
        .map(|(at, place)| (to_int(at), middle(place)))
        .fold(from, |to, (at, mid)| {
            if at < from && centre < mid {
                to.min(at)
            } else if at > from && centre > mid {
                to.max(at)
            } else {
                to
            }
        })
}

#[cfg(test)]
mod tests {
    use super::{drop_index, fit, room};
    use crate::generated::{TabPlace, TabSize};
    use slint::Model;

    const GAP: f32 = 2.0;
    const MORE: f32 = 24.0;

    /// A tab with a label (`full` > `bare`), or a drive's without one.
    fn tab(full: f32, bare: f32) -> TabSize {
        TabSize {
            full,
            bare,
            least: bare,
        }
    }

    /// A folder tab: no label, its name cut down to `least`.
    fn folder(bare: f32, least: f32) -> TabSize {
        TabSize {
            full: bare,
            bare,
            least,
        }
    }

    /// Start, C: «Windows», D: «Dati», E: with a long label, a folder.
    fn bar() -> Vec<TabSize> {
        vec![
            tab(70.0, 70.0),
            tab(130.0, 70.0),
            tab(110.0, 70.0),
            tab(300.0, 70.0),
            folder(120.0, 80.0),
        ]
    }

    fn places(sizes: &[TabSize], room: f32, current: i32) -> Vec<TabPlace> {
        fit(sizes, room, current, GAP, MORE).places.iter().collect()
    }

    fn widths(places: &[TabPlace]) -> Vec<f32> {
        places.iter().map(|place| place.width).collect()
    }

    #[test]
    fn with_room_every_tab_is_whole_and_in_order() {
        let sizes = bar();
        let fitted = fit(&sizes, 1000.0, 1, GAP, MORE);
        let places: Vec<TabPlace> = fitted.places.iter().collect();
        assert_eq!(widths(&places), [70.0, 130.0, 110.0, 300.0, 120.0]);
        assert!(places.iter().all(|place| place.shown && place.labelled));
        assert_eq!(places[1].x, 72.0);
        assert_eq!(fitted.end, 70.0 + 130.0 + 110.0 + 300.0 + 120.0 + 4.0 * GAP);
        assert!(!fitted.overflowing);
    }

    #[test]
    fn the_widest_tab_gives_its_label_first_and_whole() {
        // 70 + 130 + 110 + 300 + 120 + 8 = 738: 600 is short of 138, which E:'s label alone gives back.
        let places = places(&bar(), 600.0, 1);
        assert!(!places[3].labelled, "E:, the widest, gives its label first");
        assert_eq!(places[3].width, 70.0, "and the whole of it, not cut to «…»");
        assert!(
            places[1].labelled && places[2].labelled,
            "C: and D: keep theirs"
        );
        assert_eq!(
            places[4].width, 120.0,
            "the folder's name stays whole while labels can give way"
        );
    }

    #[test]
    fn after_the_labels_folder_names_are_cut_down_to_their_narrowest() {
        // Without labels the bar is 70 × 4 + 120 + 8 = 408; at 380 the folder is cut to 92.
        let places = places(&bar(), 380.0, 1);
        assert!(places.iter().all(|place| place.shown));
        assert!(
            places[1..4].iter().all(|place| !place.labelled),
            "no label shows"
        );
        assert_eq!(widths(&places)[..4], [70.0; 4]);
        assert!((places[4].width - 92.0).abs() < 0.01, "{}", places[4].width);
    }

    #[test]
    fn past_the_narrowest_the_tabs_that_do_not_fit_leave_for_the_more_menu() {
        // At their narrowest the tabs take 70 × 4 + 80 + 8 = 368. In 260 the «⋯» (24 + 2) leaves 234: Start, the
        // current folder and one more tab.
        let fitted = fit(&bar(), 260.0, 4, GAP, MORE);
        let places: Vec<TabPlace> = fitted.places.iter().collect();
        assert!(fitted.overflowing);
        assert_eq!(
            places.iter().map(|place| place.shown).collect::<Vec<_>>(),
            [true, true, false, false, true],
            "Start, C:, and the current tab, whole"
        );
        let shown: Vec<&TabPlace> = places.iter().filter(|place| place.shown).collect();
        assert!(
            fitted.end <= 260.0 - MORE - GAP,
            "the tabs end before the «⋯»"
        );
        assert_eq!(
            shown[2].x,
            shown[1].x + shown[1].width + GAP,
            "no gap where a tab left"
        );
    }

    #[test]
    fn the_room_asked_is_start_the_widest_narrowest_tab_and_the_more_menu() {
        let asked = room(&bar(), GAP, MORE);
        assert_eq!(asked.least, 70.0 + GAP + 80.0 + GAP + MORE);
        assert_eq!(asked.full, 738.0);
    }

    #[test]
    fn a_dragged_tab_lands_past_the_middles_it_crosses_and_never_before_start() {
        // Start 0..70, C: 72..202 (middle 137), D: 204..314 (259), E: 316..616 (466), the folder 618..738 (678).
        let places = places(&bar(), 1000.0, 1);
        assert_eq!(drop_index(&places, 1, 137.0), 1, "in its own place");
        assert_eq!(drop_index(&places, 1, 258.0), 1, "short of D:'s middle");
        assert_eq!(drop_index(&places, 1, 260.0), 2, "past D:'s middle");
        assert_eq!(drop_index(&places, 1, 700.0), 4, "past every middle");
        assert_eq!(drop_index(&places, 4, 260.0), 3, "back past E:'s middle");
        assert_eq!(drop_index(&places, 4, 0.0), 1, "never before Start");
        let hidden: Vec<TabPlace> = places
            .iter()
            .enumerate()
            .map(|(at, place)| TabPlace {
                shown: at != 2,
                ..place.clone()
            })
            .collect();
        assert_eq!(
            drop_index(&hidden, 1, 300.0),
            1,
            "a hidden tab is not crossed"
        );
    }
}
