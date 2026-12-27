//! Small scanned trees for the tests that show one (the side panel, Explore, the main window): the interface's own
//! builder (`diskdome_ui::test_tree`), so the unit tests, the Kit and these tests share one copy.

// Each test file that includes `support` uses only part of it.
#![allow(unused_imports)]

pub use diskdome_ui::test_tree::{add, empty};
