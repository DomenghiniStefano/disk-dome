//! The Filters panel (`docs/screens.md` § 6.6 «The Filters panel», `ui/screens/filter-panel.slint`): what it shows is
//! read from the tab's chips (its written filters, `crate::filters`) through the engine's parser, and each change in a
//! group writes that group again through `Filter::written`, in place of that group's chips: the panel, the chips of the
//! field and of the bar, and the written text say one filter, and a change applies at once (the chips' own count).
//! Within a group one choice is enough, across groups all must hold: the engine's `Filter` (§ 6.6 «Rules»).
//!
//! The six ages of the map are one range of dates in a `Filter`: the chips on are always a run of neighbours, so
//! turning one on fills the ages between, and turning off one inside the run keeps the newer side.

use std::ops::RangeInclusive;

use diskdome_core::{
    AGE_EDGES_DAYS, AGES, AttrState, Attribute, DAY, Extension, FileCategory, Filter, FilterKey,
    civil_from_days, filter_key, local_day, parse_search, search_words, written_amount,
};
use diskdome_platform::clock::offset_at;
use slint::{ComponentHandle, ModelRc, SharedString};

use crate::commands::{self, Command};
use crate::file_types::{ui_age, ui_category};
use crate::filters::{self, KEY_END, WITHOUT, model};
use crate::generated::{
    AttributeState, ChipGroupItem, ChipSwatch, FileTypesTexts, FilterGroup, FilterPanelApi,
    FilterPanelTexts, FiltersTexts, MainWindow, MenuEntry, TextJoin,
};

/// The attributes the panel shows, in § 6.6's order, each `All · Only · Without`; the others (`attr:readonly`…, the
/// Statistics' drill-downs) stay as they are written.
pub const PANEL_ATTRIBUTES: [Attribute; 5] = [
    Attribute::Hidden,
    Attribute::System,
    Attribute::Online,
    Attribute::Link,
    Attribute::Compressed,
];

const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;

/// The size choices of § 6.6, in the panel's order: Any, ≥ 100 MB, ≥ 1 GB, ≥ 10 GB, < 1 MB. «≥» is written `size:>`,
/// one byte above the round size, as the spec's own chip «Size: ≥ 1 GB» reads `size:>1GB` (`filter_written`).
pub const SIZE_CHOICES: [RangeInclusive<u64>; 5] = [
    0..=u64::MAX,
    100 * MB + 1..=u64::MAX,
    GB + 1..=u64::MAX,
    10 * GB + 1..=u64::MAX,
    0..=MB - 1,
];

/// Before an extension in its chip («.mp4»), as Windows writes one.
const DOT: char = '.';
/// Between the values of one written key, and between the extensions typed in the field.
const COMMA: char = ',';
/// Between a written size's two ends (`size:500MB..2GB`).
const RANGE: &str = "..";

/// The filter the tab's chips say, with the owners' names (`owner:` is written by name).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Panel {
    pub filter: Filter,
    pub owners: Vec<String>,
}

/// The chips understood: every chip is a complete filter, so nothing is left over as a name.
pub fn read(chips: &[String], now: u32) -> Panel {
    let parsed = parse_search(&chips.join(" "), now, offset_at);
    Panel {
        filter: parsed.filter,
        owners: parsed.owners,
    }
}

/// The panel's group a chip belongs to, by its key; `none` for a word that is no filter.
pub fn group_of(chip: &str) -> FilterGroup {
    let body = chip.strip_prefix(WITHOUT).unwrap_or(chip);
    let key = body
        .split_once(KEY_END)
        .and_then(|(name, _)| filter_key(name));
    match key {
        Some(FilterKey::Ext | FilterKey::Type) => FilterGroup::Type,
        Some(FilterKey::Size) => FilterGroup::Size,
        Some(FilterKey::Modified | FilterKey::Age) => FilterGroup::Modified,
        Some(FilterKey::Attr) => FilterGroup::Attributes,
        Some(FilterKey::Owner) => FilterGroup::Owner,
        Some(FilterKey::Path) => FilterGroup::Path,
        None => FilterGroup::None,
    }
}

/// Only `group`'s part of `filter`; every other field lets everything through.
fn group_only(filter: &Filter, group: FilterGroup) -> Filter {
    let mut only = Filter::default();
    match group {
        FilterGroup::Type => {
            only.categories.clone_from(&filter.categories);
            only.extensions.clone_from(&filter.extensions);
        }
        FilterGroup::Size => only.size = filter.size.clone(),
        FilterGroup::Path => {
            only.inside.clone_from(&filter.inside);
            only.excluded.clone_from(&filter.excluded);
        }
        FilterGroup::Modified => only.modified = filter.modified.clone(),
        FilterGroup::Attributes => only.attributes = filter.attributes,
        FilterGroup::Owner | FilterGroup::Saved | FilterGroup::None => {}
    }
    only
}

/// `group` of `panel` as written words (`type:video,image`, `size:>1GB`), none when it lets everything through.
fn group_words(panel: &Panel, group: FilterGroup) -> Vec<String> {
    let owners: &[String] = if group == FilterGroup::Owner {
        &panel.owners
    } else {
        &[]
    };
    let written = group_only(&panel.filter, group).written(owners, offset_at);
    search_words(&written)
        .into_iter()
        .map(|(_, word)| word.to_owned())
        .collect()
}

/// `chips` with `group`'s chips replaced by `words`, where the first of them was (at the end when there was none): the
/// other chips keep their places.
pub fn replace_group(chips: &[String], group: FilterGroup, words: Vec<String>) -> Vec<String> {
    let at = chips
        .iter()
        .position(|chip| group_of(chip) == group)
        .unwrap_or(chips.len());
    let mut kept: Vec<String> = chips
        .iter()
        .filter(|chip| group_of(chip) != group)
        .cloned()
        .collect();
    // Every chip before `at` is of another group, so `at` is its place among those kept.
    kept.splice(at..at, words);
    kept
}

/// `chips` after `edit` changed `group` of the filter they say.
pub fn edited(
    chips: &[String],
    group: FilterGroup,
    now: u32,
    edit: impl FnOnce(&mut Panel),
) -> Vec<String> {
    let mut panel = read(chips, now);
    edit(&mut panel);
    replace_group(chips, group, group_words(&panel, group))
}

/// Puts `item` in `list` or takes it out, once.
fn set_listed<T: PartialEq>(list: &mut Vec<T>, item: T, on: bool) {
    let held = list.contains(&item);
    if on && !held {
        list.push(item);
    } else if !on && held {
        list.retain(|kept| *kept != item);
    }
}

/// The extensions typed in the field (`.mp4, .mkv`, `mp4 mkv`), as the engine reads `ext:`; none when one is not an
/// extension.
pub fn typed_extensions(text: &str, now: u32) -> Option<Vec<Extension>> {
    let names: Vec<&str> = text
        .split([COMMA, ' '])
        .map(|name| name.trim().trim_start_matches(DOT))
        .filter(|name| !name.is_empty())
        .collect();
    if names.is_empty() {
        return None;
    }
    let written = format!(
        "{}{KEY_END}{}",
        FilterKey::Ext.name(),
        names.join(&COMMA.to_string())
    );
    let parsed = parse_search(&written, now, offset_at);
    parsed.errors.is_empty().then_some(parsed.filter.extensions)
}

/// A size typed in a field («500 MB», «2GB»), in bytes; `Some(None)` for an empty field, `None` for one the engine
/// cannot read.
fn typed_bytes(text: &str, now: u32) -> Option<Option<u64>> {
    let amount: String = text.split_whitespace().collect();
    if amount.is_empty() {
        return Some(None);
    }
    // One amount as both ends of a span reads back exactly that many bytes.
    let written = format!("{}{KEY_END}{amount}{RANGE}{amount}", FilterKey::Size.name());
    let parsed = parse_search(&written, now, offset_at);
    parsed
        .errors
        .is_empty()
        .then(|| Some(*parsed.filter.size.start()))
}

/// The size between the «From … to» fields: both ends included when both are given; one alone is a bound past it
/// (`size:>500MB`, `size:<2GB`), as the size choices are. `None` when a field cannot be read.
pub fn typed_size(from: &str, to: &str, now: u32) -> Option<RangeInclusive<u64>> {
    let (from, to) = (typed_bytes(from, now)?, typed_bytes(to, now)?);
    Some(match (from, to) {
        (None, None) => 0..=u64::MAX,
        (Some(from), None) => from.saturating_add(1)..=u64::MAX,
        (None, Some(to)) => 0..=to.saturating_sub(1),
        (Some(from), Some(to)) => from..=to,
    })
}

/// The «From … to» fields for `size`, written as the chips write sizes («500MB»), as [`typed_size`] reads them back.
pub fn size_fields(size: &RangeInclusive<u64>) -> (String, String) {
    let (min, max) = (*size.start(), *size.end());
    let both = min > 0 && max < u64::MAX;
    let from = if both {
        Some(min)
    } else {
        (min > 0).then(|| min - 1)
    };
    let to = if both {
        Some(max)
    } else {
        (max < u64::MAX).then(|| max + 1)
    };
    (
        from.map(written_amount).unwrap_or_default(),
        to.map(written_amount).unwrap_or_default(),
    )
}

/// Which size choice `size` is, -1 for a span of the fields.
pub fn size_choice(size: &RangeInclusive<u64>) -> i32 {
    SIZE_CHOICES
        .iter()
        .position(|choice| choice == size)
        .map_or(-1, dome_ui::to_int)
}

/// Where age bucket `bucket` starts, in days back from now; none past the oldest.
fn age_edge(bucket: usize) -> Option<u32> {
    match bucket {
        0 => Some(0),
        _ => AGE_EDGES_DAYS.get(bucket - 1).copied(),
    }
}

/// The dates of the age buckets `newest..=oldest`, as `diskdome_core::age_bucket` counts them at `now`: an edge in the
/// newer bucket, a date after now in the newest.
pub fn ages_range(newest: usize, oldest: usize, now: u32) -> RangeInclusive<u32> {
    let end = match age_edge(newest) {
        Some(0) | None => u32::MAX,
        Some(days) => now
            .saturating_sub(days.saturating_mul(DAY))
            .saturating_sub(1),
    };
    let start = age_edge(oldest + 1).map_or(0, |days| now.saturating_sub(days.saturating_mul(DAY)));
    start..=end
}

/// The age buckets on for `modified`, newest first: those whose middle the range holds, so a range written as whole
/// days still holds them; none while every date passes.
pub fn ages_on(modified: &RangeInclusive<u32>, now: u32) -> Vec<usize> {
    if *modified == (0..=u32::MAX) {
        return Vec::new();
    }
    (0..AGES)
        .filter(|&bucket| {
            let from = age_edge(bucket).unwrap_or(0);
            // The oldest has no end: a year past its start stands for it.
            let past = age_edge(bucket + 1).unwrap_or(from.saturating_add(365));
            let middle = now.saturating_sub(from.saturating_add(past) / 2 * DAY);
            modified.contains(&middle)
        })
        .collect()
}

/// Age bucket `bucket` turned on or off in `modified`: the buckets on stay a run of neighbours (see the module).
pub fn toggle_age(modified: &mut RangeInclusive<u32>, bucket: usize, on: bool, now: u32) {
    let mut buckets = ages_on(modified, now);
    if on {
        buckets.push(bucket);
    } else {
        let (newest, oldest) = (buckets.first().copied(), buckets.last().copied());
        let inside = newest.is_some_and(|n| n < bucket) && oldest.is_some_and(|o| bucket < o);
        buckets.retain(|&kept| kept != bucket && !(inside && kept > bucket));
    }
    *modified = match (buckets.iter().min(), buckets.iter().max()) {
        (Some(&newest), Some(&oldest)) => ages_range(newest, oldest, now),
        _ => 0..=u32::MAX,
    };
}

/// A date typed in a field («2026-11-01», «01/11/2026», a month, a year), as `modified:` reads it; `Some(None)` for an
/// empty field, `None` for one the engine cannot read.
fn typed_period(text: &str, now: u32) -> Option<Option<RangeInclusive<u32>>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(None);
    }
    let written = format!("{}{KEY_END}{text}", FilterKey::Modified.name());
    let parsed = parse_search(&written, now, offset_at);
    parsed
        .errors
        .is_empty()
        .then_some(Some(parsed.filter.modified))
}

/// The dates between the «From … to» fields, both included: from the first second of the first to the last of the
/// second. `None` when a field cannot be read.
pub fn typed_dates(from: &str, to: &str, now: u32) -> Option<RangeInclusive<u32>> {
    let (from, to) = (typed_period(from, now)?, typed_period(to, now)?);
    let start = from.map_or(0, |period| *period.start());
    let end = to.map_or(u32::MAX, |period| *period.end());
    Some(start..=end)
}

/// The «From … to» fields for `modified`, as local days (`2026-11-01`), as the chips write them.
pub fn date_fields(modified: &RangeInclusive<u32>) -> (String, String) {
    let day = |seconds: u32| {
        let (year, month, day) = civil_from_days(local_day(i64::from(seconds), offset_at));
        format!("{year:04}-{month:02}-{day:02}")
    };
    let (start, end) = (*modified.start(), *modified.end());
    (
        if start > 0 { day(start) } else { String::new() },
        if end < u32::MAX {
            day(end)
        } else {
            String::new()
        },
    )
}

/// Attribute row `row`'s control at `state`.
pub fn set_attribute(filter: &mut Filter, row: usize, state: AttrState) {
    if let Some(&attribute) = PANEL_ATTRIBUTES.get(row) {
        filter.attributes[attribute as usize] = state;
    }
}

/// The state of each of the panel's attributes.
fn attribute_states(filter: &Filter) -> Vec<AttributeState> {
    PANEL_ATTRIBUTES
        .iter()
        .map(|&attribute| ui_state(filter.attributes[attribute as usize]))
        .collect()
}

/// The panel's word for an attribute's state.
fn ui_state(state: AttrState) -> AttributeState {
    match state {
        AttrState::All => AttributeState::All,
        AttrState::Only => AttributeState::Only,
        AttrState::Without => AttributeState::Without,
    }
}

/// The engine's state for the panel's choice.
fn attr_state(state: AttributeState) -> AttrState {
    match state {
        AttributeState::All => AttrState::All,
        AttributeState::Only => AttrState::Only,
        AttributeState::Without => AttrState::Without,
    }
}

/// Removable chips of `values`, as the panel lists extensions and excluded folders.
fn value_chips(values: impl Iterator<Item = String>) -> ModelRc<ChipGroupItem> {
    model(values.map(|value| ChipGroupItem {
        text: value.into(),
        ..ChipGroupItem::default()
    }))
}

/// The panel on screen for the tab's `chips`: every group as they say it. Called with every change of the chips
/// (`filters::show`).
pub fn show(window: &MainWindow, chips: &[String]) {
    let now = filters::now();
    let panel = read(chips, now);
    let filter = &panel.filter;
    let api = window.global::<FilterPanelApi>();
    let texts = window.global::<FileTypesTexts>();
    api.set_categories(model(FileCategory::ALL.iter().map(|&category| {
        ChipGroupItem {
            text: texts.invoke_category(ui_category(category)),
            swatch: ChipSwatch::Category,
            category: ui_category(category),
            checked: filter.categories.contains(&category),
            ..ChipGroupItem::default()
        }
    })));
    api.set_extensions(value_chips(
        filter
            .extensions
            .iter()
            .map(|extension| format!("{DOT}{}", extension.as_str())),
    ));
    api.set_size_index(size_choice(&filter.size));
    let (from, to) = size_fields(&filter.size);
    api.set_size_from(from.into());
    api.set_size_to(to.into());
    api.set_inside(filter.inside.join(&format!("{COMMA} ")).into());
    api.set_excluded(value_chips(filter.excluded.iter().cloned()));
    let ages = ages_on(&filter.modified, now);
    api.set_ages(model((0..AGES).map(|bucket| ChipGroupItem {
        text: texts.invoke_age(ui_age(bucket)),
        swatch: ChipSwatch::Age,
        age: ui_age(bucket),
        checked: ages.contains(&bucket),
        ..ChipGroupItem::default()
    })));
    let (from, to) = date_fields(&filter.modified);
    api.set_modified_from(from.into());
    api.set_modified_to(to.into());
    api.set_attributes(model(attribute_states(filter).into_iter()));
    let texts = window.global::<FiltersTexts>();
    let dot = window.global::<TextJoin>().get_dot();
    let names: Vec<String> = chips
        .iter()
        .map(|chip| filters::bar_label(&texts, chip).to_string())
        .collect();
    api.set_active_names(names.join(dot.as_str()).into());
    crate::saved_filters::show(window, chips);
    show_owners(window, &panel.owners);
}

/// The Owner group: «All owners», then the drive's owners in their numbers' order, the first one `names` has chosen.
fn show_owners(window: &MainWindow, names: &[String]) {
    let owners = filters::shown_drive()
        .map(|drive| crate::owners::of(&drive))
        .unwrap_or_default();
    let api = window.global::<FilterPanelApi>();
    let all = window.global::<FilterPanelTexts>().get_all_owners();
    let chosen = names
        .first()
        .and_then(|name| owners.iter().position(|owner| owner.is(name)));
    api.set_owners_known(!owners.is_empty());
    api.set_owner_index(chosen.map_or(0, |at| dome_ui::to_int(at + 1)));
    api.set_owners(model(
        std::iter::once(all)
            .chain(
                owners
                    .iter()
                    .map(|owner| SharedString::from(owner.short.as_str())),
            )
            .map(|label| MenuEntry {
                label,
                ..MenuEntry::default()
            }),
    ));
}

/// Changes `group` of the tab shown with `edit`, and applies it at once.
fn change(window: &MainWindow, group: FilterGroup, edit: impl FnOnce(&mut Panel)) {
    filters::edit_shown_chips(window, |chips| edited(chips, group, filters::now(), edit));
}

/// A field's text as the panel keeps it: trimmed.
fn field(text: &SharedString) -> String {
    text.trim().to_owned()
}

/// Wires the panel's requests (`FilterPanelApi`) and Ctrl+Shift+F, which opens and closes it (§ 6.6 «Keyboard»).
pub fn install(window: &MainWindow) {
    commands::on(
        Command::Filters,
        Box::new(|window: &MainWindow| {
            let api = window.global::<FilterPanelApi>();
            api.set_toggle_asked(api.get_toggle_asked().wrapping_add(1));
        }),
    );
    let api = window.global::<FilterPanelApi>();
    // The panel holds the keys while it is open: it hears its own shortcut there.
    api.on_toggles(|text, control, alt, shift, meta| {
        Command::Filters.is_key(&text, control, alt, shift, meta)
    });
    let weak = window.as_weak();
    api.on_bar_chip_clicked(move |index| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let chips = filters::shown_chips();
        let Some(chip) = usize::try_from(index).ok().and_then(|at| chips.get(at)) else {
            return;
        };
        let api = window.global::<FilterPanelApi>();
        api.set_open_group(group_of(chip));
        api.set_open_asked(api.get_open_asked().wrapping_add(1));
    });
    let weak = window.as_weak();
    api.on_category_toggled(move |index, on| {
        let (Some(window), Some(&category)) = (
            weak.upgrade(),
            usize::try_from(index)
                .ok()
                .and_then(|at| FileCategory::ALL.get(at)),
        ) else {
            return;
        };
        change(&window, FilterGroup::Type, |panel| {
            set_listed(&mut panel.filter.categories, category, on);
        });
    });
    let weak = window.as_weak();
    api.on_extensions_typed(move |text| {
        let Some(window) = weak.upgrade() else {
            return false;
        };
        let Some(typed) = typed_extensions(&text, filters::now()) else {
            return false;
        };
        change(&window, FilterGroup::Type, |panel| {
            for extension in typed {
                set_listed(&mut panel.filter.extensions, extension, true);
            }
        });
        true
    });
    let weak = window.as_weak();
    api.on_extension_removed(move |index| {
        if let Some(window) = weak.upgrade() {
            change(&window, FilterGroup::Type, |panel| {
                filters::remove_at(&mut panel.filter.extensions, index);
            });
        }
    });
    let weak = window.as_weak();
    api.on_size_chosen(move |index| {
        let (Some(window), Some(choice)) = (
            weak.upgrade(),
            usize::try_from(index)
                .ok()
                .and_then(|at| SIZE_CHOICES.get(at)),
        ) else {
            return;
        };
        change(&window, FilterGroup::Size, |panel| {
            panel.filter.size = choice.clone();
        });
    });
    let weak = window.as_weak();
    api.on_size_typed(move |from, to| {
        let Some(window) = weak.upgrade() else {
            return false;
        };
        let Some(size) = typed_size(&from, &to, filters::now()) else {
            return false;
        };
        change(&window, FilterGroup::Size, |panel| panel.filter.size = size);
        true
    });
    let weak = window.as_weak();
    api.on_inside_typed(move |text| {
        if let Some(window) = weak.upgrade() {
            let inside = field(&text);
            change(&window, FilterGroup::Path, |panel| {
                panel.filter.inside = if inside.is_empty() {
                    Vec::new()
                } else {
                    vec![inside]
                };
            });
        }
    });
    let weak = window.as_weak();
    api.on_excluded_typed(move |text| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let excluded = field(&text);
        if excluded.is_empty() {
            return;
        }
        change(&window, FilterGroup::Path, |panel| {
            set_listed(&mut panel.filter.excluded, excluded, true);
        });
    });
    let weak = window.as_weak();
    api.on_excluded_removed(move |index| {
        if let Some(window) = weak.upgrade() {
            change(&window, FilterGroup::Path, |panel| {
                filters::remove_at(&mut panel.filter.excluded, index);
            });
        }
    });
    let weak = window.as_weak();
    api.on_age_toggled(move |index, on| {
        let (Some(window), Ok(bucket)) = (weak.upgrade(), usize::try_from(index)) else {
            return;
        };
        if bucket >= AGES {
            return;
        }
        change(&window, FilterGroup::Modified, |panel| {
            toggle_age(&mut panel.filter.modified, bucket, on, filters::now());
        });
    });
    let weak = window.as_weak();
    api.on_dates_typed(move |from, to| {
        let Some(window) = weak.upgrade() else {
            return false;
        };
        let Some(modified) = typed_dates(&from, &to, filters::now()) else {
            return false;
        };
        change(&window, FilterGroup::Modified, |panel| {
            panel.filter.modified = modified;
        });
        true
    });
    let weak = window.as_weak();
    api.on_attribute_chosen(move |row, state| {
        let (Some(window), Ok(row)) = (weak.upgrade(), usize::try_from(row)) else {
            return;
        };
        change(&window, FilterGroup::Attributes, |panel| {
            set_attribute(&mut panel.filter, row, attr_state(state));
        });
    });
    let weak = window.as_weak();
    api.on_owner_chosen(move |index| {
        let Some(window) = weak.upgrade() else {
            return;
        };
        let owners = filters::shown_drive()
            .map(|drive| crate::owners::of(&drive))
            .unwrap_or_default();
        // Entry 0 is «All owners»; the others are the owners in their order.
        let chosen = usize::try_from(index)
            .ok()
            .and_then(|at| at.checked_sub(1))
            .and_then(|at| owners.get(at))
            .map(|owner| owner.short.clone());
        change(&window, FilterGroup::Owner, |panel| {
            panel.owners = chosen.into_iter().collect();
        });
    });
    // Ctrl+Shift+F has its handler now: the app menu and the shortcuts say so.
    commands::refresh(window);
}

#[cfg(test)]
mod tests {
    use diskdome_core::{AttrState, Attribute, FileCategory, age_bucket, local_day};
    use diskdome_platform::clock::offset_at;

    use super::{
        FilterGroup, Panel, SIZE_CHOICES, ages_on, ages_range, date_fields, edited, group_of, read,
        replace_group, set_attribute, size_choice, size_fields, toggle_age, typed_dates,
        typed_extensions, typed_size,
    };

    /// 2026-12-27 00:00 UTC.
    const NOW: u32 = 1_798_329_600;
    const MB: u64 = 1 << 20;
    const GB: u64 = 1 << 30;

    fn words(chips: &[&str]) -> Vec<String> {
        chips.iter().map(|&chip| chip.to_owned()).collect()
    }

    /// § 6.6: every key belongs to its group of the panel.
    #[test]
    fn each_written_key_belongs_to_its_group() {
        assert_eq!(group_of("ext:mp4"), FilterGroup::Type);
        assert_eq!(group_of("type:video,image"), FilterGroup::Type);
        assert_eq!(group_of("size:>1GB"), FilterGroup::Size);
        assert_eq!(group_of("age:>1y"), FilterGroup::Modified);
        assert_eq!(group_of("modified:2025"), FilterGroup::Modified);
        assert_eq!(group_of("-attr:system"), FilterGroup::Attributes);
        assert_eq!(group_of("owner:stefa"), FilterGroup::Owner);
        assert_eq!(group_of("-path:Windows"), FilterGroup::Path);
        assert_eq!(group_of("vacanze"), FilterGroup::None);
    }

    /// A group written again takes the place of its first chip; the other chips keep theirs.
    #[test]
    fn a_group_replaced_keeps_the_other_chips_in_place() {
        let chips = words(&["size:>1GB", "ext:mp4", "-attr:system", "type:video"]);
        assert_eq!(
            replace_group(&chips, FilterGroup::Type, words(&["type:audio"])),
            ["size:>1GB", "type:audio", "-attr:system"]
        );
        assert_eq!(
            replace_group(&chips, FilterGroup::Path, words(&["path:Downloads"])),
            [
                "size:>1GB",
                "ext:mp4",
                "-attr:system",
                "type:video",
                "path:Downloads"
            ],
            "a new group goes at the end"
        );
        assert_eq!(
            replace_group(&chips, FilterGroup::Size, Vec::new()),
            ["ext:mp4", "-attr:system", "type:video"],
            "a group cleared leaves no chip"
        );
    }

    /// § 6.6 Rules: one choice is enough within a group (Video or Images, one chip), and the groups all hold (each its
    /// own chip, read back into one filter).
    #[test]
    fn or_within_a_group_and_across_groups() {
        let chips = edited(&[], FilterGroup::Type, NOW, |panel| {
            panel.filter.categories = vec![FileCategory::Video, FileCategory::Image];
        });
        assert_eq!(chips, ["type:video,image"]);
        let chips = edited(&chips, FilterGroup::Size, NOW, |panel| {
            panel.filter.size = SIZE_CHOICES[2].clone();
        });
        assert_eq!(chips, ["type:video,image", "size:>1GB"]);
        let Panel { filter, .. } = read(&chips, NOW);
        assert_eq!(
            filter.categories,
            [FileCategory::Video, FileCategory::Image]
        );
        assert_eq!(filter.size, GB + 1..=u64::MAX);
    }

    /// A change in one group writes only that group: a chip of another group stays as it was written (`age:` is not
    /// turned into dates).
    #[test]
    fn a_change_writes_only_its_group() {
        let chips = words(&["age:>1y", "ext:mp4"]);
        let chips = edited(&chips, FilterGroup::Type, NOW, |panel| {
            panel.filter.extensions.clear();
        });
        assert_eq!(chips, ["age:>1y"]);
    }

    /// The other attributes, not in the panel, stay written when one of the panel's changes.
    #[test]
    fn an_attribute_changed_keeps_the_others() {
        let chips = words(&["attr:readonly"]);
        let chips = edited(&chips, FilterGroup::Attributes, NOW, |panel| {
            set_attribute(&mut panel.filter, 1, AttrState::Without);
        });
        assert_eq!(chips, ["attr:readonly", "-attr:system"]);
        let filter = read(&chips, NOW).filter;
        assert_eq!(
            filter.attributes[Attribute::System as usize],
            AttrState::Without
        );
    }

    /// § 6.6: the extensions field takes `.mp4, .mkv` and refuses what is no extension.
    #[test]
    fn the_extensions_field_reads_a_list() {
        let typed = typed_extensions(".mp4, .MKV", NOW).expect("two extensions");
        let names: Vec<&str> = typed.iter().map(|extension| extension.as_str()).collect();
        assert_eq!(names, ["mp4", "mkv"]);
        assert!(typed_extensions("", NOW).is_none());
        assert!(typed_extensions("mp4.old", NOW).is_none(), "a dot inside");
    }

    /// § 6.6: the size choices are the spec's, and the fields say them back.
    #[test]
    fn the_size_choices_and_fields_say_the_same_size() {
        assert_eq!(size_choice(&SIZE_CHOICES[1]), 1);
        assert_eq!(size_choice(&(0..=MB - 1)), 4, "< 1 MB");
        assert_eq!(size_choice(&(5..=6)), -1, "a span of the fields");
        assert_eq!(
            size_fields(&SIZE_CHOICES[2]),
            ("1GB".to_owned(), String::new())
        );
        assert_eq!(
            size_fields(&(0..=MB - 1)),
            (String::new(), "1MB".to_owned())
        );
        assert_eq!(
            typed_size("500 MB", "2 GB", NOW),
            Some(500 * MB..=2 * GB),
            "both ends included"
        );
        assert_eq!(
            typed_size("1 GB", "", NOW),
            Some(SIZE_CHOICES[2].clone()),
            "one end alone is past it"
        );
        assert_eq!(typed_size("", "", NOW), Some(0..=u64::MAX));
        assert_eq!(typed_size("big", "", NOW), None);
        let span = typed_size("500MB", "2GB", NOW).expect("a span");
        assert_eq!(size_fields(&span), ("500MB".to_owned(), "2GB".to_owned()));
    }

    /// The age buckets' dates agree with `age_bucket`: the first and the last second of a run are in its buckets, the
    /// seconds around it are not.
    #[test]
    fn an_age_run_holds_its_buckets_dates() {
        for newest in 0..super::AGES {
            for oldest in newest..super::AGES {
                let range = ages_range(newest, oldest, NOW);
                let (start, end) = (*range.start(), *range.end());
                assert!((newest..=oldest).contains(&age_bucket(end.min(NOW), NOW)));
                assert!((newest..=oldest).contains(&age_bucket(start, NOW)));
                if start > 0 {
                    assert_eq!(age_bucket(start - 1, NOW), oldest + 1);
                }
                if end < NOW {
                    assert_eq!(age_bucket(end + 1, NOW), newest - 1);
                }
            }
        }
    }

    /// The ages on are read back from the range, also once written as whole days.
    #[test]
    fn the_ages_on_are_read_back_from_the_dates() {
        assert!(ages_on(&(0..=u32::MAX), NOW).is_empty(), "every date");
        let range = ages_range(1, 3, NOW);
        assert_eq!(ages_on(&range, NOW), [1, 2, 3]);
        let chips = edited(&[], FilterGroup::Modified, NOW, |panel| {
            panel.filter.modified = range.clone();
        });
        let written = read(&chips, NOW).filter.modified;
        assert_eq!(ages_on(&written, NOW), [1, 2, 3], "{chips:?}");
    }

    /// Turning an age on fills the ages between; turning off one inside the run keeps the newer side; the last one off
    /// lets every date through.
    #[test]
    fn the_ages_on_stay_a_run() {
        let mut modified = 0..=u32::MAX;
        toggle_age(&mut modified, 1, true, NOW);
        toggle_age(&mut modified, 4, true, NOW);
        assert_eq!(ages_on(&modified, NOW), [1, 2, 3, 4]);
        toggle_age(&mut modified, 3, false, NOW);
        assert_eq!(ages_on(&modified, NOW), [1, 2]);
        toggle_age(&mut modified, 1, false, NOW);
        assert_eq!(ages_on(&modified, NOW), [2]);
        toggle_age(&mut modified, 2, false, NOW);
        assert_eq!(modified, 0..=u32::MAX);
    }

    /// § 6.6: the dates' fields read a day, a month or a year, both ends included, and say them back as days.
    #[test]
    fn the_date_fields_read_periods_and_say_days() {
        let range = typed_dates("2025", "2026-11", NOW).expect("two periods");
        assert_eq!(
            date_fields(&range),
            ("2025-01-01".to_owned(), "2026-11-30".to_owned())
        );
        let from = typed_dates("01/11/2026", "", NOW).expect("a day");
        assert_eq!(*from.end(), u32::MAX);
        assert_eq!(date_fields(&from).0, "2026-11-01");
        let start = i64::from(*from.start());
        assert_eq!(
            local_day(start, offset_at),
            local_day(start - 1, offset_at) + 1,
            "the day's first second, in this PC's zone"
        );
        assert_eq!(typed_dates("soon", "", NOW), None);
    }
}
