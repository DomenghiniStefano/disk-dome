//! Saved filters (`docs/screens.md` § 6.6 «Saved filters»): the active filters kept under a name in the settings
//! (`settings::SavedFilter`, written as the search field writes them), listed on top of the Filters panel
//! (`FilterPanelApi.saved`), the one the active filters are marked. A click puts its filters in place of the tab's; the
//! `pencil` renames one in place; its `x` deletes it, and the notice's «Undo» puts it back where it was. Three come
//! ready at the first launch, written once in the settings (`ready_filters_added`): deleted, they stay deleted.

use std::cell::RefCell;

use slint::{ComponentHandle, SharedString};

use crate::filters::{self, model};
use crate::generated::{FilterPanelApi, FilterPanelTexts, MainWindow, NoticeData, NoticeWhat};
use crate::notices;
use crate::settings::{self, SavedFilter};

/// The ready filters' written forms, in `FilterPanelTexts.ready`'s order: «Large files» (≥ 1 GB), «Large and old»
/// (≥ 100 MB, more than a year ago), «Videos and photos».
pub const READY: [&str; 3] = ["size:>1GB", "size:>100MB age:>1y", "type:video,image"];

/// Between the chips of a saved filter's written form.
const SPACE: &str = " ";

thread_local! {
    // The filter deleted last and where it was: the notice's «Undo» puts it back.
    static DELETED: RefCell<Option<(usize, SavedFilter)>> = const { RefCell::new(None) };
}

/// `saved` with the ready filters added, the first time only.
pub fn with_ready(saved: &mut Vec<SavedFilter>, added: &mut bool, name: impl Fn(usize) -> String) {
    if *added {
        return;
    }
    saved.extend(
        READY
            .iter()
            .enumerate()
            .map(|(index, written)| SavedFilter {
                name: name(index),
                written: (*written).to_owned(),
            }),
    );
    *added = true;
}

/// The saved filter `chips` are, if one is: the same filters in the same order.
pub fn active(saved: &[SavedFilter], chips: &[String]) -> Option<usize> {
    if chips.is_empty() {
        return None;
    }
    saved
        .iter()
        .position(|filter| filters::split(&filter.written).0 == chips)
}

/// `chips` saved as `name`: one already of that name takes the new filters, in its place.
pub fn save(saved: &mut Vec<SavedFilter>, name: &str, chips: &[String]) {
    let filter = SavedFilter {
        name: name.trim().to_owned(),
        written: chips.join(SPACE),
    };
    match saved.iter_mut().find(|kept| kept.name == filter.name) {
        Some(kept) => *kept = filter,
        None => saved.push(filter),
    }
}

/// The saved filters on the panel, the one the tab's `chips` are marked.
pub fn show(window: &MainWindow, chips: &[String]) {
    let saved = settings::current(window).saved_filters;
    let api = window.global::<FilterPanelApi>();
    api.set_saved(model(
        saved
            .iter()
            .map(|filter| SharedString::from(filter.name.as_str())),
    ));
    api.set_saved_active(active(&saved, chips).map_or(-1, dome_ui::to_int));
}

/// The saved filters changed: saved, and shown again.
fn change(window: &MainWindow, edit: impl FnOnce(&mut Vec<SavedFilter>)) {
    settings::update(window, |settings| edit(&mut settings.saved_filters));
    show(window, &filters::shown_chips());
}

/// The notice's «Undo» on a deleted saved filter: it goes back where it was.
pub fn undo(window: &MainWindow) {
    let Some((at, filter)) = DELETED.take() else {
        return;
    };
    notices::withdraw(window);
    change(window, |saved| saved.insert(at.min(saved.len()), filter));
}

/// Adds the ready filters at the first launch and wires the panel's saved filters (`FilterPanelApi`).
pub fn install(window: &MainWindow) {
    if !settings::current(window).ready_filters_added {
        let texts = window.global::<FilterPanelTexts>();
        settings::update(window, |settings| {
            with_ready(
                &mut settings.saved_filters,
                &mut settings.ready_filters_added,
                |index| texts.invoke_ready(dome_ui::to_int(index)).to_string(),
            );
        });
    }
    show(window, &filters::shown_chips());
    let api = window.global::<FilterPanelApi>();
    let weak = window.as_weak();
    api.on_saved_chosen(move |index| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let saved = settings::current(&window).saved_filters;
        if let Some(filter) = usize::try_from(index).ok().and_then(|at| saved.get(at)) {
            filters::put_chips(&window, &filter.written);
        }
    });
    let weak = window.as_weak();
    api.on_saved_renamed(move |index, name| {
        let (Some(window), Ok(at)) = (weak.upgrade(), usize::try_from(index)) else {
            return;
        };
        let name = name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        change(&window, |saved| {
            if let Some(filter) = saved.get_mut(at) {
                filter.name = name;
            }
        });
    });
    let weak = window.as_weak();
    api.on_saved_removed(move |index| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let mut removed = None;
        change(&window, |saved| {
            removed = filters::remove_at(saved, index).map(|filter| (index, filter));
        });
        let Some((index, filter)) = removed else {
            return;
        };
        let name = filter.name.clone();
        DELETED.set(usize::try_from(index).ok().map(|at| (at, filter)));
        notices::show(
            &window,
            NoticeData {
                what: NoticeWhat::SavedFilterDeleted,
                name: name.into(),
                ..NoticeData::default()
            },
        );
    });
    let weak = window.as_weak();
    api.on_save_requested(move |name| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let chips = filters::shown_chips();
        if name.trim().is_empty() || chips.is_empty() {
            return;
        }
        change(&window, |saved| save(saved, &name, &chips));
    });
}

#[cfg(test)]
mod tests {
    use super::{READY, active, save, with_ready};
    use crate::settings::SavedFilter;

    fn words(chips: &[&str]) -> Vec<String> {
        chips.iter().map(|&chip| chip.to_owned()).collect()
    }

    /// § 6.6: three ready filters at the first launch, never again (deleted, they stay deleted).
    #[test]
    fn the_ready_filters_are_added_once() {
        let (mut saved, mut added) = (Vec::new(), false);
        with_ready(&mut saved, &mut added, |index| format!("ready {index}"));
        assert_eq!(saved.len(), READY.len());
        assert!(added);
        saved.clear();
        with_ready(&mut saved, &mut added, |index| format!("ready {index}"));
        assert!(saved.is_empty(), "written once only");
    }

    /// The ready filters are written filters the field reads whole, each one chip a filter.
    #[test]
    fn the_ready_filters_are_complete_chips() {
        for written in READY {
            let (chips, text) = crate::filters::split(written);
            assert!(text.is_empty(), "{written}");
            assert_eq!(chips.join(" "), written);
        }
    }

    /// The saved filter the chips are is marked; the same name saved again takes the new filters in its place.
    #[test]
    fn saving_under_a_name_kept_replaces_it() {
        let mut saved = vec![SavedFilter {
            name: "Big".to_owned(),
            written: "size:>1GB".to_owned(),
        }];
        assert_eq!(active(&saved, &words(&["size:>1GB"])), Some(0));
        assert_eq!(active(&saved, &[]), None);
        save(&mut saved, " Videos ", &words(&["type:video"]));
        save(&mut saved, "Big", &words(&["size:>10GB"]));
        assert_eq!(saved.len(), 2);
        assert_eq!(saved[0].written, "size:>10GB");
        assert_eq!(saved[1].name, "Videos");
        assert_eq!(active(&saved, &words(&["type:video"])), Some(1));
    }
}
