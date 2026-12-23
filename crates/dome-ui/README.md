# Dome UI

The design system of the Dome apps (`docs/design-system.md`; every value, with its use and reason, in `ui/tokens/`): a
Slint library with its Rust half. Nothing in it is specific to DiskDome; it moves to its own repository with the second Dome app
(card https://trello.com/c/9yiz5cgx), and the name is provisional.

Using it from an app:

- `build.rs`: `with_library_paths({"dome-ui": "<path>/crates/dome-ui/ui/slint-project.json"})`; the `.slint` files
  import `from "@dome-ui"`. The project file makes every other file private: the compiler refuses them.
- Rust: depend on `dome-ui`, then `dome_ui::install!(crate::generated);` in one module (the path of the app's
  generated Slint module) writes `install(window)`; every window calls it once.
- Translations: the components' `@tr` strings are compiled with the app and go in the app's `.po`.
- A new component adds files and one line per shared list: `docs/slint.md` › «Where a new component registers».

The Slint half, in `ui/`:

- `index.slint` — the only file an app imports, as `@dome-ui`.
- `tokens/` — typed globals, the only place with literal colours, lengths and durations, and the source of every
  value (each token's comment says what it is for):
  `Theme` (colours per theme), `Data` (file categories, age), `Size` (spacing, sizes, density, radii, borders,
  opacity, layers), `Type` (font and type steps), `Motion` (durations, easing).
- Run-time switches set by Rust: `Theme.mode`, `Size.compact`, `Data.palette`, `Data.style`, `Motion.reduced`.
- `kit-state.slint`, `notice.slint`, `popup.slint` — the enums a primitive needs too (`KitState`, `NoticeKind`,
  `PopupSide` and `PopupAlign`), so they cannot live in a component's file; every other variant or size
  (`ButtonVariant`…) is an enum declared in its component's file. `TypeStep` is in `tokens/type.slint`.
- `tones.slint` — `InkTone` and its colour, shared by `Label` and `Icon`.
- `input-mode.slint` — `InputMode.keyboard`: the focus ring shows only while the user moves with the keyboard (§ 3.7).
- `icons/` — the Lucide SVGs (version pinned in `icons.slint` and `THIRD_PARTY.md`) and `global Icons`, one
  property per file.
- `components/` — one folder per component of § 5, or per family sharing parts (`button/`, `choice/`, `field/`,
  `label/`, `menu/`, `notice/`, `status-bar/`, `tool-bar/`, `tooltip/`), each file exported through `index.slint`
  with its enums: `Label`, `SelectableLabel` (text
  that can be selected and copied), `Icon`, `Button`,
  `SegmentedControl`, `Tabs` and `TabPanel` (§ 5.7), `ToggleButton`, `SearchField`, `ScrollBar` (vertical or horizontal), `DomeWindow` (the window
  every screen inherits: it tells the popups its size), and the menu (§ 5.16): `MenuFrame` (the level-1 surface),
  `MenuList` (entries from `[MenuEntry]`), `Menu` (the popup, three levels), `ContextMenu` (right click, Menu key,
  Shift+F10), `MenuButton`, and the tooltip (§ 5.17): `Tooltip` (inside a control; `Button` and `ToggleButton`
  have it through `tooltip`) and `TooltipBubble`, drawn by `DomeWindow` from `primitives/tooltip-layer.slint`.
  The choice controls (§ 5.8): `Checkbox` (three states), `RadioGroup` (items from `[RadioItem]`) and `Switch`, drawn
  on one shared row (`choice/choice-row.slint`, private).
  `Select` (§ 5.5) and `Combobox`, a `Select` whose list has a search field on top (the `Menu`'s `searchable`); its
  filter, the marked list and the closed type-ahead are answered by `src/select.rs` (`SelectNav`, wired by `select_nav!`).
  The virtual table (§ 5.10): `Table`, its columns from `[TableColumn]` and its rows from `[TableRow]`, read only
  for the rows in view, gliding to a place a page away or less; its selection is kept in Rust by `src/table.rs` (`TableSelection`, as
  row ranges), which the app applies to each `TableGesture` the table reports. Its columns (order, widths, visibility)
  are kept in Rust by `src/table_columns.rs` (`TableColumns`, the minimums a column declares, the stretch column, the
  drop slot, a row's cells in the shown columns' order); what a column holds is its `TableColumnKind`, which decides its cells, side, first sort and narrowest
  width, and `column-picker` turns the Columns… button on; the table reports a resize, a drag or a menu tick and draws the `columns` the app gives back.
  `column-resize`, `column-reorder` and `column-sort` (on by default) turn off the grips, the header drag and the sort
  for a list whose columns stay as the screen set them.
  The notices (§ 5.19, § 5.20): `InfoBar` (a message in the bars) and `Toast` (laid by the screen over the area
  between its bars; `show(ToastNotice)`, its time by `ToastClock`), sharing `NoticeIcon` (private) and
  `primitives/notice-look.slint`.
  The map's view (§ 5.11): `Treemap`, an image of the buffer the app draws, with the hover and selection outlines and
  the names over it (`TreemapRect`, `TreemapLabel`); it reports its size and every pointer position in physical pixels
  of the buffer (`PhysicalPixel`, the library's one `phx`, in `tokens/size.slint`) and holds no layout: the app finds the
  rectangle under a point.
- `SegmentedNav`, `RadioNav` and `TabNav` — the walk over a group with one Tab stop (a segmented control's segments,
  a radio group's items, the tabs), skipping disabled items, answered by `src/roving.rs` and wired by
  `segmented_nav!`, `radio_nav!` and `tab_nav!` (which also builds the tabs' «⋯» menu).
- `MenuNav` (in `menu/menu-list.slint`) — what Slint cannot compute (no loops, no prefix test): the walk over a menu's
  entries, its type-ahead and `toggled`, answered by `src/menu.rs` and wired by `menu_nav!`.
- `primitives/` — the behaviour components share, never used by screens: `FocusTarget` (one keyboard stop),
  `Pressable` (pointer + keyboard, the states of § 5), `FocusRing`, `TextEntry` (the one editable text, which like
  `Label` sets font properties), `placement.slint` (`Viewport` and `Placement`: where a popup goes, § 3.11).
- The Kit window (§ 9) lives in the app, `crates/ui/ui/kit/`: `cargo run -p diskdome-ui --features kit -- --kit`. `kit.slint` is the window
  and an index of the component sections (every component shows each state through `kit-state: KitState`, Kit only; screens
  leave it `live`); `kit-tokens.slint` draws every token (a new token gets its line in `KitTokenData`, shown in
  units of `Size.unit` and `Motion.unit`); `kit-review.slint` is the review board (`KitReview.issues`, «Now» and
  «Proposal» drawn with the real components, counted by `src/kit.rs` for the top bar); `kit-text.slint` is «Text and
  digits» (test 7: the steps at 12–13 px, a tree total in bold, a live tabular-digits check);
  a component's sections live in their own file, `kit-<component>-section.slint` (`kit-choice-section.slint`), with its own data, instantiated
  by `kit.slint`; `kit-data.slint` the states and tones several sections share; `kit-parts.slint` the Kit's own layout pieces and `KitSearch`, the top bar's search over section titles (Rust
  answers the match, plain text or regular expression).

How a component is built: variants and sizes are enums; every look is a token or a pure function over tokens
(`ButtonLook`); behaviour comes from `primitives/`; text goes through `Label`, icons through `Icon`; disabled fades
the whole control with one `opacity`.

The rules are checked by `crates/ui/tests/design_conventions.rs` and `design_cross_checks.rs` (§ 10,
`docs/slint.md` › Automatic checks); the spacing names and compact ≤ normal by `crates/ui/tests/design_tokens.rs`,
the contrasts by `design_contrast.rs`; the icon set by `design_icons.rs`; the Kit's
keyboard and pointer behaviour off screen by `kit_headless.rs` (`DISKDOME_KIT_SHOTS=<folder>` saves screenshots); each
component on its own test window (`crates/dome-ui-harness/ui/`) by its test in `crates/dome-ui-harness/tests/` (the
menu: `kit-menu-harness.slint`, `menu_headless.rs`).

Slint traps met by the menu: an element of size 0 outside a layout is centred in its parent (a `Menu` covers its
parent instead); inside a `PopupWindow`, `absolute-position` is the popup's own; a `PopupWindow` takes the keyboard focus when it shows (so the tooltip is
not one); a size that depends on whether a
scroll bar shows overflowed the compiler's stack (the menu's scroll bar lies over the rows); `accessible-role` must
be constant (an `if` element per role).
