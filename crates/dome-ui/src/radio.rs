//! The radio group's walk over its items (`crates/dome-ui/ui/components/choice/radio-group.slint`): the arrow keys
//! skip the disabled items, which Slint cannot do itself since its functions have no loops. It is the walk every group
//! with one Tab stop shares ([`crate::roving`]), so radios, segments and tabs move alike; `radio_nav!` wires it to an
//! app's `RadioNav`.

pub use crate::roving::{edge, step};

/// Writes `pub fn install_radio_nav(window)` in the calling module: it wires a window's `RadioNav` global
/// (`crates/dome-ui/ui/components/choice/radio-group.slint`) to [`crate::roving`], the walk the segmented control and
/// the tabs share:
///
/// ```ignore
/// use crate::generated::{RadioNav, RadioItem};
/// dome_ui::radio_nav!(RadioNav, RadioItem);
/// ```
#[macro_export]
macro_rules! radio_nav {
    ($nav:ident, $item:ident) => {
        $crate::roving_nav!(install_radio_nav, $nav, $item);
    };
}

/// Writes `pub fn install_option_card_nav(window)` in the calling module: it wires a window's `OptionCardNav` global
/// (`crates/dome-ui/ui/components/option-card-group/option-card-group.slint`) to [`crate::roving`], the walk the radio
/// group shares, so option cards move as radio buttons do:
///
/// ```ignore
/// use crate::generated::{OptionCardNav, OptionCardItem};
/// dome_ui::option_card_nav!(OptionCardNav, OptionCardItem);
/// ```
#[macro_export]
macro_rules! option_card_nav {
    ($nav:ident, $item:ident) => {
        $crate::roving_nav!(install_option_card_nav, $nav, $item);
    };
}

#[cfg(test)]
mod tests {
    use super::{edge, step};

    /// Three items, the middle one disabled.
    const MIDDLE_OFF: [bool; 3] = [false, true, false];

    #[test]
    fn the_arrows_skip_a_disabled_item_and_go_round() {
        assert_eq!(step(&MIDDLE_OFF, 0, true, true), 2);
        assert_eq!(step(&MIDDLE_OFF, 2, true, true), 0);
        assert_eq!(step(&MIDDLE_OFF, 2, true, false), 2);
        assert_eq!(edge(&MIDDLE_OFF, false), 0);
    }
}
