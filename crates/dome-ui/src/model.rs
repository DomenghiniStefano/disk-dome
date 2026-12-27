//! Reading a Slint model from a pure callback: what a binding hands to Rust is the model itself, and Slint runs the
//! binding again only on what Rust read through the model's tracker (`docs/slint.md` › Slint 1.19 traps).

use slint::{Model, ModelExt, ModelRc};

/// The rows a binding reads, each one tracked: a row added, removed or changed runs the binding again (a recent search
/// removed, a tab that measures itself again, an operation that advances).
pub fn tracked<T: Clone + 'static>(rows: &ModelRc<T>) -> Vec<T> {
    rows.model_tracker().track_row_count_changes();
    (0..rows.row_count())
        .filter_map(|row| rows.row_data_tracked(row))
        .collect()
}
