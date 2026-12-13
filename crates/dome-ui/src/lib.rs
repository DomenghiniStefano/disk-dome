//! Dome UI, the Dome apps' design system (`docs/design-system.md`). Its Slint half is `ui/`, a Slint library an app
//! imports as `@dome-ui` (`slint-project.json`, wired in the app's `build.rs`); this is its Rust half: what the
//! components ask Rust for, as pure functions, and the macros that wire them to an app's generated globals. Each
//! module holds its component's functions and, before its tests, the macro that wires them (`menu.rs` defines
//! `dome_ui::menu_nav!`, exported at the crate root), so a new component is a new module and one `pub mod` line here, in
//! alphabetical order.

pub mod breadcrumb;
pub mod elide;
pub mod menu;
pub mod radio;
pub mod roving;
pub mod segmented;
pub mod select;
pub mod table;
pub mod table_columns;
pub mod tool_bar;
