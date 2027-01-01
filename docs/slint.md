# Slint development

How DiskDome's interface and Dome UI (its design system, `crates/dome-ui`) are written in Slint 1.19: the principles,
the layers, the tokens, the components, accessibility, how screens talk to Rust, the Kit, the off-screen tests, the
automatic checks and the traps of Slint 1.19. Read it before touching a `.slint` file, a test window or a headless
test. The project skill `/slint` (`.claude/skills/slint/`) points here; the checklist at the end is the one to go
through before calling Slint work done.

The look itself is the token files (every value, «Tokens» below) and the canvas «DiskDome — design system»
(https://claude.ai/artifact/9uEkqjsB82zrQAAr9x97CD); the screens and the components' behaviour are in
`docs/screens.md`; where every file is, in `crates/dome-ui/README.md`. This file is how it is built.

## Principles

1. **The data is the colour.** The interface is neutral graphite; colour comes from the files (the treemap and
   the category swatches). The accent never appears inside the data area.
2. **Dense, never cramped.** 22 px rows, 24 / 28 / 32 px controls, no empty bands, no decorative padding. Every
   pixel shows data or helps to act on it. Density is a setting (normal / compact) from one scale.
3. **Hierarchy by lightness, not by colour.** A darker ground sits deeper: the window chrome (toolbar, status
   bar, headers) is the deepest, the content panels one step up, what floats (menus, dialogs, tooltips) one step
   more.
4. **Subtle layers.** A floating element is a slightly lighter fill, a 1 px edge and a soft shadow. Panels
   never float: they are separated by a 1 px line.
5. **Typography as structure.** Groups are made with type (a section label, a heading weight, ink vs muted
   ink), not with boxes and dividers.
6. **The accent in small doses.** The main action of a view, the selection, the focus, the active state. One
   primary button per view at most.
7. **Numbers are first-class.** Right-aligned, tabular figures, the same precision in a column, the unit in its
   own slot. A number that changes never makes its neighbours move.
8. **Safety is visible.** Destructive actions are red, use words (never an icon alone), say what will happen
   and ask for confirmation; system files carry a shield and ask twice (`CLAUDE.md`, rule 3).
9. **Keyboard first, Windows-native.** Everything works from the keyboard with Windows' own shortcuts and
   names; the native title bar, the system font, Explorer's verbs and their order.
10. **Speed is felt.** Interactions answer in one frame; motion is short (≤ 200 ms) and never on the data:
    sorting, zooming and redrawing the treemap are instant.

## Library-grade components

Every component of the design system is as solid as a shadcn / Radix one, not the minimum one screen needs. It has
its full behaviour (pointer, keyboard, focus return, every state); it handles every placement, alignment, collision
and overflow case (window edges, long and translated text, empty, many items, scrolling); it is accessible; it is
customised through properties whose defaults are tokens. It knows no DiskDome screen, drive or scan, so the same
component serves future Slint projects (the file family, data colours, Treemap and the Table's entry kinds, is about
files on purpose: `crates/dome-ui/README.md`). Before a component is built, its behaviour is listed against its Radix /
shadcn counterpart on its card; the Kit shows every case and the headless tests prove it. A Slint built-in element
that cannot follow the design is replaced by ours, without waiting for the owner.

## Before writing

- **Read the element's source first** in `~/.cargo/registry/src/*/i-slint-*-1.19.1/` (`builtin_elements.rs`,
  `widgets/`, `i-slint-core/window.rs`, `i-slint-renderer-software-1.19.1/`): what it draws, what it takes (focus,
  the pointer), what can be set, what the software renderer supports. Two days of guessing are one `grep`.
- **List the behaviour against Radix / shadcn on the card** before building a component («Library-grade components»
  above): what exists, what is missing, what stays out and why. When the card and the spec disagree, or the spec
  is silent on a behaviour, ask the owner before building.
- **As configurable as possible**: where platforms or libraries differ on a behaviour (Windows 11's arrows and
  paging against Radix's jump), it becomes a parameter enum, with the spec's choice as default; every size, colour
  and delay is a property whose default is its token.

## Layers and files

- **Layers**: `tokens/` → `primitives/` → `components/` → screens. Each layer imports only the ones below it;
  screens and `app.slint` import only `@dome-ui` (the library's `index.slint`; its project file makes every other
  file private). Dome UI knows no DiskDome screen, drive or scan: it is the design system of every Dome app,
  and its one family about files (data colours, Treemap, the Table's entry kinds) is there on purpose
  (`crates/dome-ui/README.md`).
- **The app's own components** (those that know a drive, a scan or a view: `DriveTabs`, `DrivePicker`, `DriveCard`)
  are in `crates/ui/ui/components/`, built only from `@dome-ui` (and the commands' words, `screens/commands.slint`, so
  a tooltip says a command's name and shortcut from the one list). For them `index.slint` also exports the primitives
  that give a control its behaviour (`Pressable`, `FocusTarget`, `RovingGroup`, `FocusRing`, `ProgressRing`), the
  hover and press veil (`StateLook`), the current tab's mark (`TabMark`), a tab's focus ring (`TabFocusRing`) and
  the drag's start (`PointerDrag`);
  screens never use them. Their data and their Rust
  answers (`Drive`, `DriveNav`) are in one file of theirs (`drive.slint`), exported by `app.slint` for Rust.
- **Components**: one folder per component in `crates/dome-ui/ui/components/`, the main file named like it
  (`button/button.slint`); a part only one component uses sits in its folder (`button/button-content.slint`), and a
  family sharing parts shares one folder (`menu/`, `choice/`, `field/`, `notice/`, `tool-bar/`). Each file is exported
  from `index.slint` on one line with its variants and sizes, enums declared in the component's own file. An enum a
  primitive needs too cannot live there (the component imports the primitive, and Slint refuses an import cycle): it
  sits in a small file at the root of `ui/` (`kit-state.slint`, `notice.slint`, `popup.slint`; `InkTone` with its
  colours in `tones.slint`). A component split into parts that need its types keeps them in a file of its folder,
  re-exported by its main file (`table/table-types.slint`, through `table/table.slint`), for the same reason. The look
  for each variant comes from one
  pure-function global in the file (as `ButtonLook`), not from ternaries scattered over the elements. A type only
  the file uses (`ScrollBarPress`) stays unexported in it.
- **A new component** adds files and one line per shared list: `crates/dome-ui/README.md` › How to add a component.
- Formatting is Slint's own formatter, `./scripts/slint-format.ps1` (the CI runs it with `-Check`); nobody formats
  by hand. One gap: a block newly wrapped in an element is re-indented only in part (a comment's continuation lines
  and some lines right after a comment stay where they were), and `-Check` then passes; re-indent such a block by its
  braces and read its diff with `git diff -w`.

### Names

A name says what a thing holds or does, and the same idea has the same name in every component.

- **Components** are nouns in PascalCase, with every word capitalised: `ScrollBar`, `StatusBar`, `ToolBar`,
  `ProgressBar` (`Checkbox` stays one word, as in shadcn and WinUI). The base window is `DomeWindow`.
- **A component's own types carry its name**: its enums (`ButtonVariant`, `ButtonWidth`, `SegmentedWidth`), its row
  struct (`MenuEntry`, `SegmentedItem`), the global Rust answers for it (`MenuNav`, `SegmentedNav`), and, in Rust,
  its module and wiring macro (`menu`, `menu_nav!`; `segmented`, `segmented_nav!`). A type several components share
  has its own root file and a plain name: `ControlSize`, `KitState`, `PopupSide`.
- **Item or entry.** An *item* is something the user chooses; an *entry* is any row of a list that also holds
  separators and section titles (`MenuEntry` with its `kind`). The property is named after its rows: `items`,
  `entries`.
- **Indices end in `-index`** and are -1 for none: `current-index`, `highlighted-index`, `submenu-index`.
- **Callbacks are events, in the past tense or as a request**: `clicked`, `toggled`, `selected`, `activated`,
  `closed`, `requested`, `search-requested`, `unhandled-key`. Never `changed`, which reads like Slint's
  `changed <property> =>` handlers.
- **One idea, one name**, in every component that has it: `enabled`, `size`, `variant`, `width-mode`, `tooltip`,
  `tooltip-shortcut`, `wrap-around`, `kit-state`. Anything that floats over the window is a *popup* (`PopupSide`,
  `PopupAlign`, `PopupAnchor`, `PopupSurface`; Radix's Popover is our `Popup`), never a popover or flyout.
- **Globals say their state**: `InputMode.keyboard` (the user moves with the keyboard, so focus rings show).
- **Dome UI is generic.** A component that knows a drive, a scan or a DiskDome view lives in the app, built from
  Dome UI's components, and is named in the app's words (`DrivePicker`, `DriveTabs`, `ViewSwitch`).

## Tokens

- **The token files are the source of every visual value**: one typed `global` per family in
  `crates/dome-ui/ui/tokens/`, files named as EmuDome's: `theme.slint` (`Theme`: colours per theme), `data.slint`
  (`Data`: file-category and age colours), `spacing.slint` (`Spacing`: the grid and the spacing roles), `size.slint`
  (`Size`: the sizes of controls, rows, bars, panels and the window; the density switch), `radius.slint` (`Radius`),
  `border.slint` (`Border`: edge widths and the focus gap), `shadow.slint` (`Shadow`: the shadows' offset and blur),
  `opacity.slint` (`Opacity`), `layers.slint` (`Layers`: the `z` order), `type.slint` (`Type`: the font and the type
  steps), `motion.slint` (`Motion`: durations and easings). A token keeps its full name in its family
  (`Radius.radius-card`, `Layers.z-dialog`), the name the Kit prints. Typed (`length`, `color`, `brush`, `duration`,
  `easing`, `float`, `int`, `string`, `bool`): a wrong token does not compile.
- **Colours have two levels**: the primitive ramps (`Palette` in `theme.slint`: every literal colour, named by hue and
  OKLCH lightness × 1000, `graphite-176`, `laguna-741`, `-a<n>` for n % alpha) and the semantic roles of `Theme`, which
  pick a ramp per theme. `Palette` has no `export`: no other file can import it, and nothing outside `tokens/` names
  it (rule `token-primitive`); components and screens use the roles only. The Kit shows the roles, not the ramps.
- **Each token says what it is for** in its comment, and why its value is what it is when there is a reason (a
  measured contrast, a decision, a Windows size); a reason for several tokens sits once above their group (rule
  `token-comment`). The Kit's token page shows every token (rule `token-kit-coverage`). A token change shows in the
  diff and in the Kit.
- **Run-time switches**, set by Rust from the settings: `Theme.mode` (`dark`, `light`; it follows Windows when the
  setting is «System»), `Size.compact`, `Data.palette`, `Data.style` (`docs/screens.md` § 4.4; set from the settings),
  `Motion.reduced` (the table: `crates/dome-ui/README.md` › Run-time switches). Every value that depends on them is a
  conditional binding in the token file, so switching re-renders without restarting; no component reads them to
  pick a look (rule `switch-branch` for the theme and the density). The density switch sits in `Size` because only
  sizes depend on it; the accent has no switch (DiskDome has one accent).
- **Names say the role** (`row`, `control`, `panel-pad`, `surface`, `ink-muted`), not the value; only the spacing grid
  has numeric names (`space-8`), each its own value, and every spacing role is bound to one of them
  (`card-pad: space-10`; `tests/design_tokens.rs`).
- **A value nobody has decided yet** is still a token, under a `// Pending design` comment with what it is for; a
  literal in a component or a screen is never the way.
- A component reads them by name (`height: Size.row; background: Theme.surface;`); `Label` maps a `TypeStep` to size,
  weight and line through `Type`'s pure functions.
- Sizes are logical pixels (`px` in Slint: they follow the Windows scale factor, so 22 px is 33 physical pixels at
  150 %); colours are sRGB hex.

The rules below are the ones a value does not say.

### Colour

Values: `crates/dome-ui/ui/tokens/theme.slint` (`Theme`) and `data.slint` (`Data`). Two themes, Dark (the default)
and Light, with the same roles; the accent is DiskDome's own, Laguna.

A state colour always comes with an icon or a word, never colour alone.

#### Data: file categories

The treemap, the swatches of the side panel and the file icons in the tables are coloured by **category**: twelve
families, each one hue, the same in both themes (a file's colour never changes with the theme). Each category's
colours, its OKLCH and its `on-data` ink are in `Data.colour` and `Data.on-data`.

| Category (it / en) | Enum | Icon | Extensions (first version) |
| --- | --- | --- | --- |
| Video / Video | `video` | `file-video` | mp4 mkv mov avi wmv webm m4v mpg ts flv |
| Immagini / Images | `image` | `file-image` | jpg jpeg png gif webp heic avif tif tiff bmp psd raw cr2 nef arw dng svg ico |
| Audio / Audio | `audio` | `file-audio` | mp3 flac wav aac ogg opus m4a wma aiff |
| Documenti / Documents | `document` | `file-text` | pdf doc docx xls xlsx ppt pptx odt ods odp txt md rtf epub csv |
| Giochi / Game data | `game` | `gamepad-2` | pak vpk bundle assets uasset ucas utoc bsa ba2 forge wad |
| Programmi / Programs | `app` | `app-window` | exe dll msi msix appx sys drv ocx efi so dylib |
| Dati / Data | `data` | `database` | db sqlite mdf ldf pst ost dat bin log dmp bak tmp cache etl evtx |
| Codice / Source code | `code` | `file-code` | js mjs cjs ts tsx jsx json map rs py c cpp h cs java go rb php css scss html vue toml yaml lock |
| Compilati / Build output | `build` | `package` | o obj rlib rmeta pdb lib a d class pyc jar wasm node |
| Archivi / Archives | `archive` | `file-archive` | zip 7z rar tar gz xz zst bz2 cab iso img vhd vhdx vmdk wim esd |
| Sistema / System | `system` | `cpu` | pagefile.sys hiberfil.sys swapfile.sys $MFT |
| Altro / Other | `other` | `file-question` | (everything else, no extension) |

- **Palettes**: besides the standard colours, two variants as a setting («Colours of the map»): **Soft** (Tenue) and
  **Vivid** (Vivace), their transform described on `DataPalette`.
- **Shades per extension** (`DataShade`): within a category the three largest extensions of the scan get three
  shades; the side panel shows the exact shade of each extension, and the map draws its rectangles in it (one source,
  `file_types::shaded_extensions`).
- **Where a category comes from.** `diskdome-core` maps the lower-case extension to a `FileCategory` (the
  table above is its first version; the full map lives in `core` with tests); a few names win over the
  extension (`pagefile.sys`, `hiberfil.sys`, `swapfile.sys`, `$MFT` and the other NTFS metafiles → System).
  Folders have no category: a folder's colour in the treemap is its files'. The enum is shared with Slint
  (`export enum FileCategory` in `data.slint`), so Rust and the interface use the same names.
- The accent is never drawn inside the data area.

#### Data: age

For «Colours: Age» and the Timeline section (`docs/screens.md` § 4.5): six buckets by the file's last-modified date
(it / en: 7 giorni / 7 days, 1 mese / 1 month, 6 mesi / 6 months, 1 anno / 1 year, 3 anni / 3 years, più vecchi /
older), **bright = recent, dim = old**, the same in every theme; the ramp and its reason are on `Data.age`.

### Typography

The font, the weights and the steps (size / line, weight, tracking, use): `crates/dome-ui/ui/tokens/type.slint`
(`Type`, `TypeStep`). Segoe UI at 400 and 700 only (decision 8).

- One `Label` component draws every text (`crates/dome-ui/ui/components/label/label.slint`): it takes a `TypeStep` and a colour role; nothing else sets
  `font-size`, `font-weight` or `font-family`.
- `map-name` and `map-name-xs` exist **only for names inside the map** (§ 4.4): there a name is a
  bonus on top of the hover line, which always shows the full name at `caption`. Nowhere else does text go below
  `caption`.
- A section label is `caption-strong` in `ink-muted`, in sentence case; no text is upper-cased.
- Line height is the step's: a single-line `Label` is exactly that tall, text centred vertically.
- **Truncation.** Names and paths are elided, never wrapped, in tables and bars: names at the end («progetto_fin…»),
  paths in the middle («C:\Users\stefa\…\node_modules»); the full text is in the tooltip. Wrapping only in
  dialogs, info bars, toasts and empty states.
- **Italian is ~25 % longer than English**: no fixed widths for text; buttons hug their label with a minimum
  width (`crates/dome-ui/ui/components/button/button.slint`); columns are resizable.
- Text rendering: grey-scale anti-aliasing (Slint does not do ClearType), drawn by Slint's **software renderer**
  (decision 9, test 7).

### Spacing

The grid and the spacing roles: `Spacing` in `crates/dome-ui/ui/tokens/spacing.slint`. Nothing is off the grid: a role
is bound to a step, never written as a number (`tests/design_tokens.rs`).

### Sizes and density

The sizes, normal and compact: `Size` in `crates/dome-ui/ui/tokens/size.slint`. One scale, two densities; dialogs
and their controls keep the normal sizes in both densities (they are read, not scanned). Table cells are `body` in
normal density and `caption` in compact.

A control that comes in sizes takes one `ControlSize` (`small` `control-sm`, `normal` `control`, `large` `control-lg`;
`crates/dome-ui/ui/control-size.slint`), its height from `ControlLook.height`: the ToggleButton, the SegmentedControl,
the Select. The Button keeps its `ButtonSize`, the same three steps plus `hero`.

### Radii

`Radius.radius-*` in `crates/dome-ui/ui/tokens/radius.slint`. Almost square; no pills. Round only where the shape is
round by nature: the live-state dot, the switch's knob and track.

- **Nested corners**: a frame around an inset control takes the inner radius plus the inset (the segmented control's
  frame: `radius-control` + `segment-inset`), so the gap between the two curves stays even.

### Borders and focus

`Border.border-*` and `Border.focus-gap` in `crates/dome-ui/ui/tokens/border.slint`.

- **Focus ring**: `border-focus` of `focus`, `focus-gap` outside the control's edge, following its radius plus the
  gap. `focus` is the neutral `ink`, never the accent: the ring shows beside an accent fill and never reads as
  «chosen» or «where you are»; a focused field's edge stays `accent-text` (`FieldLook`). A control as tall as its bar
  (a tab, a status bar item) draws the same ring inside its edge (`FocusRing`'s `inside`), since what lies around the
  bar would cover or clip it. In a table the focus is the
  **cursor row**: a `border-cursor` frame of `focus` drawn inside the row, on top of the selection fill.
- The ring shows only while the user moves with the keyboard (Windows' own rule): a `InputMode.keyboard` flag, set by
  any navigation key and cleared by a pointer press, decides it.
- Edges are `border-hairline` of `line` between panels and around fields (`line-strong` for checkbox and radio
  boxes, which need 3:1); popups and dialogs use `edge`.

### Elevation

The shadows: `Shadow.shadow-*` in `crates/dome-ui/ui/tokens/shadow.slint` and `Theme.shadow`.

- Level 0 (panels, toolbar, tables): `bg` / `surface`, a `line` between panels, no shadow.
- Level 1 (menus, select lists, tooltips, toasts): `raised`, an `edge`, the level-1 shadow.
- Level 2 (dialogs): `raised`, an `edge`, the level-2 shadow, `scrim` over the window.

No glass: Slint has no backdrop blur, and the dense interface does not want it.

### Opacity

`Opacity.disabled`, `pending`, `dimmed`, `included` and `reading` in `crates/dome-ui/ui/tokens/opacity.slint`.

### Motion

The durations and easings: `Motion` in `crates/dome-ui/ui/tokens/motion.slint`.

- What moves: hover and press colours; menus, select lists and tooltips appear with a fade and a rise; dialogs fade
  and grow; the scan progress line eases to its new value; a pending row's progress ring turns at an even pace.
  Leaving is a plain fade, one for all (`PopupSurface`'s `leaving`): a menu, a select list or the search suggestions
  fade out over `fast`, then their popup closes (`AnchoredPopup`, `components/menu/anchored-popup.slint`); a toast's
  card fades the same way under the next one, and a tooltip's bubble once its tooltip hides (`TooltipHost`; a scroll,
  a closing popup or its control removed put it away at once); a menu's choice runs after the fade.
- What never moves: the data. Sorting, expanding, zooming the treemap, filtering and live updates are instant. No
  spring animations.
- **Reduced motion**: when Windows' «Animation effects» is off, Rust sets `Motion.reduced` and every animation
  (`fast`, `base`, `slow`, `progress-sweep`, `spin`) becomes 0; the waits and reading times (`search-rest`,
  `scrollbar-linger`, `repeat-*`, the tooltip, submenu and type-ahead delays, `long-press`, `notice-*`) stay.

### Layers and collisions

Nothing covers something else by accident (owner, 2026-11-25: «a popup that covers other popups or loading»). Five
layers, from the bottom. When two would meet, the higher one wins, and something the app shows on its own (a
notice, the end of an operation) never covers what you opened or are doing:

| Layer | What | How | Rule |
| --- | --- | --- | --- |
| Content | tables, map, panels, cards; inside it the sticky table header, the splitters' hit areas, the drag ghost | `Layers.z-*` tokens | — |
| Bars | title bar, toolbar, filter bar, info bars, section bar, Clean-up's action bar, status bar | in the layout | the notice never covers them; a popup covers the bars only around its own anchor while it is open (a menu opened from the toolbar, the command palette at the top); the title bar and the status bar are never covered except by a dialog's scrim (the status bar) |
| Notice | the toast (`crates/dome-ui/ui/components/notice/toast.slint`) | `Layers.z-notice` | one at a time, over content only; waits, hidden, while a popup or a dialog is open |
| Popup | menus, select lists, other popups (Filters, the status bar's popups, «compared with…», hidden selection), search suggestions, tooltips | Slint `PopupWindow` | one at a time: opening one closes the other; it closes on a click outside, Esc, a dialog opening, typing in search, focus moving elsewhere |
| Dialog | the scrim and the dialog; Settings is a dialog | `Layers.z-dialog` | modal; a notice about what happens in Settings appears inside it, in its footer; while one is open the title bar's own content (drive tabs, «+», menus) takes no pointer and no key (the `Modal` global, `crates/dome-ui/ui/modal.slint`) and its Close answers the dialog opened last as Esc would |

Windows' own windows (UAC, credentials, file pickers, its notifications) are outside the app: DiskDome waits and
says so (§ 6.17).

- **Long operations do not float.** Moving, deleting, comparing and scanning another drive sit in the status bar
  (`crates/ui/ui/components/action-progress.slint`), so the only thing that appears over content without being asked is
  the notice, which is short-lived, closable and never on a bar.
- **Placement.** Every popup and the notice stay inside the window, 8 px from every edge, never over the title bar
  or the status bar.
  A menu opens down from its anchor (the pointer or the button), aligned on the anchor's left edge, or on its right
  edge for buttons at the right of the window; if it does not fit above the status bar it opens upward; if neither
  fits it keeps 8 px at the top and at the bottom and scrolls. Popups of the status bar open upward, 4 px above
  it, aligned on their item's right edge. The notice sits in the bottom-right corner, 16 px from the right edge
  and 16 px above the bar under it (the status bar, or Clean-up's action bar).
- **Esc** closes the top layer only: the dialog, then the popup, then the notice.
- **Narrow windows.** The bars give way before anything overlaps. In the status bar the texts on the left shorten
  first (ellipsis, the whole text in the tooltip), then the operation's label; its bar and percentage, «Live», the
  mode and the unit stay. In cards the values never wrap: labels and notes shorten (the whole text in the tooltip),
  charts scale down to the card's width, columns that are not the name hide before the name shortens below 140 px.
  The map header keeps the zoom's totals whole: the hint goes first, then the breadcrumb from its start (the folder
  you are in stays; the whole path is in the tooltip).

Checked on the screens by a test (the overlap check, «Automatic checks» below) in every state where two layers can
meet.

### Icons

- **Lucide** (ISC licence, compatible with GPL-3.0-or-later; listed in `THIRD_PARTY.md` with the first icon),
  the same set as EmuDome and NoteDome. SVG files in `crates/dome-ui/ui/icons/`, exposed as `global Icons { out
  property <image> folder: @image-url("folder.svg"); … }`, drawn by one `Icon` component that sets the size and
  tints with `colorize` (the colour role is a property, default `ink-muted`).
- Sizes: `icon` in controls and rows, `icon-sm` inside badges and chips, `icon-hero` in the hero button.
- No emoji. Folder icons `ink-muted`; file icons tinted with their category colour; the shield of protected
  items `warning`.

| Icon | |
| --- | --- |
| Interface | `source` (one of `Icons`), `size` (`small` 12, `normal` `icon`, `hero` 18), `side` (any side; by default the token of `size`; Lucide's 24 grid softens a little at other sides), `tone`, `category` (for `data`: the category's own colour, a file's icon; for `on-data`: the ink on that colour), `label` |
| Accessibility | with a `label`, an image of that name; without one, decorative (beside a text that says it already), skipped by screen readers |
| Fading | a faded icon fades its container (one `opacity`), never its colour: Lucide's strokes overlap and a translucent tint darkens every joint |
| Direction | an icon does not turn: Slint 1.19's software renderer draws no rotation or scale, so a chevron that opens is two icons (`chevron-right`, `chevron-down`) |

- The set for v1 (Lucide names, to confirm against the pinned version): `hard-drive`, `usb` (a removable drive),
  `network` (a network path), `plus` (the drive tabs' «+»), `folder`, `folder-open`,
  `file`, `file-video`, `file-image`, `file-audio`, `file-text`, `file-archive`, `file-code`, `package`
  (build output), `app-window`, `gamepad-2`, `database`, `cpu` (system), `file-question` (other), `play`,
  `square` (stop), `refresh-cw`, `search`, `case-sensitive`, `regex`, `filter`, `x`, `chevron-right`,
  `chevron-down`, `arrow-up`, `arrow-down`, `arrow-left` (Back), `arrow-right` (Forward), `corner-left-up`, `house`,
  `ellipsis`, `panel-right`, `layout-dashboard`, `settings`, `external-link`, `folder-search`, `terminal`, `copy`, `clipboard-list`,
  `pencil`, `folder-input`, `trash-2`, `info`, `triangle-alert`, `circle-alert`, `circle-check` (done), `shield-alert`, `recycle`
  (rebuildable), `link` (reparse point), `check`, `sun`, `moon`, `monitor`; for the table's special entries
  (§ 4.9) `folder-symlink`, `file-symlink`, `cloud`, `folder-lock`, `link-2`; for exporting (§ 6.18) `share`,
  `sheet` (CSV), `braces` (JSON), `file-text` (HTML report), `image` (the map as an image); for the app menu and the
  palette (§ 6.19) `command`, `keyboard`, `circle-help`, `bug`, `history`, `layers`, `bookmark`; for Explore's
  layouts (`crates/ui/ui/components/view-switch.slint`) `list-tree` and `panel-bottom`.

## Components

- **Properties**: `in` by default; `out` only for what the component computes; `in-out` and two-way bindings
  (`<=>`) only when both sides really write, with a comment saying why. Everything that is not the component's
  interface is a private `property` (no direction).
- **Behaviour is never rewritten**: clicks, hover, press, Enter / Space and the focus ring come from
  `primitives/` (`Pressable`, `FocusTarget`, `FocusRing`; `Pressable` also says a middle click, which closes a tab);
  the ring shows only when `InputMode.keyboard` is set. The same goes for:
  - **The hand over what acts on a click**: `Pressable` sets it; a clickable pointer area of a component's own (a menu
    row, a table row or header, the treemap) reads `Cursor.clickable` (`primitives/cursor.slint`), never
    `MouseCursor.pointer`. A disabled area shows the arrow (Slint gives it no pointer), a text field the I-beam, a
    splitter or a column grip its resize arrows.
  - **Esc on a tooltip**: `FocusTarget` hands Esc to its control first, and one the control leaves puts the control's
    own showing tooltip away (`tooltip-shown`, then `TooltipLayer.dismiss()`); no control handles it. Another
    control's tooltip (one under the pointer) stays, and Esc goes on (a dialog closes).
  - **Esc during a drag** (a splitter's): the component says `PointerDrag.held` when its drag starts and watches
    `PointerDrag.cancels`; `DomeWindow` hears the Esc before the focused element (`capture-key-pressed`) and cancels
    the drag held, since a press does not take the focus. With nothing focused in the window no key arrives at all.
    A release lost outside the window comes as `PointerEventKind.cancel` and ends the drag as a release does (the
    headless gesture `leave_window` sends it). Whether a press has moved far enough to become a drag is
    `PointerDrag.past-start(dx, dy)`, for every component that drags.
  - **A tooltip's text and the Kit's guard**: `Tooltip` says its `text`, or `full-text` when `cut`, and hears neither
    hover nor focus in a forced `kit-state`; a control passes its own values, never a ternary. What the bubble
    shows a screen reader hears after the control's name: its `accessible-description` is
    `Described.with-keys(tooltip, tooltip-shortcut)` (`primitives/described.slint`; a chip adds its own F2 and Delete).
  - **A group with one Tab stop** (radio group, option cards, segmented control, tabs, chip group, the app's drive
    tabs): `RovingGroup` holds its `FocusTarget`, the arrows (`axes`), Home / End (`has-edges`), the choice (`choose`)
    and which item's tooltip shows (`report-tooltip`); the component answers `step` and `edge` with its Rust walk
    (`*Nav`). Where the arrows move the keys and not the choice (manual tabs, the chip group, whose chips are all
    toggles), the component keeps its own `focus-index` and leaves `choose` aside. The keyboard focus stays on the
    group's `FocusTarget`, which a screen reader hears as the group: the group's root sets `accessible-delegate-focus`
    to the item the keys are on (its items carry `accessible-item-index`), so Narrator follows the arrows from item to
    item, as Slint's own TabWidget; a test reads it with `dome_ui_headless::access::delegated_focus`.
  - **The Kit's forced item** of such a group: `KitItem.index` and `KitItem.state` (`kit-state.slint`).
  - **An area that is one focus stop with its own keys** (the Table, the Treemap): a `FocusTarget` holding the content
    as children, with `enter-activates` and `space-activates` off; it reads `show-focus`, never `has-focus` and
    `InputMode.keyboard` again.
  - **A zero-size focus stop** (a focus trap's ends, a first stop): `FocusSentinel`.

  A component that needs a variant of one of these adds a parameter there, never a copy. Disabled is one fade over
  the component's content: its children sit in a `Faded` (`primitives/faded.slint`), never an `opacity` on its root
  (rule `inlined-root`). A control placed in something that fades it already (a card's action, a chip's `×`, a
  chip group's chip) sets its `fades-disabled` false, so it does not fade twice; a disabled item of a group (a radio, a
  segment, an option card, a chip) fades on its own only while its group does not (`StateLook.item-faded`).
- **A content that scrolls goes in a `ScrollArea`** (our bars, one axis or both, never a mouse-drag pan), **a
  popup beside an anchor on an `AnchoredPopup`** (its placement, its press outside and its fade out): in Dome UI only
  they place a `Flickable` and a `PopupWindow` (`FLICKABLE_OWNERS`, `POPUP_OWNERS`; the SearchField's chips line
  scrolls under its caret, with no bar). A content with nothing focusable in it (a long text, the licences) sets the
  area's `focusable`, so the keyboard scrolls it too.
- **Text only through `Label`, icons only through `Icon`** with `Icons.*`; colours through `InkTone`. A new
  icon: the SVG from the pinned Lucide version, its property in `icons.slint`, its entry in the Kit
  (`tests/design_icons.rs` checks all three). A label that may be cut tells its control through `cut`; the control
  says the whole text in its tooltip.
- **A value the spec does not give** becomes a token under `// Pending design`, listed in
  `docs/design-questions.md`. Never a literal, never a guess presented as decided.
- **Accessibility on every component**: `accessible-role`, `accessible-label`, `accessible-enabled`, and
  `accessible-checked` where it applies; an icon-only button always has its `accessible-label`. Where Slint has no
  role for the thing (a scroll bar), say so in the spec and let the content carry it.
- **A pointer area takes every press under it** (an enabled `TouchArea` always grabs the press): never lay one over
  something that must stay clickable (a label in a row) just to watch the hover.
- Standard widgets (`std-widgets.slint`) are used only inside design-system components and only where their look
  can be fully set by our tokens (or not at all: for behaviour such as `TextInput` editing).

## Accessibility and languages

- Contrast (WCAG 2.1, checked by a test on the token values, «Automatic checks» below): text ≥ 4.5:1 on its ground
  (`ink`, `ink-muted`, `accent-text`, the state colours on `bg`, `surface`, `raised`; on a selected row,
  `accent-soft` over `surface`, `ink` is 9.7:1 / 11.6:1 and `ink-muted` 5.3:1 / 5.8:1, dark / light; a chosen
  segment's `accent-text` on `accent-soft` over `bg`, `frame` and `control`; `ink`, `ink-muted` and `accent-text` also
  on `frame` and `control`); `ink-faint`, the quietest text (disabled, placeholders, the dash of missing values), ≥
  4.0:1 on those five grounds; focus ring, checkbox / radio boxes and `bar-fill` on `bar-track` and on the title bar's
  `bar-track-frame` ≥ 3:1 (that track ≥ 1.15:1 on `frame` and `bg`, so the empty part of a drive tab's bar shows); `on-accent` on
  `accent` ≥ 4.5:1; `on-data` on every category ≥ 4.5:1.
- Never colour alone: categories also have a name (side panel, treemap header), states an icon and a word, the sorted
  column an arrow.
- Every custom component sets Slint's `accessible-role`, `accessible-label` (icon-only buttons: their `label`),
  `accessible-checked`, `accessible-value` (progress, usage), so Narrator reads them.
- Everything by keyboard (§ 6.2), focus always visible while navigating by keyboard. **Tab order** (Tab moves
  between zones, arrows inside a zone, F6 jumps between the big zones, or first to the notice when one is shown, and
  F6 again or Esc there gives the focus back to the screen's main zone):

  1. **Drive tabs**: one stop, which holds the focus when the main window opens (its ring only once a key is used), so
     the window's keys work before any click; ← → between tabs, Enter opens, Ctrl+W closes a folder tab (not Del: too close to deleting)
  2. **Toolbar**: Back, Scan, F5, Search (Aa and .* inside with Tab), Filters, layout (one stop, ← →), Panel, Settings, More
  3. **Filters and info bar**: the chips (one stop, ← →), «Clear filters», the message’s text (selectable, to copy it), its action, ×
  4. **Section bar**: one stop; ← → between sections; then the summary
  5. **Explore: header**: Tree · File list (one stop)
  6. **Table**: one stop; arrows, PgUp/PgDn, Home, End inside; Space selects; Menu key opens the menu
  7. **Side panel**: Extensions · Categories, then the list (one stop, arrows)
  8. **Map header**: Home, Up, each crumb, Free space, ⋯
  9. **Map**: one stop; arrows go to the neighbouring rectangle that way, Enter zooms, Backspace goes up. The map is an image: one hidden accessible element carries the active rectangle’s text
  10. **Status bar**: each item is a button: summary, selection, Live, mode, units

- **What Narrator reads** (name, type, value, state, in the interface's language). Announcements do not move the
  focus: polite for results, assertive only for errors ⟨to verify: Slint 1.19's support for live announcements, § 12
  test 15⟩.

  - Drive tab: «C: Windows, NTFS, 670 GB used of 954. Tab 1 of 4, selected.»
  - Tree row: «Users, folder, 310 GB, 46.4 percent, expanded, level 2.»
  - Map rectangle: «docker_data.vhdx, Archives, 48.5 GB, 7.2 percent of C:.»
  - Progress bar: «Scanning C:, 62 percent, reading the index.»
  - Chart: «Calendar, 365 days; Enter opens the table of values.»
  - Announcement, polite: «C: scanned: 3,789,066 files.» · «3 items moved to the Recycle Bin, 4.2 GB freed.»
  - Announcement, assertive: errors only: «Error during the scan.»

- Text scale: Windows' «Text size» setting is not applied by Slint; DiskDome reads it and multiplies the type
  steps ⟨to verify⟩, layouts grow with it (no fixed heights for wrapping text).
- Languages: English source, Italian translation (`@tr()`); the language follows the OS (Italian or English) unless
  Settings › General forces one (§ 6.10). Plurals through `@tr("{n} item" | "{n} items" % n)`.

## Screens and Rust

- **Screens talk to Rust through globals**: one `export global` per area (`ScanApi`, `TreeApi`…) with
  properties and callbacks, re-exported by the build entry; one Rust adapter module per area wires it. Screens
  never get data through properties of the `Window`, so the Kit can show them with fake data.
- **Models are lazy**: a list or table implements `slint::Model` over `core` and builds only the rows asked
  for; no `VecModel` copy of the tree. Small fixed lists (tabs, menu items) may be a `VecModel`.
- **From another thread to the interface** only through `Weak::upgrade_in_event_loop` or
  `slint::invoke_from_event_loop`; their error (the event loop has ended) is logged, never dropped with `let _`.
- **What Slint cannot compute** (no loops, no recursion, no substring or regex) is answered in Rust by a
  `pure callback` on a global, wired on every window (`MenuNav`: `dome_ui::menu`, wired by `menu_nav!`;
  `SegmentedNav`: `dome_ui::segmented`, `RadioNav`: `dome_ui::radio`, `TabNav`: `dome_ui::roving`, by `segmented_nav!`,
  `radio_nav!`, `tab_nav!`, the first two over `roving_nav!`) and unit
  tested in Rust. A callback two components need is declared once, on a global of its own that both read, never
  copied into each one's global: the breadcrumb's segments and the toolbar's items hand their widths to
  `ChildWidths` (`crates/dome-ui/ui/primitives/child-widths.slint`), and only the fold stays in `BreadcrumbFit` and
  `ToolBarFit`.

## The Kit

`cargo run -p diskdome-ui --features kit -- --kit` (debug builds only; the feature is never in a release) opens
`KitWindow`: every component in every variant, size and state, side by side. Its files: `crates/dome-ui/README.md`
› The Kit.

- A top bar: theme (Dark / Light), density (Normal / Compact) and the review board's count. Language (English /
  Italian), map style and palette join it when something in the Kit changes with them: translated component texts,
  the treemap, the Soft and Vivid palettes.
- The tokens first, every one (rule `token-kit-coverage`), grouped by family, each drawn with itself (swatches, bars
  as long as the length up to a medium dialog's width, a longer one cut there and marked «cut at dialog-md», tiles
  with the radius, border, shadow or opacity, numbers, durations played on a track), so a theme or density switch
  shows at once. Every row's name sits in one column, `KitLayout.name-w` wide (`kit/kit-parts.slint`), and wraps
  rather than being cut.
- **The Kit is the proof**: every component, variant and state appears in the Kit, in its own
  `kit/kit-<component>-section.slint` that `kit/kit.slint` places (test `kit-coverage`), with the real component,
  never a picture; states are shown with `kit-state`, which screens never set. Main screens' parts (a table with 30
  fake rows, a treemap from a fixed fake tree, the side panel, the status bar) are shown too, as their components are
  built.
- The app's own drive components (`crates/ui/ui/components/drive-tabs.slint`,
  `crates/ui/ui/components/drive-picker.slint`, `crates/ui/ui/components/drive-card.slint`) in four sections after the
  treemap, over a fake PC in Rust (`src/kit_drives.rs`): live tabs in a title bar and in a bar too narrow for them,
  wired to it (they choose, close, reopen, move and open the «+» menu's drives and recent folders), with «Remove / Plug
  in the USB drive» and «Advance the scans»; a bar with one tab per state and bars in the hover, pressed and focus states; the
  «+» full, empty and disabled; a drive card per state, which answer their actions.
- «Views and operations» (`crates/ui/ui/components/view-switch.slint`, `crates/ui/ui/components/action-progress.slint`),
  after the drives: the ViewSwitch in Explore's bar, wired to a label and to Ctrl+Alt+1 / 2 / 3 (a fake command list
  over the app's shortcuts, `src/kit.rs`), and in the hover,
  pressed, focus and disabled states; ActionProgress in a status bar over a fake queue in Rust
  (`src/kit_operations.rs`), with «Start a move / a delete / a scan», «Advance», «Finish one», «Fail one» and «Stop
  all»; each operation that ends raises its notice in a Toast above the status bar, as a screen does; the same status
  bar narrow, and the item with one operation, several, a total not known yet, and in the hover, pressed and focus
  states.
- **Review board**, as in EmuDome: under a section, a `KitIssue` holds a problem with «Now» and «Proposal»
  rendered with the real components and a status (open / proposed / decided); the top bar counts the open ones.
  A decided issue is deleted once the component carries it.
- **The Kit beside the canvas**, as EmuDome's `compare-design.mjs`: `scripts/kit-compare.mjs` puts each canvas
  section next to the Kit sections that draw it (pairs in `scripts/kit-compare.map`: a pattern over the Kit's section
  titles, a canvas frame and its section's title), one pixel per pixel, dark and normal, in one PNG per pair with the
  share of pixels that differ, listed in a `report.html`. The Kit side comes from `DISKDOME_KIT_COMPARE=<folder> cargo
  test -p diskdome-ui --features kit --test kit_compare_headless`, which also fails in every run when a pattern shows no
  section, so the map follows renamed sections; the canvas side from a local copy of the canvas artifact's files, never
  kept in the repository. A local look for the owner's design sessions: not in `check.ps1` nor the CI. A new section
  that draws a canvas section gets its pattern in the map.
- The Kit is where every new component or variant appears first, and where open design points are decided (font,
  renderer, menus).
- **The Kit works, not only shows**: every interactive component in the Kit is wired so that using it does what it
  would in a screen (a check box in a menu flips, a choice is shown, a scroll bar scrolls real content), and the
  owner checks it by hand there. A sample says which option it shows (`KitScrollDemo`'s `name`).
- **A visual change is looked at in the off-screen shots** before it is called done:
  `DOME_UI_SHOTS=<folder> cargo test -p diskdome-ui --features kit --test kit_headless`. The shots are a local
  look only: never committed, never compared by a test. To find a new section, compare the shot with develop's:
  the first row that differs is where it starts. `--test kit_gestures_headless` saves a shot after each gesture it
  makes on the Kit.
- **The Kit fits the smallest window** (`window-min-w`) with every section shown, so its page never scrolls sideways
  there (`tests/kit_gestures_headless.rs` checks it): samples side by side that would be wider go in a `KitWrap`
  (`kit-parts.slint`, a `FlexboxLayout`: they wrap onto the next line), a sample wider than the page by definition (a
  bar at the smallest window) in a `KitSideScroll`, which scrolls it sideways in its own frame at its true size.
- **The Kit shot covers the whole Kit**: `tests/kit_headless.rs` reads the page's height (`KitWindow.full-height`) and
  shoots it in pieces (`<look>-0`, `<look>-1`…), the window at most 10 000 px tall and the page scrolled one window at
  a time (`KitWindow.page-y`), so a new section is in the shots without touching the test. One window as tall as the
  whole Kit overflows the software renderer, which works in `i16`.

## Off-screen tests

UI tests run off screen (`crates/dome-ui-headless`: Slint's software renderer into a buffer), never in a window.

- **One test window per component**: `kit-<component>-harness.slint` in `crates/dome-ui-harness/ui/`, listed in
  its `harness.slint`, with the component placed at points the test can compute and the values it reads as `out`
  properties: geometry and state flags. What the component shows or says is read from the pixels or the
  accessibility tree, never from a string an `out` property hands over. Positions and sizes come from tokens; the
  test asserts them against its own constants before using them.
- **The test windows have their own crate**, `crates/dome-ui-harness`: its build compiles only them, not the app or
  the Kit, so a component's test round (`cargo test -p dome-ui-harness --test <component>_headless`) does not
  rebuild the app's interface. Its `build.rs` compiles each window on its own, with the globals of `ui/globals.slint`,
  and the window's test includes it (`dome_ui_harness::test_window!("kit-<component>-harness");`, which also writes
  its `design_system::install`): a test binary compiles one window, under 2 GB, never all of them (all in one crate
  took rustc past 10 GB). Its tests run with the app's translation (`build.rs` copies the app's `.po` into the build folder). The
  Table's test window stays in `crates/ui/ui/kit/`, exported from `dev-app.slint`: its tests drive it with the Kit's
  fake rows and columns (`src/kit_table.rs`, `src/table_columns.rs`), which are written against the app's generated
  types.
- **The `.slint` sources are checked before any cargo build**, in seconds, with Slint's own compiler (`cargo install
  slint-compiler --version 1.19.1 --locked`, the version the crates use): `slint-compiler crates/ui/ui/dev-app.slint
  -L dome-ui=crates/dome-ui/ui/slint-project.json -f rust -o /dev/null` (Git Bash) covers the app, the Kit and the Table's window;
  `crates/dome-ui-harness/ui/harness.slint` with the same `-L` covers the test windows. It exits non-zero and names
  the line on any error; a cargo build is never the way to find a typo. A `diskdome-ui` test build costs a minute and
  about 5.5 GB per rustc (the Kit's 53 MB of generated Rust, compiled for the library and again for its unit
  tests), a harness test round about 10 s after a `.slint` change and 2 s after a test change: iterate on the
  harness, build the Kit once at the end.
- Expected values come from the spec (the token files give the sizes), and a test that passes at once is
  proved by a mutation: both rules are in `CLAUDE.md` › Implementation rules.
- **One behaviour per `#[test]`**, named after it: each test opens its own window through the file's opener (every
  `#[test]` runs on its own thread and installs the headless platform there); a test that needs an earlier state
  replays its gestures, not its asserts. The Kit's tests are the exception: one journey per file, since each builds
  the whole Kit on the app's stack (`tests/support/kit.rs` › `on_kit_thread`).
- **The helpers have one home** (`CLAUDE.md` › Implementation rules), checked by `test-helper-home`, `test-waits`
  and `dup-block` (`docs/slint.md` › Automatic checks): `Headless` holds the gestures, the frames (`settle`, `key`,
  `type_keys`), the pixels (`pixel`, which refuses a point outside the frame, `pixels_in`, `count_pixels`, `ink_columns`,
  `ink_columns_in_box`, `ink_rows`) and the shots (`save_shot`); `dome_ui_headless::pixels` the colours (`rgba`, `over`
  as the renderer blends, `near` and `near_within` a blend's rounding apart); `dome_ui_headless::lengths` a length
  read back from Slint (`near`); a colour is read from the compiled `Theme` (`harness.global::<Theme>()`), never
  copied as hex; `dome_ui_headless::access`,
  behind the `testing` feature, the accessibility queries (`named`, `only`, `description`, `value`, `bubble`,
  `press_button`, `delegated_focus`); `dome_ui_headless::waits` the waits, each named after the token it waits past
  (`PAST_FAST`, `PAST_TOOLTIP_DELAY`, `SHORT_OF_TOOLTIP_DELAY`, `INTO_EXIT_FADE`…), and `tests/design_tokens.rs` checks
  each falls on its side of the token. The fixtures several test files of `crates/ui` share are in its
  `tests/support/`: `table.rs` (the Table's test window over fake rows) and `kit.rs` (the Kit's thread, a section
  brought up by the search, the four looks of its shots).
- **Time is simulated**: the headless platform gives Slint its own clock, which moves only by `Headless::wait`
  (exactly that long, a frame every 25 ms so a repeating timer fires at its pace), `Headless::advance` (no frame)
  and the gestures `sweep`, `drag` and `wheel_burst` (16 ms per event, the pace a pointer sends them, so a popup
  opened by a click has risen into place by the end of a sweep). Animations and timers are sampled at exact
  moments however slow the machine draws, so a frame mid-animation is read with `advance` or `wait`, never after a
  `std::thread::sleep`, which moves nothing: on the macOS CI a frame read after a real sleep came after the whole
  fade. `frame()` still returns its real drawing time (`table_frame_time_headless.rs`). A theme switched at run time
  glides every animated fill (`animate background`) to its new colour in `Motion.fast`, as a hover does, while the ink
  changes at once: a pixel or a shot read right after the switch shows the old fill under the new ink, so it waits
  past the glide first (`PAST_FAST`, or `PAST_BASE` with other motion).
- A `Timer` or a `changed` handler is seen one frame later: let two frames run (`settle`) after an action.
- **Test an animation or a visibility by pixels** over frames (`Headless::pixel`), against the window's ground
  read away from everything; `press` / `release` / `hover` / `click_with` drive a held press or Shift+click,
  `middle_click` a middle click, `chord` a key under several modifiers (Ctrl+Shift+T), and `touch_down` / `touch_move`
  / `touch_up` a finger, which Slint numbers and no mouse press is (`touch-finger-id`: a long press).
- **An interaction test sends the events a real user sends, never one step**: a drag is a press, many moves and a
  release (`Headless::drag`, or `sweep` between `press` and `release` to check the state mid-drag), a turn of the
  wheel is a burst (`wheel_burst`), a click is a press, a frame and a release (`click`), a double click is two clicks
  (`double_click`), a window resized is many sizes
  (`resize`), typing is key after key, each with a frame between the events. A jump from the press to the release
  skips the frames where the bugs live: a grip that followed only the first move, a glide that asked the model for
  every row at each frame. `tests/kit_gestures_headless.rs` drives the whole Kit that way and checks the state after
  each gesture; `tests/table_frame_time_headless.rs` limits the time of a glide frame.
- **A component's interaction is also tested inside a scrolling parent**, as it sits in the Kit under the page's
  `ScrollArea`, not only in its own test window: a parent that scrolls can take a drag from its child (the table's
  grip and scroll bar in the Kit), which a test window with nothing around the component never shows.
- **Anything that animates is tested as two frames that differ**, read some milliseconds apart, **and as two frames
  that do not under reduced motion** (`Motion.reduced`): one frame proves the end state, not the movement.
- **What a screen reader is told is read from the accessibility tree**, never from an `out` property added for the
  test: `i_slint_backend_testing::ElementHandle` (through `dome_ui_headless::access`) finds an element by its
  accessible label and role and reads its description (the table's sorted header, `tests/table_headless.rs`) or its
  value (a progress bar's, `progress_headless.rs`), popups included. It needs the generated code's
  debug info, which `crates/ui/build.rs` turns on for the development builds only (`kit`) and
  `crates/dome-ui-harness/build.rs` always.

## Automatic checks

The rules read from the sources are tests in `crates/ui`, run by `cargo test` in the CI on Windows and macOS and by
`scripts/check.ps1`: `tests/design_conventions.rs` reads the `.slint` files one at a time, `design_cross_checks.rs`
reads across files (the tests, the Kit, the docs' headings); what they share is in `tests/conventions/`. Each rule
fires on its fixture in `tests/fixtures/conventions/` (`bad_<rule>.slint` or `.rs`) or on a unit test, `good.slint`
breaks none, and each rule's blind spots are written beside it in the code. A break the tree keeps on purpose goes in
the rule's allow list with its reason (`ALLOWED`, `UNTESTED`); an entry that no longer matches fails the test, so the
lists only shrink.

| Rule | Checks | Blind spots |
| --- | --- | --- |
| `literal-colour` | no `#rgb`, `#rrggbb(aa)`, `rgb(`, `rgba(`, `hsl(`, `Colors.` outside Dome UI's `tokens/` | a colour made from a token by a function (`transparentize`, `darker`) |
| `literal-length` | no number with `px`, `phx`, `rem`, `pt`, `cm`, `mm`, `in` (`0` and `%` allowed) outside Dome UI's `tokens/` | a length made from a bare number and a token (`3 * Size.unit`) |
| `literal-duration` | no number with `ms` or `s` outside Dome UI's `tokens/` | a duration made from a bare number and a token |
| `font-literal` | no `font-size`, `font-weight`, `font-family`, `letter-spacing` outside `components/label/label.slint`, `components/label/selectable-label.slint`, `primitives/text-entry.slint` (the editable text) and the tokens | a std-widgets element's own font, inside a Dome UI component |
| `std-widgets` | no `import … from "std-widgets.slint"` outside Dome UI's `components/` | – |
| `boundary` | in the screens, no import of a Dome UI file other than the library itself (`@dome-ui/…`, or a path into `dome-ui`); the compiler refuses it too | – |
| `raw-element` | in the screens, no `Text`, `TextInput`, `TouchArea`, `FocusScope`, `Image`, `PopupWindow`, `Flickable` | the Kit and the test windows |
| `raw-element` (Dome UI) | in Dome UI, `Text` / `TextInput` only in `TEXT_OWNERS`, `Image` in `IMAGE_OWNERS`, `TouchArea` in `POINTER_OWNERS`, `FocusScope` in `FOCUS_OWNERS`, `PopupWindow` in `POPUP_OWNERS` (`AnchoredPopup`), `Flickable` in `FLICKABLE_OWNERS` (`ScrollArea`, the SearchField's chips line) | `Path` has no owners list |
| `flickable-drag` | no `Flickable` without `mouse-drag-pan-enabled: false`, everywhere: it would take a drag from the scroll bar, grip or header inside it («Slint 1.19 traps» below) | – |
| `untranslated` | no `text: "…"` with a non-empty literal not in `@tr()`, outside `kit/` and the test windows (`dome-ui-harness/`) | a literal given through another property (`title: "…"`) |
| `kit-coverage` | every exported component of Dome UI's `components/` is in `kit.slint` or a `kit-<component>-section.slint` file it places | a section file the Kit window does not place still counts |
| `icon-label` | an `IconButton`, or a `Button`, `ToggleButton` or `MenuButton` with an icon and no text, has an `accessible-label` (Narrator would read nothing), everywhere | a button whose text is bound to an empty string |
| `binary-units` | no literal «GiB», «MiB», «TiB» in a string outside Dome UI's `tokens/`: sizes go through the unit formatter (§ 4.1) | a unit built from pieces |
| `file-header` | every `.slint` file opens with a `//` comment line | what the line says |
| `variant-type` | in Dome UI and the screens, no `string` property or struct field named `variant`, `size`, `kind`, `tone`, `side`, `align`, `alignment` or `mode` (or ending in `-variant`, `-alignment`…): they are enums | such a string under another name; `<name>-size`, a size written out as text (`total-size`) |
| `callback-name` | in Dome UI and the screens, no callback ending in `changed` | a change said in other words (`updated`) |
| `index-name` | in Dome UI and the screens, no `int` property named (or ending in) `current`, `selected` or `highlighted`: indices end in `-index` | an index under another name |
| `popup-name` | no `popover` or `flyout` in a name, everywhere | comments and visible text |
| `in-out-reason` | in a component of Dome UI or the screens, an `in-out` property, or one declared with `<=>`, has a comment on its line, just above it, or above the declarations it is grouped with | what the comment says; a `<=>` on a child element; globals (Rust and Slint both write them); the Kit and the test windows |
| `token-comment` | every `out` property of a global in Dome UI's `tokens/` has a comment on its line, just above it, or above the declarations it is grouped with | what the comment says; one comment above a group covers every token of the group |
| `no-transform` | no `transform-rotation`, `transform-scale`, `rotation-angle`, everywhere: the software renderer draws neither («Slint 1.19 traps» below) | – |
| `raw-timer` | no `Timer` outside `primitives/wait.slint` (`TIMER_OWNERS`), everywhere: a wait is a `Wait`, which starts a running one again («Slint 1.19 traps» below) | – |
| `context-key` | no `Key.Menu` outside `components/menu/menu-types.slint` (`MENU_KEY_OWNERS`), everywhere: an area that opens a context menu asks `MenuKeys.opens-context(event)` (the Menu key and Shift+F10) | Shift+F10 tested alone, without the Menu key |
| `input-helper` | in Dome UI and the screens, no `Key.Backtab` nor `Key.Tab || FocusKeys.backwards` outside `primitives/focus-keys.slint`, no `MenuNav.printable` outside `components/menu/menu-types.slint`, no `Size.drag-start` outside `primitives/pointer-drag.slint` (`INPUT_HELPERS`): Tab in either direction is `FocusKeys.moves-focus(event)` (or `backwards`), a letter typed into a type-ahead `MenuKeys.types-letter(event)`, a press moved into a drag `PointerDrag.past-start(dx, dy)` | a test written without the key or token named (`Key.Tab` alone); the Kit and the test windows |
| `pointer-cursor` | in Dome UI and the screens, a `TouchArea` (or a component inheriting it) with a `clicked`, `double-clicked` or `pointer-event` handler of its own sets `mouse-cursor`, and `MouseCursor.pointer` is named only in `primitives/cursor.slint` (`CURSOR_OWNERS`); the areas that keep the arrow are in `ALLOWED` with their reason | a handler its users bind on a component that inherits `TouchArea`; the Kit and the test windows |
| `flickable-viewport` | no `viewport-x`, `-y`, `-width`, `-height`, everywhere | – |
| `no-fill-hover` | no `control-hover` or `control-pressed` in the same statement as `transparent`, everywhere: a control with no fill at rest takes the veil (`StateLook.veil`) | a rest colour held in a property, or `transparent` returned by another statement; a veil written by hand |
| `token-primitive` | no `Palette` (the primitive ramps) outside Dome UI's `tokens/`, everywhere: components and screens use `Theme`'s roles; `Palette` has no `export`, so the compiler refuses an import too | a ramp's value copied as a literal (that is `literal-colour`'s) |
| `switch-branch` | in Dome UI and the screens, outside `tokens/`, no `Theme.mode`, `Theme.dark` or `Size.compact`: the tokens follow the switches, components read the tokens | a switch read through a property bound to it elsewhere; the Kit and the test windows, which set the switches |
| `accessible-role` | a file of Dome UI's `components/` or a screen that places `Pressable` or `FocusTarget` sets `accessible-role` | one role covers the whole file; a control on a raw `TouchArea` or `FocusScope`; the primitives |
| `sorted-lists` | the files listed by `index.slint` and `harness.slint`, and the names in the multi-line exports of `app.slint`, `globals.slint` and `harness.slint`, in byte order, each once; a list it expects and does not find fails | the names one file exports in `index.slint`; the Rust lists |
| `kit-states` | a file of `kit/` other than `kit-data.slint` declares no struct of the same fields as `KitData`'s (`name, state: KitState, enabled`; `name, tone: InkTone`): a section reads `KitData.states` and `KitData.tones` | the same fields in another order, under other names or with one more; a list of bare `KitState` values; the values written out again in a list of another type |
| `test-coverage` | every component Dome UI exports and every component of the app's `components/` is named outside the comments of a `*_headless.rs`, or placed (not only imported) in a `*-harness.slint` test window that one names | what the test checks; a component drawn only inside another one (`UNTESTED`) |
| `token-kit-coverage` | every `out` token of an exported global of Dome UI's `tokens/` is named in `kit/kit-tokens.slint` as `Global.token`, with no exceptions; the `in-out` switches are set, not shown; the private ramps (`Palette`) show through their roles | a token named but not drawn |
| `test-sleep` | no `sleep(` in the `*_headless.rs` tests, `dome-ui-harness/src` and `dome-ui-headless` | a wait by other means; a helper outside those folders |
| `dup-block` | in the `.slint` files of Dome UI and the app (the test windows aside), no block of 6 code lines appears twice: lines trimmed, blank lines, comments, lines of brackets alone and the `import` / `export { … }` lists not counted; a pair of files kept on purpose is in `ALLOWED_DUPLICATES` with its reason. The same over the `*_headless.rs` tests and `crates/ui/tests/support/` (`design_cross_checks.rs`), where the `use` lists, attributes, `mod` lines, gestures (lines starting `headless.`) and the line opening the window are not counted either; kept pairs in `ALLOWED_TEST_DUPLICATES` | a copy with renamed identifiers or lines in another order; a new copy between two files already listed |
| `test-helper-home` | no `*_headless.rs` writes a top-level `fn` named like a helper of `dome-ui-headless` or `tests/support/` (`HOMED_HELPERS`: `settle`, `save_shot`, `named`, `rgba`, `near`, `ink_columns`…, with the names their copies had) | the same helper under another name; a closure doing its job |
| `test-waits` | no `*_headless.rs` declares a `Duration` (or `std::time::Duration`) const named like a wait of `dome_ui_headless::waits` or one it replaced (`WAIT_NAMES`) | a wait under a new name; a duration written at the call |
| `spec-ref` | in the `.slint`, `.rs` and `.md` files of `crates/` and the `.md` files at the root, in `docs/` and `.claude/`, comments included: every numbered `§` reference (a range's end and a list's numbers too: `§ 6.17 / 6.5`, `§ 6.2, 6.3`) names a numbered heading of `docs/screens.md`, or of the `.md` path written just before it (beside the file's crate, at the root, or in `docs/`); every `<path>.md › <Heading>` (`«` allowed, the heading free to run on to the next line) names the exact text of a heading of that doc, case included | a `§` by title (`§ Performance targets`) and a `›` with no doc's path; a wrong but existing heading; a `›` heading followed by more words reads as that heading; a list item without a dot; after a doc's path, a later `§` of the sentence is read against `docs/screens.md` |
| `variant-look` | in Dome UI and the screens, outside a `global …Look`, no ternary decided by a comparison with a value of an enum named `…Variant` or `…Size`, nor, on a look property (`background`, `border-*`, `color`, `colorize`, `tone`, `step`, `stroke`), with one of an enum the file declares: the look per variant is its component's `*Look` global's | a variant first copied into a `bool`; a comparison followed by more conditions before the `?`; an `if` in a function |
| `state-ladder` | no `pressed ? Theme.<x>-pressed : hovered ? Theme.<x>-hover` outside `primitives/state-look.slint`, everywhere: a filled control's steps are `StateLook.accent`, `danger` or `control` | the steps under other names or in another order |
| `disabled-fade` | `Opacity.disabled` is read only in `tokens/`, `primitives/state-look.slint` and the Kit's token page: a disabled fade is `StateLook.faded` | the number through another token or a property; the global under another name |
| `density-prop` | in Dome UI and the screens, outside `tokens/`, no `bool` property named (or ending in) `compact`, `dense`, `small`, `large`, `condensed` or `tight`: density is `Size.compact`, a size is an enum (`ControlSize`) | such a switch under another name or type; a struct field |
| `control-label` | a component of Dome UI's `components/` or of the screens that places `Pressable` or `FocusTarget` sets `accessible-label`, so an icon-only control is never nameless (`icon-label` checks the buttons' uses) | one label covers every control of the component; a label bound to an empty string; a control on a raw `TouchArea` or `FocusScope` |
| `inlined-root` | no component of Dome UI's `components/` or of the app's `components/` puts on its root `opacity`, `visible`, a shadow, `backdrop-blur`, `cache-rendering-hint`, a `%` `width` or `height`, an `animate` of a property that is not its own private or `out` one, or a `Flickable` base («Slint 1.19 traps» below) | a state setting one of them on the root; a base breaking the rule; the primitives, the Kit and the test windows; what the use site does |
| `button-tone` | in `screens/` and `app.slint`, no `Button` sets `tone`: its ink is its variant's, and screens never restyle a component | the app's `components/`; `MenuButton`, `ToggleButton`, `IconButton`; a tone set inside a child of the Button |

The screens, for these rules: `screens/`, the app's `components/` and the `.slint` files at the root of
`crates/ui/ui`.

And tests on the values:

- contrast of every pair listed in «Accessibility and languages» above, in dark and light, plus the age labels and the
  chart marks (`tests/design_contrast.rs`, reading the compiled `Theme` and `Data` globals; the Soft and Vivid
  palettes join it once their transform exists, not yet);
- the minimum ΔE OK between two categories (≥ 0.09) and `on-data` ≥ 4.5:1 on each (the same test);
- density: every compact size ≤ its normal one, `row` ≥ 18, `control` ≥ 20; a spacing step's name is its value and
  every spacing role is a step; each wait of `dome_ui_headless::waits` falls past (or short of) the `Motion` token it is
  named after (`tests/design_tokens.rs`).

**Overlap check** («Layers and collisions» above): a screen test with Slint's testing backend (`ElementHandle`:
position and size by accessible label) opens each state where two layers can meet, at 960 × 600 and 1280 × 800, in
both densities: every popup open with operations running and a notice; Clean-up with a notice; a dialog and Settings
with operations and a notice; the context menu on the last visible row; the status bar's popups; Statistics, Timeline
and Clean-up at 960; the export dialog in its four formats at 960 × 600; the command palette empty and with results,
the shortcuts dialog and About in its three tabs at 960 × 600; a path arriving from File Explorer in each case of
§ 6.20, also with a dialog open. It fails when two floating elements intersect, a popup or the notice is closer than
8 px to the window's edge or touches a bar, a floating element is clipped by its container, or two texts of the
content overlap. Blind spot: only the listed states; a new popup or bar is added to the list in the same commit. (The
prototype runs the same check on the canvas.)

Held only by review, since no check can read them: one primary button per view; the accent never in the data area;
the tone of the text; that a component does what its name says; screens never restyle a component; expected values
come from the spec; a test that passes at once is proved by a mutation.

## Slint 1.19 traps

What Slint 1.19 does and does not do for this design (checked 2026-11-24):

| Need | Slint | Consequence |
| --- | --- | --- |
| shadows, per-corner radii, gradients | `drop-shadow-*`, `border-*-radius`, `@linear-gradient` on `Rectangle` | elevation as specified |
| backdrop blur (glass) | no | no glass («Elevation» above) |
| OpenType features (tabular figures) | no (`Text` has family, size, weight, letter-spacing, overflow, wrap) | a font with tabular default figures (Segoe UI) |
| middle elision | no (end only) | a `path` column elides in Rust (`ElideNav.middle` → `dome_ui::elide`), fed by a measured guess |
| keyboard shortcuts | `KeyBinding` + `@keys()` (1.16) | § 6.2 |
| Shift+Tab in a key handler | `Key.Backtab` from some platforms, Tab with `modifiers.shift` from others (winit on Windows, the tests' `press_key_with`); the window takes both as «previous» (`i-slint-core` `window.rs` ~1486) | a component that hears Shift+Tab itself asks `FocusKeys.backwards(event)`, and Tab in either direction `FocusKeys.moves-focus(event)`, never `Key.Tab || backwards` (`primitives/focus-keys.slint`, rule `input-helper`) |
| tooltips | `Tooltip` element | ours (decision 11, `crates/dome-ui/ui/components/tooltip/tooltip.slint`) |
| context menu, menu bar | `ContextMenuArea`, `Menu`, `MenuItem` | ours (decision 11, `crates/dome-ui/ui/components/menu/menu.slint`) |
| huge lists | `Model` trait, only visible rows | the virtual table |
| pixel buffers | `SharedPixelBuffer` → `Image` | the treemap |
| drag and drop with Explorer | experimental | after the basics |
| live preview | VS Code extension; `SLINT_LIVE_PREVIEW=1` in the app | design work in the Kit window |

The traps:

- An element inside a component without a layout is centred at its preferred size, so an overlay sets
  `width: 100%; height: 100%`; a helper that only holds a popup (`Menu`) does the same, or its coordinates start
  at the parent's centre.
- A conditional cannot mix a percentage and a length (`vertical ? thickness : 100%` does not compile): bind
  `preferred-width` / `preferred-height` and let the placement set the length.
- `&&` next to `||` needs parentheses.
- An enum value whose name matches a property is written in full (`AccessibleRole.text`).
- A window builds and measures its elements as it is created (a component reading its `width` in `init` or
  `changed width` lays it out then), before `design_system::install` wires the globals: a `pure callback` called
  from an `init` or an early `changed` answers its type's default (an empty list, 0). What it hands over is lost
  unless the element hands it over again once the global says it is wired (`ChildWidths.wired`, set by the last
  call of `install!`).
- A layout puts a child shorter than its row at the top, not in the middle: a small icon beside a label is wrapped in
  a `VerticalLayout { alignment: center; }` (the table's sort arrow).
- `Flickable` takes `content-height` and `content-y`, not the deprecated `viewport-*`.
- A `Flickable` pans on a mouse drag unless told not to: while it can scroll it holds every left press back 100 ms
  and takes the drag from the element under the pointer once it moves 8 px within 500 ms of the press
  (`FORWARD_DELAY`, `DISTANCE_THRESHOLD`, `DURATION_THRESHOLD` and `handle_mouse_filter` in
  `i-slint-core-1.19.1/items/flickable.rs`; the element gets an `Exit` and loses its grab). Inside a scrolling
  page, a scroll bar's thumb, a column's grip or a header drag then moves the page instead. No child can keep the
  grab, so every `Flickable` sets `mouse-drag-pan-enabled: false`, as Slint's own desktop `ScrollView` does (rule
  `flickable-drag`; `ScrollArea` sets it for every content it scrolls): the wheel and a touch still scroll it, a mouse
  drag never does (Windows).
- The wheel goes to the element under the pointer first, then to the scrolling page around it if the element rejects
  it: an element that scrolls (the Table, the ScrollBar) rejects a wheel that cannot move it any further, so the page
  scrolls on past its end.
- A `for` over a model property rebuilds every instance when it gets a new model (`ModelRc` compares by pointer),
  and what they held goes with them: a pointer grab mid-drag, a cell's state. Where Rust gives a new model at each
  change (the table's `columns` after a resize, each row's `cells`), repeat over the count (`for at in
  columns.length`) and read `columns[at]`: a count keeps its instances. A list of thousands repeats over the rows in
  view only (`MenuList`: Rust stacks the rows, `MenuNav.top-of` and `index-at`), over a new model of their indices
  (`MenuNav.span`) so a row is built again when it shows another entry: a row kept would carry its state over (a
  highlight fading out on the entry that took its place). An array literal (`[index]`) keeps its instances.
- A binding that reads a property changing every frame (an `animation-tick()` glide) is evaluated again every frame,
  and so is everything that reads it, even when its value stays the same: keep a per-frame value out of what picks
  model rows (the table's `start-row`), or every row is asked of the model again at each frame.
- `visible: false` keeps the element's place in a layout: to take no room, bind its min / preferred / max height
  to 0 (as `KitSection`) or use `if`.
- Properties of an element inside an `if` cannot be read from outside it: copy what is needed to the parent in a
  `changed` handler and in `init` (as `Button` does with its label's `cut`).
- A property named like a built-in one cannot be declared (`row` in a layout child, `padding` on a component):
  pick another name (`inset`).
- Strings have no `contains`, prefix test or regex, and functions have no loops and no recursion: see «Screens and
  Rust».
- A wrapped `Label` is as tall as its font's own lines, not `Type.line`: where Segoe UI is missing (the macOS CI) the
  fallback font's line is shorter, so a row that must keep a height (a toast's first line, as tall as its buttons)
  sets that height as its minimum. A test that passes on Windows can fail there.
- `Text` has no line height to set: a text stepping by lines uses the font's own line, measured by an undrawn `Text`
  in the same font (`Label`'s `line`). A literal `text:` that is never drawn still trips the `untranslated` rule:
  give it a named property.
- A `PopupWindow` takes the keyboard focus when it shows and gives it back when it closes, and while it is open
  the next pointer move goes to the popup layer: never put something that must not take the focus (a tooltip,
  a badge, a hint) on one; draw it in `DomeWindow`'s top layer (`TooltipLayer`, `TooltipHost`). Slint draws every
  popup over the window, so the tooltip of something inside a popup (a menu row's reason) is drawn by that popup's
  own `TooltipHost`, named by the `Tooltip`'s `host` (`menu.slint`, the SearchField's suggestions; a control placed in
  a popup takes it as its `tooltip-host`); ids come from `TooltipLayer.take-id()`, and the popup puts its bubble away
  with `TooltipLayer.clear(host)` when it closes or its rows change (a row gone cannot clear it). A list that must
  leave the focus in a field (the SearchField's suggestions) calls the field's `focus()` right after `show()`: the
  keys then reach the field, and the list follows them through the field's own handlers. A press outside a
  `PopupWindow` never reaches the element under the pointer (`window.rs`, `process_mouse_input`: past a popup that is
  not one of Slint's own menus, no item gets it), and an event sent from inside the window's handling of another is
  undone by it (the pointer's state is taken at its start and put back at its end): a list whose outside click must
  land where it falls (`AnchoredPopup`'s `passes-outside-click`, the SearchField's suggestions) closes on the release
  and has Rust send the press and the release again on the next turn of the loop (`PopupPress`). For the same reason
  the levels under an open submenu hear no move: the submenu's `MenuList` lays an area as large as the window under
  its rows and the `Menu` hands the moves it hears down (`passes-pointer`, `passed-pointer`).
- Slint closes a `PopupWindow` at once, `close-on-click-outside` included, so nothing on it can fade out. A menu's
  popup covers the whole window (`no-auto-close`) with the menu placed inside it, and a `TouchArea` behind the menu
  takes the press outside; closing fades the menu and closes the popup `fast` later (`AnchoredPopup`, the popup of
  each menu level and of the SearchField's suggestions). Until then the popup takes every pointer event in the
  window: a test that clicks right after a menu closes first waits past the fade. Positions inside such a popup are
  window coordinates, so a `Menu` (or a SearchField with suggestions) fits only inside another popup that starts at the
  window's corner too: a `Popup`'s content. There Slint gives the pointer and the keys to the popup opened last (the
  inner list), and a popup closed under one still open leaves that one on screen with its owner gone, so a `Popup`
  closes the popups opened inside it first (`AnchoredPopup`'s `holds-popups`, `PopupNest`).
  When the popup closes, Slint gives the focus back to what had it when it opened (`window.rs`, close_popup_impl): a
  menu's choice, then its `closed`, run after the fade, so a dialog or field the choice opens, or a control `closed`
  focuses, keeps the focus (a control that wants the keys during the fade, a MenuButton's button, takes the focus
  when `is-open` turns false), and a close that lets the focus move on (Tab out of the suggestions) closes the popup at
  once. A test reads a choice's effect after the fade too.
- Two components cannot import each other (`menu.slint` imports `search-field.slint` for the Combobox): the second
  builds from the parts of the first (`AnchoredPopup`, `MenuList`).
- `@children` works inside a component's `PopupWindow` (`AnchoredPopup`), with two limits. Nothing outside the popup
  can reach an element placed there, not even that element itself from its own `init` («Access to property … inlined
  into a PopupWindow via @children is forbidden»): the child's own component raises a callback from its `init`
  (`MenuList.opened`), and handlers and `changed` on the child work. And the popup's component cannot bind to an
  element inside its own popup: it copies the value out with `init` and `changed` (`AnchoredPopup.risen`, a frame
  late).
- A `TextInput` in a `Flickable` brings its caret into view as it moves (`try_scroll_rect_into_visible`): a line of
  chips and text that scrolls sideways needs no scroll code of its own (the SearchField's chips). Any element that
  takes the focus is brought into view the same way (`try_scroll_into_visible`): Tab through the rows of a scrolling
  list needs no scroll code either (ActionProgress' «Stop» buttons).
- A conditional element (`if`) inside a `PopupWindow` is built before the popup takes the keyboard focus, so a
  `focus()` in its own `init` is dropped when the popup opens; an element outside the `if` is built after: its `init`
  raises a counter the conditional element watches with `changed` (the Combobox's search field in `Menu`).
- Inside a `PopupWindow`, `absolute-position` is relative to the popup, not the window: add the popup's own
  `x` / `y` (and its parent's `absolute-position`) to get window coordinates.
- Properties of elements inside a `PopupWindow` cannot be read from outside it: keep a popup's state on the
  component that owns it and let the popup read it.
- `accessible-role` must be a constant: an element that is sometimes an item and sometimes a title gets one
  `if` element per role.
- `forward-focus` cannot name an element inside an `if`. A component whose stop exists only sometimes forwards to a
  `FocusSentinel` that takes only a `focus()` (`focus-on-tab-navigation: false`, enabled only while the stop exists);
  its `reached` raises a counter the conditional stop watches with `changed`, and the stop focuses itself on the next
  turn of the loop. With no stop the sentinel refuses the focus and Slint walks on to the next control (`ScrollArea`,
  a group only while it is a stop).
- A size computed from itself through a layout is a binding loop, and some loops crash the compiler with a stack
  overflow instead of an error (a width that depends on whether a scroll bar shows): lay the scroll bar over the
  content; a row whose height must not follow its text gets a fixed `preferred-height` and its inner layout an
  explicit `x` / `y`.
- A text or a size that depends on an `out` computed from the layout it sits in (a label's `cut`) is a binding
  loop: show it without changing the layout (`opacity`, a colour).
- A wrapping text in an element a `FlexboxLayout` places (a card in the Kit's `KitWrap`) panics at run time with
  «Recursion detected»: its height waits on the width the flexbox gives, which waits on that height. Give the
  wrapping element a width that does not come from the layout (`DriveCard`'s problem line).
- A component whose root sets `opacity`, `visible`, a shadow, `backdrop-blur`, `cache-rendering-hint`, a `%` `width`
  or `height`, or an `animate` of a property that is not its own private or `out` one, or that inherits `Flickable`, is
  not built once and shared: Slint copies its whole code into every place using it
  (`i-slint-compiler-1.19.1/passes/inlining.rs`, `component_requires_inlining`), and into every place using those,
  so a `Button` faded on its root was copied into each Kit section, each of them hundreds of times. The Kit's
  generated Rust reached 129 MB and rustc 13.4 GB; with the fade on a child, 53 MB and 5.5 GB. The fade goes in a
  `Faded` holding the content, another such property on a child at 100 %, and a component that covers its parent
  inherits `Rectangle` instead of a `%` size (rule `inlined-root`). A use site copies a component too when it gives
  it children, sets its `clip`, or the component holds a popup; that one copy stays local.
- `opacity` on a component's root also wraps its children in a layer that the root's size then waits on: a component
  whose size comes from its content and whose row sets its width (`DriveCard` built on `Card`, in a flexbox) gets a
  binding loop. A `Faded` child avoids it.
- `opacity: 1` at a use site cancels a fade only on the component's root: with the fade in a `Faded` child the
  control fades again inside what fades it already. Such a control has an input for it (`fades-disabled`).
- An element in a `for` can hand what it measured to its component by writing into a model element
  (`sizes[index] = size`: Rust's `VecModel` behind it, from a pure callback), for Rust to lay the instances out
  (`DriveTabs`, `src/drive_fit.rs`). Rust reads a model a binding hands it with `row_data_tracked` and
  `track_row_count_changes` (`dome_ui::model::tracked`), or the binding is not run again when a row changes (a recent
  search removed, `MenuNav.section`). A `changed` on the model's length misses a count that comes back to an earlier
  value between two frames (a tab closed and reopened): watch a counter raised by `changed` on the model itself.
- A component whose root sets its own `height` (`Button`) still reports its content's `min-height` and
  `max-height`: a wrapper that forwards those is shorter than what it draws (a `MenuButton` was 16 px around a 24 px
  button, its menu opening under the wrong edge). Forward `height` itself. A `FlexboxLayout` measures such a
  component the same way (its height for a width leaves the root's `height` out: a chip group's chips overlapped,
  a row of buttons came out short): its `Faded` child repeats the height as `min-height` and `max-height` (`Button`,
  `Chip`, `SearchField`, `ToggleButton`, `SegmentedControl`, `DismissButton`).
- Slint animates a change only from a value it has already read: a property first read when drawn (an
  `opacity`) and changed in `init` appears at once. Read the start value in `init` before changing it
  (`PopupSurface`).
- The software renderer puts things on whole pixels: a move of a few pixels runs `linear`, or eased it jumps.
- The software renderer draws no rotation and no scale (`rotate` and `scale` are empty, `// TODO (#6068)` in
  `i-slint-renderer-software`): `transform-rotation` and `transform-scale-*` do nothing on screen. A chevron that
  turns is two icons; a growing element changes its size.
- A `Timer`'s `running` is read once the handler has run, so `running = false; running = true` in one handler is no
  change and a running timer keeps its first wait: a wait meant to count from the last event (a search's rest, a
  type-ahead's reset, a submenu's delay, a glide's end) fires after the first one instead. `running = true;
  restart()` starts a stopped timer and starts a running one's wait again: that is `Wait.start()`
  (`primitives/wait.slint`), the one `Timer` of Dome UI (rule `raw-timer`); a timer that fires again and again (a held
  scroll-bar arrow) starts its `Wait` again from `elapsed`, and a type-ahead's letters are `Typeahead`
  (`primitives/typeahead.slint`). A change of `interval` on a running timer starts its wait again too. `restart()`
  takes the interval the timer last ran with: a new `interval` reaches the timer at the end of the frame, so a wait
  started right after its interval changed runs the old one until then.
- Off-screen shots do not advance time: animations and `Timer`s stay where they started, so a colour caught
  mid-animation in a shot is not a bug.
- `Text` has no `selectable` in 1.19: only `StyledText` has it, without font weight, letter spacing, wrap modes or
  elision. Selectable text is a read-only `TextInput` with no caret (`SelectableLabel`); it cannot elide.
- A `TouchArea` keeps `has-hover` while the pointer is over a child of its own, and loses it over a sibling laid on
  top: what shows on hover and holds buttons (a table row's actions) goes inside the hover's `TouchArea`, or it
  vanishes as soon as the pointer reaches it. A control's own parts laid over it go inside its `Pressable` (its
  `@children`: a chip's `pencil` and `x`), as a field's end controls inside `FieldFrame`.
- Inside a `PopupWindow`, the off-screen tests' `ElementHandle::absolute_position` is also the popup's own: a
  test that checks where a popup opens reads its pixels (the row actions' menu in `table_actions_headless`).
- An `if` or a `for` that a click or a key turns on is built right after that event, before the next frame
  (`ensure_tree_instantiated` runs after every pointer and key event). Reading a layout's `preferred-width` does not
  build it. So a measure made on demand is read by a `changed` handler in the same event: the table's fit builds
  `TableColumnFit`'s header and cells only while a fit asks. A measuring child needs an explicit `x`, or its layout
  info merges into its parent's.
- Slint runs nothing when an element is removed (no handler, no callback; `init` only has no opposite), and 1.19 has no
  pointer hook on `Window`: what an element told a global stays there after it goes. Whoever needs to know asks, and the
  element answers while it lives: `TooltipHost` raises `TooltipLayer.beat` every `Motion.tooltip-watch` while a
  tooltip shows, the `Tooltip` showing copies it into `answer` from a `changed` handler, and one removed answers no
  more. Only the one showing writes: `changed` handlers of one turn run in no set order, so the tooltip just left,
  its beat dropping to 0, would overwrite the answer of the one just reached. `Modal` does the same for dialogs
  (`ModalWatch` raises `Modal.beat` every `Motion.modal-watch` while one is open): several can be counted, so each
  adds itself to `heard`, and a count above the answers drops to them.
- A `Tooltip` told about a press puts itself away until the pointer and the focus leave it. Tell it only about a
  press on its own control: a row's press passed to every cell's tooltip silenced the whole row.
- A `FocusScope` takes the focus on a click unless `focus-on-click: false`: an area that wraps content (the
  `ContextMenu`) sets it, or its right click would take the focus from a selectable text and clear its selection.
- Segoe UI Semibold (600) has proportional digits; 400 and 700 are tabular, so the design uses only those
  («Typography» above).
- A large window built in a debug build needs a deep stack: the Kit overflowed Windows' 1 MB main thread while the
  off-screen tests (2 MB test threads) passed. `crates/ui/build.rs` links the binary with a 16 MB stack on MSVC; a
  test passing off screen does not prove the window opens. Every element a component holds is built with it, on that
  stack: a `Menu` held by every notice overflowed the Kit's stack (`kit_headless`), so a heavy part only one gesture needs
  is built while it is wanted (`if`) and opens from its own `init` (`NoticeCopy`'s menu).
- A layout merges its items' sizes across its other axis by the smallest maximum (`box_layout_info_ortho`): a control
  that caps its `max-height` (or `max-width`) to its preferred size caps every neighbour in a row (or a column) to it.
  A one-line check box beside a wrapped one cut the wrapped one to one line, and a short label over a long one
  narrowed the column. A control that hugs its content takes `horizontal-stretch: 0` / `vertical-stretch: 0` instead,
  keeps its content at the top left when given more, and limits its pointer area to the content (`ChoiceRow`'s
  `hit-width`, `hit-height`); a layout inside it is placed at the top at its own preferred height (`RadioGroup`'s
  grid), or it shares the extra among its rows. The merged maximum is never below the largest minimum, so a test of
  such a cap puts nothing taller-at-minimum in the same row, or asserts the full preferred size.
- `TextInput` tells no focus reason, so it cannot set `InputMode.keyboard` on a Tab: a non-focusable `FocusScope`
  around it hears the Tab's release, which goes to the new focus (`SelectableLabel`).
- A focus walk that finds no stop (a `focus()` or a Tab with nothing that accepts) does not leave the focus nowhere:
  it leaves the last item it tried as the window's focus item, though that item refused it (`publish_focus_item` in
  `i-slint-core-1.19.1/window.rs` stores the item before asking it), and the keys go there and up through its
  parents. A popup with no control still hears Esc that way, so a test that the panel keeps the focus cannot be proved
  by turning its own stop off: the mutation leaves the focus truly nowhere (`clear-focus()`), as only `clear-focus()`
  does (`Popup`'s `panel-stop`).
- A window's width is bound to its content's minimum, so a toolbar item whose width reads the window's `width` makes a
  binding loop through the toolbar's minimum. The window writes its width into a property on `changed width` and the
  item reads that (`app.slint`'s `search-room` for the search field's breakpoints).

## Checklist before «done»

1. The behaviour was listed against Radix / shadcn on the card, and every open design value is a `Pending design`
   token named on the card.
2. The component's header comment holds its interface and what it does not do yet, its tests hold the behaviour;
   `crates/dome-ui/README.md` (its row in the component table) and `docs/decisions.md` follow any change of fact or
   decision.
3. The Kit shows every variant and state, working; the shots were looked at in dark / normal and light / compact.
4. A test window and a headless test prove each behaviour, with expectations from the spec, waits by the clock,
   and one mutation that made it fail.
5. `./scripts/check.ps1` passes (format, Slint format, clippy, every test, licences).
6. After the merge into `develop` and the push, its CI run is watched to the end, macOS included; a red run is
   fixed before the next card.
7. The card says what was done, what was measured, what waits for the owner.
