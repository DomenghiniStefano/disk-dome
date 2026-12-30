//! The waits the off-screen tests derive from Dome UI's `Motion` tokens (`crates/dome-ui/ui/tokens/motion.slint`), each
//! named after its token and declared once: a token that changes is one edit here. The clock is simulated
//! (`Headless::wait`), so the margin past each token is no allowance for a slow machine, only room for the frame that
//! shows the end.

use std::time::Duration;

/// Past `Motion.fast` (90 ms): a hover's or a press's colour has arrived, a closed popup's exit fade is over and a
/// choice made in it has arrived.
pub const PAST_FAST: Duration = Duration::from_millis(150);

/// Into `Motion.fast` (90 ms), a closing popup's exit fade: well before its end, the popup still shows, fading.
pub const INTO_EXIT_FADE: Duration = Duration::from_millis(30);

/// Past `Motion.base` (140 ms): a popup's or a notice's fade and rise, a bar's ease to a new value.
pub const PAST_BASE: Duration = Duration::from_millis(300);

/// Into `Motion.base` (140 ms), twice of it still short: a bar's or a line's ease to a new value is on its way.
pub const INTO_BASE: Duration = Duration::from_millis(40);

/// Past `Motion.tooltip-delay` (500 ms): a tooltip shows.
pub const PAST_TOOLTIP_DELAY: Duration = Duration::from_millis(700);

/// Well short of `Motion.tooltip-delay` (500 ms): nothing shows yet.
pub const SHORT_OF_TOOLTIP_DELAY: Duration = Duration::from_millis(200);

/// Past two `Motion.tooltip-watch` checks (100 ms each): a tooltip whose control was removed has been put away, wherever
/// the removal fell between two checks.
pub const PAST_TOOLTIP_WATCH: Duration = Duration::from_millis(250);

/// Past two `Motion.modal-watch` checks (100 ms each): a dialog removed while open no longer counts in `Modal`, wherever
/// the removal fell between two checks.
pub const PAST_MODAL_WATCH: Duration = Duration::from_millis(250);

/// Past `Motion.search-rest` (150 ms): the typing has rested and a search applies.
pub const PAST_SEARCH_REST: Duration = Duration::from_millis(200);

/// Past `Motion.typeahead-reset` (1 s): the next letter starts a new search.
pub const PAST_TYPEAHEAD_RESET: Duration = Duration::from_millis(1300);

/// Short of `Motion.typeahead-reset` (1 s), and two of them past it: letters typed this far apart make one search.
pub const SHORT_OF_TYPEAHEAD_RESET: Duration = Duration::from_millis(700);

/// A quarter of `Motion.spin` (1 s), a busy ring's turn: its arc has clearly moved.
pub const QUARTER_SPIN: Duration = Duration::from_millis(250);

/// Past the double-click interval Slint keeps (500 ms, not a token): a click after it is a new first click.
pub const PAST_DOUBLE_CLICK: Duration = Duration::from_millis(600);
