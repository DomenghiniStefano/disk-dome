//! The ViewSwitch off screen (`crates/ui/ui/components/view-switch.slint`), on the test window `KitViewSwitchHarness`:
//! 22 px tall in Explore's 28 px bar (20 in compact); «Both» chosen first; a click chooses, the chosen segment in
//! `accent-soft` and a hovered one in `state-hover`, which differ; the arrows, Home and End
//! choose going round; Ctrl+Alt+1 / 2 / 3 choose from the window's content and the other chords pass on; a layout the
//! screen sets shows; a segment's tooltip shows on rest and at once from the keyboard; a screen reader hears a radio
//! group «Layout» of three radio buttons, the chosen one checked.

#![cfg(feature = "kit")]

use std::time::Duration;

use diskdome_ui::design_system;
use diskdome_ui::generated::{ExploreView, KitViewSwitchHarness, Size, Theme};
use dome_ui_headless::Headless;
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::ComponentHandle;
use slint::platform::Key;

const WIDTH: u32 = 960;
const HEIGHT: u32 = 600;
/// 22 px in Explore's bar (`bar-control`), 20 in compact (pending design).
const SWITCH_H: f32 = 22.0;
const SWITCH_H_COMPACT: f32 = 20.0;
/// `Size.segment-inset`: the frame around the segments.
const INSET: f32 = 2.0;
/// Inside a segment, past its rounded corner and off its centred content: a pixel of its own fill.
const FILL_PROBE: f32 = 4.0;
/// How far a translucent fill's pixel may be from its computed blend, per channel (the renderer rounds).
const BLEND_TOLERANCE: u8 = 2;
/// Past `Motion.fast` (90 ms), the segments' fade.
const AFTER_FADE: Duration = Duration::from_millis(150);
/// Past `Motion.tooltip-delay` (500 ms), with a margin for a busy CI machine.
const AFTER_DELAY: Duration = Duration::from_millis(700);

/// Two turns of the loop: a timer or a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

fn rgba(colour: slint::Color) -> [u8; 4] {
    [colour.red(), colour.green(), colour.blue(), colour.alpha()]
}

/// A translucent `colour` laid over an opaque `ground`, as the renderer blends it.
fn over(colour: slint::Color, ground: slint::Color) -> [u8; 4] {
    let alpha = u32::from(colour.alpha());
    let mix = |top: u8, under: u8| {
        u8::try_from((u32::from(top) * alpha + u32::from(under) * (255 - alpha)) / 255)
            .unwrap_or(u8::MAX)
    };
    [
        mix(colour.red(), ground.red()),
        mix(colour.green(), ground.green()),
        mix(colour.blue(), ground.blue()),
        255,
    ]
}

/// Whether two pixels are the same colour, give or take the renderer's rounding of a blend.
fn near(got: [u8; 4], want: [u8; 4]) -> bool {
    got.iter()
        .zip(want.iter())
        .all(|(got, want)| got.abs_diff(*want) <= BLEND_TOLERANCE)
}

/// One test: the headless platform is installed once per thread.
#[test]
fn view_switch_chooses_by_pointer_keys_and_shortcuts() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let harness = KitViewSwitchHarness::new().expect("the harness compiles");
    // The words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    design_system::install(&harness);
    harness.show().expect("the harness shows off screen");
    settle(&mut headless);

    assert_eq!(
        harness.get_switch_height(),
        SWITCH_H,
        "22 px in Explore's bar"
    );
    assert_eq!(
        harness.get_current(),
        ExploreView::Both,
        "«Both» is the default"
    );
    let at = harness.get_switch_at();
    let width = harness.get_switch_width();
    let middle_y = at.y + SWITCH_H / 2.0;
    let first_x = at.x + INSET + FILL_PROBE;
    let last_x = at.x + width - INSET - FILL_PROBE;
    let theme = harness.global::<Theme>();
    let frame = rgba(theme.get_control());
    let chosen = over(theme.get_accent_soft(), theme.get_control());
    let hovered = over(theme.get_state_hover(), theme.get_control());
    let fill =
        |headless: &Headless, x: f32| headless.pixel(x as usize, (at.y + INSET + 2.0) as usize);

    // A click on «Map» chooses it: its segment takes `accent-soft` over the frame's `control`, under the pointer too.
    headless.click(last_x, middle_y);
    headless.wait(AFTER_FADE);
    assert_eq!(harness.get_current(), ExploreView::Map);
    assert_eq!(harness.get_said(), "selected map");
    let got = fill(&headless, last_x);
    assert!(
        near(got, chosen),
        "the chosen segment is `accent-soft` ({got:?} against {chosen:?})"
    );
    assert_eq!(
        fill(&headless, first_x),
        frame,
        "the others have no fill of their own"
    );

    // Another segment under the pointer takes `state-hover`, which reads apart from the chosen one.
    headless.hover(first_x, middle_y);
    headless.wait(AFTER_FADE);
    let got = fill(&headless, first_x);
    assert!(
        near(got, hovered),
        "a hovered segment is `state-hover` ({got:?} against {hovered:?})"
    );
    assert!(
        !near(got, fill(&headless, last_x)),
        "hovered and chosen differ"
    );
    headless.hover(last_x, middle_y);
    headless.wait(AFTER_FADE);

    // The arrows, Home and End, going round.
    headless.press_key(Key::RightArrow);
    assert_eq!(
        harness.get_current(),
        ExploreView::Table,
        "→ on the last goes round"
    );
    headless.press_key(Key::LeftArrow);
    assert_eq!(
        harness.get_current(),
        ExploreView::Map,
        "← on the first goes round"
    );
    headless.press_key(Key::Home);
    assert_eq!(harness.get_current(), ExploreView::Table);
    headless.press_key(Key::End);
    assert_eq!(harness.get_current(), ExploreView::Map);
    headless.press_key(Key::LeftArrow);
    assert_eq!(harness.get_current(), ExploreView::Both);
    assert_eq!(harness.get_said(), "selected both");

    // From the keyboard the chosen segment says its tooltip at once.
    settle(&mut headless);
    assert_eq!(
        harness.get_tooltip_index(),
        1,
        "the tooltip shows on keyboard focus"
    );

    // The window's keys, from its content: Ctrl+Alt+1 / 2 / 3; Ctrl+1, Ctrl+Alt+Shift+1 and Alt+1 pass on.
    harness.invoke_focus_content();
    headless.chord(&[Key::Control, Key::Alt], "1");
    assert_eq!(
        harness.get_current(),
        ExploreView::Table,
        "Ctrl+Alt+1: the table"
    );
    headless.chord(&[Key::Control, Key::Alt], "3");
    assert_eq!(
        harness.get_current(),
        ExploreView::Map,
        "Ctrl+Alt+3: the map"
    );
    headless.chord(&[Key::Control, Key::Alt], "2");
    assert_eq!(harness.get_current(), ExploreView::Both, "Ctrl+Alt+2: both");
    headless.press_text_with(Key::Control, "1");
    headless.chord(&[Key::Control, Key::Alt, Key::Shift], "1");
    headless.press_text_with(Key::Alt, "1");
    assert_eq!(
        harness.get_current(),
        ExploreView::Both,
        "other chords pass on"
    );

    // A layout the screen sets, after the user's own choices, shows.
    harness.set_current(ExploreView::Table);
    headless.wait(AFTER_FADE);
    assert!(
        near(fill(&headless, first_x), chosen),
        "the layout the screen sets is the chosen segment"
    );

    // Disabled, the shortcuts pass on.
    harness.set_enabled(false);
    harness.invoke_focus_content();
    headless.chord(&[Key::Control, Key::Alt], "3");
    assert_eq!(
        harness.get_current(),
        ExploreView::Table,
        "disabled: no shortcut"
    );
    harness.set_enabled(true);

    // Resting on a segment shows its tooltip.
    headless.hover(last_x, middle_y);
    settle(&mut headless);
    headless.advance(AFTER_DELAY);
    settle(&mut headless);
    assert_eq!(harness.get_tooltip_index(), 2, "the map's tooltip on rest");

    // What a screen reader hears: a radio group «Layout», three radio buttons, the chosen one checked.
    let group: Vec<ElementHandle> = ElementHandle::find_by_accessible_label(&harness, "Layout")
        .filter(|element| element.accessible_role() == Some(AccessibleRole::RadioGroup))
        .collect();
    assert_eq!(group.len(), 1, "one radio group named «Layout»");
    for (label, checked) in [("Table", true), ("Both", false), ("Map", false)] {
        let radio: Vec<ElementHandle> = ElementHandle::find_by_accessible_label(&harness, label)
            .filter(|element| element.accessible_role() == Some(AccessibleRole::RadioButton))
            .collect();
        assert_eq!(radio.len(), 1, "one radio button «{label}»");
        assert_eq!(
            radio[0].accessible_checked(),
            Some(checked),
            "«{label}» checked"
        );
    }

    // In Italian the words are the spec's (§ 2.1).
    slint::select_bundled_translation("it").expect("Italian is bundled");
    settle(&mut headless);
    for label in ["Tabella", "Entrambi", "Mappa"] {
        assert_eq!(
            ElementHandle::find_by_accessible_label(&harness, label)
                .filter(|element| element.accessible_role() == Some(AccessibleRole::RadioButton))
                .count(),
            1,
            "«{label}»"
        );
    }
    slint::select_bundled_translation("en").expect("English is the source");

    // Compact: 20 px.
    harness.global::<Size>().set_compact(true);
    settle(&mut headless);
    assert_eq!(harness.get_switch_height(), SWITCH_H_COMPACT, "compact");
}
