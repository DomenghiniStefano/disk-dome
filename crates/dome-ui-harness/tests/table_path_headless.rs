//! The Table's `path` column off screen (`crates/dome-ui/ui/components/table/table-cell.slint`, § 4.9's Folder), on its
//! test window `KitTablePathHarness`: a folder that fits is shown whole; one too long for its cell keeps its start and
//! its end around «…», and keeps less of them as the column narrows.

use dome_ui_harness::design_system;
use dome_ui_harness::generated::KitTablePathHarness;
use dome_ui_headless::Headless;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::ComponentHandle;

/// Wider than the window of the other tests, so the long folder fits whole in the wide table whatever font draws it.
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 600;
/// The harness's margin (`space-48`) and Name (`column-name`).
const MARGIN: f32 = 48.0;
const NAME: f32 = 300.0;
/// The table's widths: the Folder takes what the Name leaves (880, 380, 260 px).
const WIDE: f32 = 1180.0;
const NARROW: f32 = 680.0;
const NARROWER: f32 = 560.0;
/// What a cut path keeps of its start and of its end at least, in characters, at the narrowest width.
const KEPT: usize = 4;
const ELLIPSIS: char = '…';

/// Two turns of the loop: a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

/// The text the folder cell of a row shows: the `Label` a screen reader reads (the measures are hidden from it) whose
/// text starts like that folder.
fn shown(harness: &KitTablePathHarness, folder: &str) -> String {
    let start: String = folder.chars().take(KEPT).collect();
    let texts: Vec<String> = ElementHandle::find_by_element_type_name(harness, "Label")
        .filter(|label| label.accessible_role() == Some(AccessibleRole::Text))
        .filter_map(|label| label.accessible_label())
        .map(|text| text.to_string())
        .filter(|text| text.starts_with(&start))
        .collect();
    assert_eq!(texts.len(), 1, "one cell shows {folder}: {texts:?}");
    texts[0].clone()
}

/// One test: the headless platform is installed once per thread.
#[test]
fn a_path_too_long_for_its_cell_keeps_its_start_and_its_end() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTablePathHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    assert_eq!(
        (harness.get_margin(), harness.get_name_width()),
        (MARGIN, NAME)
    );
    let (short, long) = (
        harness.get_short_folder().to_string(),
        harness.get_long_folder().to_string(),
    );
    harness.set_table_width(WIDE);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    assert_eq!(
        shown(&harness, &short),
        short,
        "a folder that fits is whole"
    );
    assert_eq!(
        shown(&harness, &long),
        long,
        "in a wide column, the long one too"
    );

    harness.set_table_width(NARROW);
    settle(&mut headless);
    let narrow = shown(&harness, &long);
    assert_eq!(
        shown(&harness, &short),
        short,
        "the short folder still fits"
    );
    let tail: String = long.chars().skip(long.chars().count() - KEPT).collect();
    assert!(
        narrow.contains(ELLIPSIS) && !narrow.ends_with(ELLIPSIS) && narrow.ends_with(&tail),
        "cut in the middle, its end kept: {narrow}"
    );
    assert!(
        narrow.chars().count() < long.chars().count(),
        "shorter than the whole: {narrow}"
    );

    harness.set_table_width(NARROWER);
    settle(&mut headless);
    let narrower = shown(&harness, &long);
    assert!(
        narrower.contains(ELLIPSIS) && narrower.ends_with(&tail),
        "still cut in the middle: {narrower}"
    );
    assert!(
        narrower.chars().count() < narrow.chars().count(),
        "a narrower column keeps less: {narrower} after {narrow}"
    );
}
