//! The waits the off-screen tests derive from Dome UI's `Motion` tokens (`crates/dome-ui/ui/tokens/motion.slint`), each
//! named after its token and declared once: a token that changes is one edit here. The clock is simulated
//! (`Headless::wait`), so the margin past each token is no allowance for a slow machine, only room for the frame that
//! shows the end.

use std::time::Duration;

/// Past `Motion.fast` (90 ms): a hover's or a press's colour has arrived, a closed popup's exit fade is over and a
/// choice made in it has arrived.
pub const PAST_FAST: Duration = Duration::from_millis(150);

/// Past `Motion.base` (140 ms): a popup's or a notice's fade and rise, a bar's ease to a new value.
pub const PAST_BASE: Duration = Duration::from_millis(300);

/// Past `Motion.tooltip-delay` (500 ms): a tooltip shows.
pub const PAST_TOOLTIP_DELAY: Duration = Duration::from_millis(700);

/// Past `Motion.search-rest` (150 ms): the typing has rested and a search applies.
pub const PAST_SEARCH_REST: Duration = Duration::from_millis(200);

/// A quarter of `Motion.spin` (1 s), a busy ring's turn: its arc has clearly moved.
pub const QUARTER_SPIN: Duration = Duration::from_millis(250);

/// Past the double-click interval Slint keeps (500 ms, not a token): a click after it is a new first click.
pub const PAST_DOUBLE_CLICK: Duration = Duration::from_millis(600);
