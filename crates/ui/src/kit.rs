//! The Kit window (`docs/slint.md` › The Kit): `cargo run -p diskdome-ui --features kit -- --kit` shows every
//! token and every component of the design system in every variant, size and state, and the review board. Only
//! with the `kit` feature, never in a release.

use slint::{ComponentHandle, Model};

use regex::RegexBuilder;

use crate::commands::Command;
use crate::generated::{
    CommandsApi, KitIssueStatus, KitReview, KitSearch, KitViewsData, KitWindow,
};
use crate::to_int;

/// The flag that opens the Kit instead of the app.
pub const FLAG: &str = "--kit";

pub fn run() -> Result<(), slint::PlatformError> {
    open()?.run()
}

/// The Kit with its review board counted, not yet shown.
pub fn open() -> Result<KitWindow, slint::PlatformError> {
    let kit = KitWindow::new()?;
    crate::design_system::install(&kit);
    crate::table_cells::follow_language(&kit);
    count_review(&kit);
    crate::kit_combobox::install(&kit);
    crate::drives::install(&kit);
    crate::kit_drives::install(&kit);
    crate::operations::install(&kit);
    crate::kit_operations::install(&kit);
    crate::kit_search_filters::install(&kit);
    crate::kit_table::install(&kit);
    crate::kit_treemap::install(&kit);
    wire_views(&kit);
    let search = kit.global::<KitSearch>();
    search.on_matches(|title, query, match_case, regex| {
        section_matches(&title, &query, match_case, regex)
    });
    search.on_valid(|query, regex| pattern(&query, true, regex).is_ok());
    Ok(kit)
}

/// The commands' shortcuts in the samples' tooltips, and the ViewSwitch sample's window keys as a fake command list:
/// the app's own shortcuts (`commands::keyed`), Ctrl+Alt+1 / 2 / 3 choosing its layout as Explore's commands do.
fn wire_views(kit: &KitWindow) {
    crate::commands::wire_shortcuts(kit);
    let weak = kit.as_weak();
    kit.global::<CommandsApi>()
        .on_key_pressed(move |text, ctrl, alt, shift, meta| {
            let Some(Command::Layout(view)) = crate::commands::keyed(&text, ctrl, alt, shift, meta)
            else {
                return false;
            };
            weak.upgrade().is_some_and(|kit| {
                kit.global::<KitViewsData>().set_view(view);
                true
            })
        });
}

/// Slint cannot count over an array: the top bar's «open» and «proposed» numbers come from here.
fn count_review(kit: &KitWindow) {
    let review = kit.global::<KitReview>();
    let issues = review.get_issues();
    let count =
        |status: KitIssueStatus| issues.iter().filter(|issue| issue.status == status).count();
    review.set_open_count(to_int(count(KitIssueStatus::Open)));
    review.set_proposed_count(to_int(count(KitIssueStatus::Proposed)));
}

/// The search as a regular expression; plain text is escaped first, so both go through one matcher.
fn pattern(query: &str, match_case: bool, regex: bool) -> Result<regex::Regex, regex::Error> {
    let source = if regex {
        query.to_owned()
    } else {
        regex::escape(query)
    };
    RegexBuilder::new(&source)
        .case_insensitive(!match_case)
        .build()
}

/// Whether a section title matches the Kit's search; an invalid pattern matches nothing.
fn section_matches(title: &str, query: &str, match_case: bool, regex: bool) -> bool {
    pattern(query, match_case, regex).is_ok_and(|re| re.is_match(title))
}

#[cfg(test)]
mod tests {
    use super::section_matches;

    #[test]
    fn plain_text_matches_anywhere_ignoring_case() {
        assert!(section_matches(
            "Button · variants × states",
            "variants",
            false,
            false
        ));
        assert!(section_matches(
            "Button · variants × states",
            "BUTTON",
            false,
            false
        ));
        assert!(!section_matches(
            "Button · variants × states",
            "BUTTON",
            true,
            false
        ));
    }

    #[test]
    fn plain_text_is_not_a_pattern() {
        assert!(!section_matches("Colour · accent", "c.lour", false, false));
        assert!(section_matches("Colour · accent", "c.lour", false, true));
    }

    #[test]
    fn an_invalid_pattern_matches_nothing() {
        assert!(!section_matches("Colour · accent", "([a-z", false, true));
    }
}
