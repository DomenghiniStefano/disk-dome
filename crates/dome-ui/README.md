# Dome UI

The design system of the Dome apps: a Slint library (`ui/`, imported as `@dome-ui`) and its Rust half (`src/`).
Nothing in it knows DiskDome's screens, drives or scans; it moves to its own repository with the second Dome app,
and the name is provisional. One family in it is about files, on purpose: the file data (`Data` and its
`FileCategory`, `DataShade`, `DataPalette`, `MapStyle` and `AgeBucket`, `ui/tokens/data.slint`), the `Treemap`, whose
name tiers follow the `diskdome-treemap` crate's, and the Table's kinds of entry and badges (`TableEntryKind`,
`TableBadge`: links, online-only files, unreadable folders, hard links, rebuildable folders). A Dome app that shows
files colours, maps and lists them the same way; whether that family stays in Dome UI or becomes a library of its own
is decided with the second Dome app.

Where each kind of fact lives: a value, with its use and reason, in its token file (`ui/tokens/`); the rules, the
checks with their blind spots and the Slint traps in `docs/slint.md`; what a component does in its tests and the
header comment of its file (its interface and what it does not do yet); the shared states in `docs/screens.md` § 5;
the look on the canvas «DiskDome — design system»
(https://claude.ai/artifact/9uEkqjsB82zrQAAr9x97CD); the reasons in `docs/decisions.md`; open design questions for
the designer in `docs/design-questions.md`. This file is the map.

## Using it from an app

- `build.rs`: `with_library_paths({"dome-ui": "<path>/crates/dome-ui/ui/slint-project.json"})`; the `.slint` files
  import `from "@dome-ui"`. The project file names `index.slint` as the library's main file and makes every other
  file private: the compiler refuses them.
- Rust: depend on `dome-ui`, then `dome_ui::install!(crate::generated);` in one module (the path of the app's
  generated Slint module) writes `install(window)`; every window calls it once.
- Translations: the components' `@tr` strings are compiled with the app and go in the app's `.po`.

## Folders

```
crates/dome-ui/                  the design system (package `dome-ui`)
  README.md                      this map
  src/                           the Rust half: what Slint cannot compute, as pure functions, one module per
                                 component with the macro that wires it (`menu.rs` and `menu_nav!`),
                                 `model.rs` (a model read with tracking, for a binding), and
                                 `install!` in lib.rs, the one list of the globals a window wires
  ui/
    slint-project.json           the library: main file index.slint
    index.slint                  the only file an app imports, as `@dome-ui`; exports each file on one line
                                 with its enums
    tokens/                      typed globals, the only place with literal colours, lengths and durations, and
                                 the source of every value (each token's comment says what it is for):
      theme.slint                  `Theme`: the colour roles per theme; `Palette`, the primitive ramps, private
      data.slint                   `Data`: file categories and age; `FileCategory`, `DataPalette`, `MapStyle`
      spacing.slint                `Spacing`: the grid and the spacing roles
      size.slint                   `Size`: control, row, bar, panel and window sizes; the density switch;
                                   `PhysicalPixel`
      radius.slint                 `Radius`: corner radii
      border.slint                 `Border`: edge widths, the focus gap
      shadow.slint                 `Shadow`: the shadows' offset and blur (their colour is `Theme.shadow`)
      opacity.slint                `Opacity`: disabled, pending, dimmed, included
      layers.slint                 `Layers`: the `z` order inside the content
      type.slint                   `Type`: the font and the steps; `TypeStep`
      motion.slint                 `Motion`: durations and easing
    kit-state.slint, notice.slint, popup.slint
                                 the enums a primitive needs too, so they cannot live in a component's file
                                 (`KitState`, `NoticeKind`, `PopupSide`, `PopupAlign`)
    tones.slint                  `InkTone` and its colour, shared by `Label` and `Icon`
    control-size.slint           `ControlSize` (`small` `normal` `large`) and `ControlLook.height`, shared by the
                                 ToggleButton, the SegmentedControl, the Select and the Button's own `ButtonSize`
    input-mode.slint             `InputMode.keyboard`: the focus ring shows only while the user moves with the
                                 keyboard (`docs/slint.md` › Borders and focus)
    modal.slint                  `Modal`: how many dialogs are open; the window's chrome they leave uncovered (an
                                 app's title bar, the close caption button) reads it to stay inert
    icons/                       the Lucide SVGs (version pinned in `icons.slint` and `THIRD_PARTY.md`) and
                                 `global Icons`, one property per file
    primitives/                  the behaviour components share, never used by screens
    components/<name>/           one folder per component or family sharing parts, its enums in its files
crates/dome-ui-harness/          the components' test windows (`ui/kit-<name>-harness.slint`, each built
                                 on its own, listed in `ui/harness.slint`) and their off-screen tests
                                 (`tests/<name>_headless.rs`), built without the app or the Kit
crates/dome-ui-headless/         the off-screen Slint platform of every UI test: the software renderer into a buffer,
                                 and the tests' helpers (gestures, pixels, `lengths`, `waits`, `access` behind
                                 `testing`)
crates/ui/ui/kit/                the Kit window (in the app, behind the `kit` feature)
crates/ui/ui/components/         DiskDome's own components, built only from `@dome-ui`
```

The primitives (`ui/primitives/`): `FocusTarget` (one keyboard stop, and Esc on its control's showing tooltip),
`Pressable` (pointer + keyboard, the states of § 5), `Cursor` (the hand over what acts on a click, which `Pressable` and
every other clickable pointer area read), `RovingGroup` (a group with one Tab stop: its arrows, Home / End,
choice and tooltip index), `FocusSentinel` (a zero-size focus stop: a focus trap's ends, a first stop), `FocusRing`,
`ProgressRing`, `PointerShield` (an area that keeps every press, hover and wheel off what is under it: a dialog's scrim,
a title bar under a dialog), `StateLook` (the hover and press veil of a control with no fill at rest, the steps of a
filled control's fill, the look of a chosen item, the fade of what is disabled), `Faded` (a control's content, faded
as one while it is disabled), `Described` (a control's tooltip and shortcut as its screen reader description),
`TabMark` (the current tab's
`accent` mark), `TabFocusRing` (a tab's focus ring, inside the tab and above its mark), `TextEntry` (the one editable
text, which like `Label` sets font properties, and whose Tab out turns the keyboard flag on), `placement.slint` (`Viewport` and
`Placement`: where a popup goes, `docs/slint.md` › Layers and collisions), `PopupSurface` (the floating surface),
`FieldFrame` (a field's box), `Wait` (a one-shot wait, the one `Timer` of Dome UI), `Typeahead` (a type-ahead's
letters), `BarTrack` (a bar's track and fill, `UsageBar`'s and the table's), and the globals `NoticeLook` (a
notice's colours, icon and announcement), `BarValue` (how much of its track a bar fills), `PointerDrag` (the drag
the pointer holds, which an Esc heard by `DomeWindow` puts back, and when a press becomes one), `FocusKeys` (whether a
key moves the focus, and whether it is Shift+Tab, in either form Slint sends) and `TooltipLayer` (the window's one
tooltip, drawn by `DomeWindow` or by the popup it is in, and put away by `dismiss()`). `KitItem` (in
`kit-state.slint`) is a group's forced Kit item.
`index.slint` also exports `Pressable`, `FocusTarget`, `RovingGroup`, `FocusRing`, `ProgressRing`, `PointerDrag`,
`PointerShield`, `StateLook`, `TabMark` and `TabFocusRing` for an app's own components; screens never use them.

## Run-time switches

Set by Rust from the settings; every value that depends on them is a conditional binding in the token file, so
switching redraws without restarting, and no component reads them to pick a look (rule `switch-branch` for the
theme and the density).

| Switch | Values | What it changes |
| --- | --- | --- |
| `Theme.mode` | `dark` (default), `light`; «System» follows Windows | every colour role of `Theme` (each picks a `Palette` ramp per theme) |
| `Size.compact` | `false` (normal), `true` | the sizes that have a compact value |
| `Data.palette` | `standard`, `soft`, `vivid` | the category colours (`DataPalette`'s transform), set from the settings; nothing reads it yet: every palette shows the standard colours |
| `Data.style` | `vignette` (default) … `folders` | the map's style (`docs/screens.md` § 4.4), set from the settings; Explore's map is drawn in it (`ExploreApi.map-style`) |
| `Motion.reduced` | `true` when Windows' «Animation effects» is off | the animations (`fast`, `base`, `slow`, `progress-sweep`, `spin`) become 0; the waits stay |
| `InputMode.keyboard` | set by a navigation key, cleared by a pointer press | whether focus rings show |
| `Modal.open-count` | raised and lowered by each live `Dialog` as it opens and closes, lowered by `ModalWatch` for one removed while open | above 0, an app's title bar is inert and the close caption button cancels the dialog opened last |

## Components

One line per component: what it is for · its file under `ui/` · its Kit section in `crates/ui/ui/kit/` · its
off-screen test (in `crates/dome-ui-harness/tests/` unless a path says otherwise). A component's behaviour is in its
header comment and its test.

| Component | What for | File | Kit section | Test |
| --- | --- | --- | --- | --- |
| `Badge` | a short state or count beside a name (behaviour: its header comment and its test) | `components/badge/badge.slint` | `kit-text-bits-section.slint` | `text_bits_headless.rs` |
| `BarSeparator` | the line between groups of a bar; behaviour: its header comment and its test | `components/bar-separator/bar-separator.slint` | `kit-bars-section.slint` | `bars_headless.rs` |
| `Breadcrumb` | a path whose segments fold into «…» when narrow (fit in `src/breadcrumb.rs`; behaviour: its header comment and its test) | `components/breadcrumb/breadcrumb.slint` | `kit-text-bits-section.slint` | `text_bits_headless.rs` |
| `Button` | an action, in its variants and sizes (parts in `button-content.slint`; behaviour: its header comment and its test) | `components/button/button.slint` | `kit-button-section.slint` | `button_headless.rs` |
| `CaptionButtons` | a window's minimise, maximise / restore and close, as Windows 11 draws them (behaviour: its header comment and its test) | `components/caption-buttons/caption-buttons.slint` | `kit-bars-section.slint` | `caption_buttons_headless.rs` |
| `Card`, `CardDescription`, `CardFooter` | a framed group of content, clickable or not, with its description and footer (behaviour: its header comment and its test) | `components/card/card.slint` | `kit-cards-section.slint` | `cards_headless.rs` |
| `BarChart`, `ChartBar` | bars of one value each over a baseline with their labels, one keyboard group, a click or Enter selects (heights and columns in whole pixels; behaviour: its header comment and its test) | `components/chart/bar-chart.slint` | `kit-chart-section.slint` | `chart_headless.rs` |
| `DivergingBars`, `ChartDelta` | changes per row, grown right and shrunk left of a central axis, the value at each bar's end, ↑ ↓ walk the rows (the widest change in `src/chart.rs`) | `components/chart/diverging-bars.slint` | `kit-chart-plots-section.slint` | `chart_plots_headless.rs` |
| `Heatmap`, `ChartCell` | cells in columns (a calendar's weeks) in five steps from `bar-track` to `chart-space`, arrows walk the grid | `components/chart/heatmap.slint` | `kit-chart-plots-section.slint` | `chart_plots_headless.rs` |
| `LineChart`, `ChartAxis`, `ChartScale`, `ChartPoint`, `ChartTick`, `ChartDots` | a line on linear or log axes with a lighter trend, reference lines and clickable points (plot shared with ScatterChart in `chart-plot.slint`; places and the line in `src/chart.rs`) | `components/chart/line-chart.slint` | `kit-chart-plots-section.slint` | `chart_plots_headless.rs` |
| `ScatterChart` | dots on linear or log axes with a highlighted quadrant, one keyboard group | `components/chart/scatter-chart.slint` | `kit-chart-plots-section.slint` | `chart_plots_headless.rs` |
| `Sparkline` | a trend in a small box, a line with no axes | `components/chart/sparkline.slint` | `kit-chart-section.slint` | `chart_headless.rs` |
| `StackedBar`, `ChartSegment` | the parts of a whole side by side in one bar, one keyboard group, «label: detail» in the tooltip (spans in `src/chart.rs`) | `components/chart/stacked-bar.slint` | `kit-chart-section.slint` | `chart_headless.rs` |
| `StatTile` | one figure and its caption, the figure said whole in a tooltip when cut | `components/chart/stat-tile.slint` | `kit-chart-section.slint` | `chart_headless.rs` |
| `ChipGroup` | chips as one keyboard group from `[ChipGroupItem]`, toggles (any number on) or removable filters (walk in `src/chip_group.rs`); behaviour: its header comment and its test | `components/chip/chip-group.slint` | `kit-text-bits-section.slint` | `chip_group_headless.rs` |
| `Chip` | a filter or a value that can be removed, a toggle, or a saved filter that can be renamed (behaviour: its header comment and its test) | `components/chip/chip.slint` | `kit-text-bits-section.slint` | `text_bits_headless.rs` |
| `Checkbox` | on, off or mixed, on the shared `choice-row.slint`; behaviour: its header comment and its test | `components/choice/checkbox.slint` | `kit-choice-section.slint` | `choice_headless.rs` |
| `RadioGroup` | one of several items from `[RadioItem]` (walk in `src/radio.rs`); behaviour: its header comment and its test | `components/choice/radio-group.slint` | `kit-choice-section.slint` | `choice_headless.rs` |
| `Switch` | a setting that applies at once; behaviour: its header comment and its test | `components/choice/switch.slint` | `kit-choice-section.slint` | `choice_headless.rs` |
| `Combobox` | a `Select` whose list has a search field on top; behaviour: its header comment and its test | `components/combobox/combobox.slint` | `kit-combobox-section.slint` | `combobox_headless.rs` |
| `Dialog` | a modal window inside the window (behaviour: its header comment and its test) | `components/dialog/dialog.slint` | `kit-dialog-section.slint` | `dialog_headless.rs` |
| `DismissButton` | the close `x` of a chip, a tab or a notice, `small` or `normal` (a chip's `pencil` too); behaviour: its header comment and its test | `components/dismiss-button/dismiss-button.slint` | `kit-dismiss-button-section.slint` | `dismiss_button_headless.rs` |
| `DomeWindow` | the window every screen inherits: tells the popups its size, draws the tooltip layer (`TooltipHost`), hears the keys its content leaves (`key-pressed`, the window's shortcuts) | `components/dome-window/dome-window.slint` | `kit.slint` (the Kit window itself) | `tooltip_headless.rs` |
| `EmptyState` | what a view shows with nothing in it; behaviour: its header comment and its test | `components/empty-state/empty-state.slint` | `kit-cards-section.slint` | `cards_headless.rs`, `kit_notice_headless.rs` (`crates/ui`) |
| `TextField` | a text input with its `FieldLabel` and `FieldMessage` (its leading icon, `field-icon.slint`, is the SearchField's too; its error in a bubble, `field-error-bubble.slint`, is the SearchField's too; behaviour: its header comment and its test) | `components/field/text-field.slint` | `kit-textfield-section.slint` | `textfield_headless.rs` |
| `FormRow` | a settings row: a label (and a description) beside the control it names, the TextField's label at its start too (behaviour: its header comment and its test) | `components/field/form-row.slint` | `kit-textfield-section.slint` | `form_row_headless.rs` |
| `Icon` | a Lucide icon at a size and tone, or a category's colour | `components/icon/icon.slint` | `kit-icon-section.slint` | `icon_headless.rs` |
| `Kbd`, `KbdGroup` | a key, or a shortcut of several keys (behaviour: its header comment and its test) | `components/kbd/kbd.slint` | `kit-text-bits-section.slint` | `text_bits_headless.rs` |
| `Label` | every text, at a `TypeStep` and an `InkTone` (behaviour: its header comment and its test) | `components/label/label.slint` | `kit-label-section.slint` | `label_headless.rs` |
| `SelectableLabel` | text that can be selected and copied | `components/label/selectable-label.slint` | `kit-label-section.slint` | `label_headless.rs` |
| `Menu` | the popup menu, three levels (walk in `src/menu.rs`; its popup with the fade out, `anchored-popup.slint`, is the SearchField suggestions' too) | `components/menu/menu.slint` | `kit-menu-section.slint` | `menu_headless.rs` |
| `MenuList`, `MenuFrame` | the entries from `[MenuEntry]` (rows the owner can remove, `removable`; only the rows in view built) and the level-1 surface, for a popup of its own (types and globals in `menu-types.slint`, the row in `menu-row.slint`) | `components/menu/menu-list.slint` | `kit-menu-section.slint` | `menu_headless.rs`, `long_list_headless.rs` |
| `ContextMenu` | a menu on right click, a long touch or pen press, the Menu key or Shift+F10 | `components/menu/context-menu.slint` | `kit-menu-section.slint` | `menu_headless.rs` |
| `MenuButton` | a button that opens a menu (its key shell, `menu-trigger.slint`, is the Select's too; its «⋯» preset, `overflow-button.slint`, is the overflow of Tabs and Breadcrumb) | `components/menu/menu-button.slint` | `kit-menu-section.slint` | `menu_headless.rs` |
| `InfoBar` | a message in the bars, with `NoticeIcon`, `primitives/notice-look.slint` and `NoticeCopy` (`notice-copy.slint`: the text selectable, «Copy the text» in its context menu, the Toast's too); behaviour: its header comment and its test | `components/notice/info-bar.slint` | `kit-alerts-section.slint` | `alerts_headless.rs`, `kit_notice_headless.rs` (`crates/ui`) |
| `Toast` | a notice over the content, timed by `ToastClock`; behaviour: its header comment and its test | `components/notice/toast.slint` | `kit-alerts-section.slint` | `alerts_headless.rs`, `kit_notice_headless.rs` (`crates/ui`) |
| `OptionCardGroup` | a choice among cards, as rows or as tiles with a picture; behaviour: its header comment and its tests | `components/option-card-group/option-card-group.slint` | `kit-cards-section.slint` | `cards_headless.rs`, `option_card_headless.rs` |
| `PanelHeader` | the bar above a panel: the screen's controls leading, the panel's tools at the end; behaviour: its header comment and its test | `components/panel-header/panel-header.slint` | `kit-bars-section.slint` | `bars_headless.rs` |
| `Popup` | a panel of free content beside the element it opens from, as Radix's Popover (its popup and fade, `menu/anchored-popup.slint`; behaviour: its header comment and its test) | `components/popup/popup.slint` | `kit-popup-section.slint` | `popup_headless.rs` |
| `ProgressBar` | progress, measured or not, running, paused or failed; behaviour: its header comment and its test | `components/progress-bar/progress-bar.slint` | `kit-progress-section.slint` | `progress_headless.rs` |
| `ScrollArea` | content that scrolls under our bars, one axis or both; behaviour: its header comment and its test | `components/scroll-area/scroll-area.slint` | every `KitScrollDemo` of `kit-scrollbar-section.slint`, the Kit page | `scroll_area_headless.rs` |
| `ScrollBar` | vertical or horizontal scrolling; behaviour: its header comment and its test | `components/scroll-bar/scroll-bar.slint` | `kit-scrollbar-section.slint` | `scroll_headless.rs` |
| `SearchField` | search with its toggles, chips, suggestions and recent searches (behaviour: its header comment and its tests, `search_headless.rs`, `search_suggestions_headless.rs`, `search_chips_headless.rs`, `search_recent_headless.rs`) | `components/search-field/search-field.slint` | `kit-search-section.slint` | `search_headless.rs` |
| `SegmentedControl` | one of a few options side by side (walk in `src/segmented.rs`; behaviour: its header comment and its test) | `components/segmented-control/segmented-control.slint` | `kit-segmented-section.slint` | `segmented_headless.rs` |
| `Select` | one item from a list (answers in `src/select.rs`; behaviour: its header comment and its test) | `components/select/select.slint` | `kit-select-section.slint` | `select_headless.rs` |
| `Splitter` | the handle between two panels, in pixels or percent, a pane that can close; behaviour: its header comment and its tests, `bars_headless.rs`, `splitter_headless.rs` | `components/splitter/splitter.slint` | `kit-bars-section.slint` | `splitter_headless.rs` |
| `StatusBar`, `StatusBarItem` | the bar at the window's bottom and its items; behaviour: its header comment and its test | `components/status-bar/status-bar.slint` | `kit-bars-section.slint` | `bars_headless.rs` |
| `Table` | the virtual table (types in `table-types.slint`, globals in `table-look.slint`, parts in `table-cell.slint`, `table-name.slint`, `table-header.slint`, `table-row.slint`, `table-fit.slint`, `table-actions.slint`; selection in `src/table.rs`, columns in `src/table_columns.rs`, the type-ahead's index over millions of rows in `src/table_typeahead.rs`; behaviour: its header comment and its tests, `crates/ui/tests/table_*_headless.rs`; a `path` column's middle elision: `table_path_headless.rs`; the rename with F2, given up when rows are inserted or removed, ended by the app before it re-sorts or refreshes its rows in place: `table_rename_headless.rs`) | `components/table/table.slint` | `kit-table-section.slint` | `crates/ui/tests/table_headless.rs` |
| `Tabs`, `TabPanel` | tabs and the content of one (walk in `src/roving.rs`; behaviour: its header comment and its test) | `components/tabs/tabs.slint` | `kit-tabs-section.slint` | `tabs_headless.rs` |
| `ToggleButton` | a button that stays on or off (behaviour: its header comment and its test) | `components/toggle-button/toggle-button.slint` | `kit-toggle-section.slint` | `toggle_headless.rs` |
| `ToolBar` | a bar of tools, horizontal or vertical, one Tab stop walked by the arrows, whose extra items fold into «⋯» (fit and walk in `src/tool_bar.rs`; behaviour: its header comment and its tests, `bars_headless.rs`, `tool_bar_headless.rs`) | `components/tool-bar/tool-bar.slint` | `kit-bars-section.slint` | `tool_bar_headless.rs` |
| `Tooltip`, `TooltipBubble` | the hint of a control, drawn by `DomeWindow`, or over a popup by its `TooltipHost` (`tooltip-host.slint`) | `components/tooltip/tooltip.slint` | `kit-tooltip-section.slint` | `tooltip_headless.rs` |
| `Treemap` | the map: an image of the buffer the app draws, with outlines and names (behaviour: its header comment and its test; what a screen reader hears: `crates/ui/tests/kit_gestures_headless.rs`) | `components/treemap/treemap.slint` | `kit-treemap-section.slint` | `treemap_headless.rs` |
| `UsageBar` | used against free space; behaviour: its header comment and its test | `components/usage-bar/usage-bar.slint` | `kit-progress-section.slint` | `progress_headless.rs` |

What a component asks Rust for (Slint has no loops, no recursion, no prefix test) is a global answered by a module of
`src/` and wired by its macro, all listed in `install!`: `BreadcrumbFit` (`breadcrumb.rs`, `breadcrumb_fit!`),
`ChartPath` (`chart.rs`, `chart_path!`: the charts' tallest and widest value, the stacked bar's spans, the sparkline's
and a line chart's path, and where a value falls on a linear or log axis),
`ChildWidths` (`child_widths.rs`, `child_widths!`: the widths the breadcrumb's segments and the toolbar's items hand
over, `primitives/child-widths.slint`), `ChipGroupNav` (`chip_group.rs`, `chip_group_nav!`), `ElideNav` (`elide.rs`,
`elide_nav!`: a path shortened in the middle, which Slint cannot), `MenuNav` (`menu.rs`, `menu_nav!`, which also joins
two lists of entries), `PopupPress` (`popup.rs`, `popup_press!`: a click outside a combo box's list sent again to the window),
`OptionCardNav` and `RadioNav` (`radio.rs`, `option_card_nav!`, `radio_nav!`), `SegmentedNav` (`segmented.rs`,
`segmented_nav!`), `SelectNav` (`select.rs`, `select_nav!`), `TabNav` (`roving.rs`, `tab_nav!`, which also builds the
tabs' «⋯» menu, `tab_menu_entries`, for any bar of tabs), `TableNav` (`table.rs`, `table_nav!`) and `ToolBarFit`
(`tool_bar.rs`, `tool_bar_fit!`). `roving.rs` is the walk the segmented control, the radios, the option cards, the
chips of a chip group, the tabs and the toolbar share; `typeahead.rs` is the type-ahead the menus, the Select and the
table share, over text folded by `fold.rs` (no case, no accents); `to_int` and `to_count` (in `lib.rs`) are the one
saturated `usize` → Slint `int` and back.

DiskDome's own components, in `crates/ui/ui/components/` with their tests in `crates/ui/tests/`: `DriveTabs`,
`DrivePicker`, `DriveCard` (`kit-drives-section.slint`; `drive_tabs_headless.rs`, `drive_picker_headless.rs`,
`drive_card_headless.rs`), `ViewSwitch` and `ActionProgress` (`kit-views-section.slint`; `view_switch_headless.rs`,
`action_progress_headless.rs`).

## The Kit

`cargo run -p diskdome-ui --features kit -- --kit` (debug builds only), in the app, `crates/ui/ui/kit/`; its rules are
`docs/slint.md` › The Kit. `kit.slint` is the window and an index of the component sections (every component shows
each state through `kit-state: KitState`, Kit only; screens leave it `live`); `kit-tokens.slint` draws every token
(a new token gets its line in `KitTokenData`, shown in units of `Size.unit` and `Motion.unit`); `kit-review.slint` is
the review board (`KitReview.issues`, «Now» and «Proposal» drawn with the real components, counted by `src/kit.rs` for
the top bar); `kit-text.slint` is «Text and digits» (test 7 of § 12: the steps at 12–13 px, a tree total in bold, a
live tabular-digits check); a component's sections live in their own file, `kit-<component>-section.slint`, with its
own data, placed by `kit.slint`; `kit-data.slint` holds the states and tones several sections share; `kit-parts.slint`
the Kit's own layout pieces and `KitSearch`, the top bar's search over section titles (Rust answers the match, plain
text or regular expression).

## Tests and checks

The rules are checked by `crates/ui/tests/design_conventions.rs` and `design_cross_checks.rs` (`docs/slint.md` ›
Automatic checks); the spacing names and compact ≤ normal by `design_tokens.rs`, the contrasts by
`design_contrast.rs`, the icon set by `design_icons.rs`; the Kit's keyboard and pointer behaviour off screen by
`kit_headless.rs` and `kit_gestures_headless.rs` (`DOME_UI_SHOTS=<folder>` saves screenshots); the pairs of
`scripts/kit-compare.map` by `kit_compare_headless.rs` (`DISKDOME_KIT_COMPARE=<folder>` saves their shots for
`scripts/kit-compare.mjs`, the Kit beside the design canvas); each component on
its own test window by its test, as the table above says. A component's test round without building the app:
`cargo test -p dome-ui-harness --test <name>_headless`.

## How to add a component

A component adds new files and, to the files that list every component, **one line per list**. Each list holds one
item per line in byte order (capitals before lowercase: `TabNav` before `TableNav`), except the Kit window, which is
in drawing order; rule `sorted-lists` checks the `.slint` ones. So two components added on two branches do not touch
the same line; a conflict that remains is resolved by keeping both lines. Never add a second item to a line, and never
write a new component into a shared file. Then add its row to the table above.

| What | New file | One line in |
| --- | --- | --- |
| The component, with its enums | `dome-ui/ui/components/<name>/<name>.slint` | `dome-ui/ui/index.slint` (`export { …, its enums } from "components/<name>/<name>.slint";`) |
| Its Rust half | `dome-ui/src/<name>.rs`, with the macro that wires it (`<name>_nav!`), before its tests | `dome-ui/src/lib.rs` (`pub mod <name>;`) |
| Its wiring in the app and the test windows, when it has a Nav or Fit global | – | `ui/ui/app.slint` and `dome-ui-harness/ui/globals.slint` (the names in `export { … } from "@dome-ui"`), and in the `install!` macro of `dome-ui/src/lib.rs` (the only list; `ui/src/design_system.rs` and `dome-ui-harness`'s `test_window!` just call it) one line in each of its four groups: `use`, macro call, `where` bound, `install_…` call |
| Its Kit sections | `ui/ui/kit/kit-<name>-section.slint`, with its own data in a `Kit<Name>Data` global (the shared `KitData` holds only the states and the tones) | `ui/ui/kit/kit.slint` (one `import`, one `Kit<Name>Section { }` where it is drawn) |
| Its test window | `dome-ui-harness/ui/kit-<name>-harness.slint`, `dome-ui-harness/tests/<name>_headless.rs` (which includes its window: `dome_ui_harness::test_window!("kit-<name>-harness");`) | `dome-ui-harness/ui/harness.slint` (one `export`) |
| Its strings | – | none by hand: `./scripts/translations.ps1` adds them to the Italian `.po`, which it keeps sorted by component |
| An exception to a source rule | – | the sorted list of the rule in `ui/tests/design_conventions.rs` (`ALLOWED`, the owners lists `TEXT_OWNERS`, `IMAGE_OWNERS`, `POINTER_OWNERS`, `FOCUS_OWNERS`) or `ui/tests/design_cross_checks.rs` (`UNTESTED`) |

How it is built (variants as enums, looks from a pure-function global, behaviour from `primitives/`, text through
`Label`, icons through `Icon`, disabled as one `opacity`): `docs/slint.md` › Layers and files and › Components.
