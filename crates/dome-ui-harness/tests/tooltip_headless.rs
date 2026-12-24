//! The Tooltip off screen (`crates/dome-ui/ui/components/tooltip/tooltip.slint`), on its test window
//! `KitTooltipHarness`: the rest delay, an icon-only button saying its label, the pointer leaving closing it, the
//! skip delay from one tooltip to the next, keyboard focus showing it at once and the focus leaving closing it, Esc
//! and a press putting it away, a disabled button saying why, and a scroll closing the open tooltip.
//!
//! `DISKDOME_KIT_SHOTS=<folder>` also saves the tooltips near both corners, for a look.

use std::path::PathBuf;
use std::time::Duration;

use dome_ui_harness::design_system;
use dome_ui_harness::generated::KitTooltipHarness;
use dome_ui_headless::Headless;
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// Past `Motion.tooltip-delay` (500 ms), with a margin for a busy CI machine.
const AFTER_DELAY: Duration = Duration::from_millis(700);
/// Well inside the delay: nothing may show yet.
const BEFORE_DELAY: Duration = Duration::from_millis(150);
/// Past `Motion.tooltip-skip` (300 ms): the next tooltip waits again.
const COOLED: Duration = Duration::from_millis(500);
/// Inside a button, away from its edges.
const INSET: f32 = 6.0;
/// A point over the background, where nothing reacts.
const NOWHERE: (f32, f32) = (480.0, 300.0);

fn save_shot(headless: &Headless, name: &str) {
    let Some(folder) = std::env::var_os("DISKDOME_KIT_SHOTS") else {
        return;
    };
    let path = PathBuf::from(folder).join(format!("tooltip-{name}.bmp"));
    std::fs::write(&path, headless.bmp()).expect("the shots folder is writable");
}

/// Waits, then lets the timers run and draws.
fn after(headless: &mut Headless, wait: Duration) {
    headless.advance(wait);
    settle(headless);
}

/// Two turns of the loop, as a running event loop would give: a timer or a change handler opens the popup in one,
/// its `is-open` is seen in the next.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

/// One test: the headless platform is installed once per thread.
#[test]
fn tooltips_open_after_the_delay_and_close_as_they_should() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTooltipHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    let middle = harness.get_button_height() / 2.0;
    let second = harness.get_second_x() + INSET;

    // The pointer rests on the icon button, which has no `tooltip`: nothing at first, its label after the delay.
    headless.hover(INSET, middle);
    after(&mut headless, BEFORE_DELAY);
    assert!(!harness.get_first_shown(), "no tooltip before the delay");
    after(&mut headless, AFTER_DELAY);
    assert!(
        harness.get_first_shown(),
        "an icon-only button says its label after the delay"
    );
    save_shot(&headless, "icon-button");

    // The pointer leaves: it closes. Onto the next button within the skip delay: it opens without waiting.
    headless.hover(NOWHERE.0, NOWHERE.1);
    settle(&mut headless);
    assert!(!harness.get_first_shown(), "leaving closes the tooltip");
    headless.hover(second, middle);
    settle(&mut headless);
    assert!(
        harness.get_second_shown(),
        "the next tooltip skips the delay"
    );

    // A press puts it away while the pointer stays.
    headless.click(second, middle);
    settle(&mut headless);
    assert!(!harness.get_second_shown(), "a press closes the tooltip");

    // Away long enough, the delay applies again.
    headless.hover(NOWHERE.0, NOWHERE.1);
    after(&mut headless, COOLED);
    headless.hover(second, middle);
    after(&mut headless, BEFORE_DELAY);
    assert!(
        !harness.get_second_shown(),
        "after a pause the delay applies again"
    );
    headless.hover(NOWHERE.0, NOWHERE.1);
    after(&mut headless, COOLED);

    // The click left the focus on Export. Keyboard focus shows a tooltip at once: Shift+Tab to the icon button.
    headless.press_key(Key::Backtab);
    settle(&mut headless);
    assert!(
        harness.get_first_shown(),
        "keyboard focus shows the tooltip at once"
    );
    // The focus moves on to Export, then to Plain, which has nothing to say: the focus leaving closes it.
    headless.press_key(Key::Tab);
    settle(&mut headless);
    assert!(
        !harness.get_first_shown() && harness.get_second_shown(),
        "the tooltip of the button the focus reached replaces the one it left"
    );
    headless.press_key(Key::Tab);
    settle(&mut headless);
    assert!(
        !harness.get_second_shown(),
        "the focus leaving closes the tooltip"
    );
    // Back on Export it shows again; Esc puts it away.
    headless.press_key(Key::Backtab);
    settle(&mut headless);
    assert!(harness.get_second_shown());
    headless.press_key(Key::Escape);
    settle(&mut headless);
    assert!(
        !harness.get_first_shown() && !harness.get_second_shown(),
        "Esc puts the tooltip away"
    );

    // A disabled button in the far corner says why, above itself and inside the window.
    headless.click(NOWHERE.0, NOWHERE.1);
    after(&mut headless, COOLED);
    headless.hover(harness.get_far_x() + INSET, harness.get_far_y() + middle);
    after(&mut headless, AFTER_DELAY);
    assert!(
        harness.get_far_shown(),
        "a disabled button's tooltip shows its reason"
    );
    save_shot(&headless, "disabled-far-corner");
}

/// A small turn of the wheel: the list moves under the resting pointer, which stays on the button.
const NOTCH: f32 = 3.0;
const BURST: u32 = 3;

/// A scroll that moves the control closes its open tooltip at once (decision for card 123); resting there brings it
/// back only after the pointer leaves and returns, and then after the full delay.
#[test]
fn a_scroll_closes_the_open_tooltip() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitTooltipHarness::new().expect("the harness compiles");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    headless.frame();
    let point = (
        INSET,
        harness.get_scrolled_y() + harness.get_button_height() / 2.0,
    );

    headless.hover(point.0, point.1);
    after(&mut headless, AFTER_DELAY);
    assert!(
        harness.get_scrolled_shown(),
        "the tooltip shows after the delay"
    );

    // The first notch of the wheel moves the list, and the tooltip goes with that very notch.
    headless.wheel_burst(point.0, point.1, -NOTCH, 1);
    settle(&mut headless);
    assert!(
        harness.get_scroller_content_y() < 0.0,
        "the wheel scrolls the list"
    );
    assert!(
        !harness.get_scrolled_shown(),
        "a scroll that moves the control closes its tooltip"
    );
    // The rest of the burst, then a rest with the pointer still on the button: it does not come back.
    headless.wheel_burst(point.0, point.1, -NOTCH, BURST - 1);
    after(&mut headless, AFTER_DELAY);
    assert!(
        !harness.get_scrolled_shown(),
        "resting after a scroll does not bring the tooltip back"
    );

    // The pointer leaves and returns: the full delay again, not the skip delay of a tooltip just closed.
    headless.hover(NOWHERE.0, NOWHERE.1);
    settle(&mut headless);
    headless.hover(point.0, point.1);
    after(&mut headless, BEFORE_DELAY);
    assert!(
        !harness.get_scrolled_shown(),
        "after a scroll the next tooltip waits the full delay"
    );
    after(&mut headless, AFTER_DELAY);
    assert!(
        harness.get_scrolled_shown(),
        "back on the button, the tooltip shows after the delay"
    );
}
