# Slint development

How DiskDome's interface and Dome UI (its design system, `crates/dome-ui`) are written in Slint 1.19: the layers,
the tokens, the components, how screens talk to Rust, the Kit, the off-screen tests and the traps of Slint 1.19. Read
it before touching a `.slint` file, a test window or a headless test. The project skill `/slint`
(`.claude/skills/slint/`) points here; the checklist at the end is the one to go through before calling Slint work
done.

The look itself is the token files (every value, «Tokens» below) and `docs/design-system.md` (the components and the
screens); this file is how it is built.

## Before writing

- **Read the element's source first** in `~/.cargo/registry/src/*/i-slint-*-1.19.1/` (`builtin_elements.rs`,
  `widgets/`, `i-slint-core/window.rs`, `i-slint-renderer-software-1.19.1/`): what it draws, what it takes (focus,
  the pointer), what can be set, what the software renderer supports. Two days of guessing are one `grep`.
- **List the behaviour against Radix / shadcn on the card** before building a component (`docs/design-system.md`
  § 8.0): what exists, what is missing, what stays out and why. When the card and the spec disagree, or the spec
  is silent on a behaviour, ask the owner before building.
- **As configurable as possible**: where platforms or libraries differ on a behaviour (Windows 11's arrows and
  paging against Radix's jump), it becomes a parameter enum, with the spec's choice as default; every size, colour
  and delay is a property whose default is its token.

## Layers and files

- **Layers**: `tokens/` → `primitives/` → `components/` → screens. Each layer imports only the ones below it;
  screens and `app.slint` import only `@dome-ui` (the library's `index.slint`; its project file makes every other
  file private). Dome UI holds nothing specific to DiskDome: it is the design system of every Dome app.
- **The app's own components** (those that know a drive, a scan or a view: `DriveTabs`, `DrivePicker`, `DriveCard`)
  are in `crates/ui/ui/components/`, built only from `@dome-ui`. For them `index.slint` also exports the primitives
  that give a control its behaviour (`Pressable`, `FocusTarget`, `FocusRing`, `ProgressRing`); screens never use
  them. Their data and their Rust answers (`Drive`, `DriveNav`) are in one file of theirs (`drive.slint`), exported
  by `app.slint` for Rust.
- **Components**: one folder per component in `crates/dome-ui/ui/components/`, the main file named like it
  (`button/button.slint`); a part only one component uses sits in its folder (`button/button-content.slint`), and a
  family sharing parts shares one folder (`menu/`, `choice/`, `field/`, `notice/`, `tool-bar/`). Each file is exported
  from `index.slint` on one line with its variants and sizes, enums declared in the component's own file. An enum a
  primitive needs too cannot live there (the component imports the primitive, and Slint refuses an import cycle): it
  sits in a small file at the root of `ui/` (`kit-state.slint`, `notice.slint`, `popup.slint`; `InkTone` with its
  colours in `tones.slint`). The look for each variant comes from one
  pure-function global in the file (as `ButtonLook`), not from ternaries scattered over the elements. A type only
  the file uses (`ScrollBarPress`) stays unexported in it.
- **Names** follow `docs/design-system.md` § 8.4: a component's enums, row struct and Rust global carry its name
  (`SegmentedWidth`, `SegmentedItem`, `SegmentedNav`); indices end in `-index`; callbacks are events (`selected`,
  never `changed`); one idea has one name everywhere (`wrap-around`, `width-mode`, `tooltip`).
- Formatting is Slint's own formatter, `./scripts/slint-format.ps1` (the CI runs it with `-Check`); nobody formats
  by hand.

### Where a new component registers

A component adds new files and, to the files that list every component, **one line per list**. Each list holds one
item per line in byte order (capitals before lowercase: `TabNav` before `TableNav`), except the Kit window, which
is in drawing order; rule `sorted-lists` checks the `.slint` ones. So two components added on two branches do not
touch the same line; a conflict that remains is resolved by keeping both lines. Never add a second
item to a line, and never write a new component into a shared file.

| What | New file | One line in |
| --- | --- | --- |
| The component, with its enums | `dome-ui/ui/components/<name>/<name>.slint` | `dome-ui/ui/index.slint` (`export { …, its enums } from "components/<name>/<name>.slint";`) |
| Its Rust half | `dome-ui/src/<name>.rs`, with the macro that wires it (`<name>_nav!`), before its tests | `dome-ui/src/lib.rs` (`pub mod <name>;`) |
| Its wiring in the app and the test windows, when it has a Nav or Fit global | – | `ui/ui/app.slint` and `dome-ui-harness/ui/harness.slint` (the names in `export { … } from "@dome-ui"`), and in the `install!` macro of `dome-ui/src/lib.rs` (the only list; `ui/src/design_system.rs` and `dome-ui-harness/src/design_system.rs` just call it) one line in each of its four groups: `use`, macro call, `where` bound, `install_…` call |
| Its Kit sections | `ui/ui/kit/kit-<name>-section.slint`, with its own data in a `Kit<Name>Data` global (the shared `KitData` holds only the states and the tones) | `ui/ui/kit/kit.slint` (one `import`, one `Kit<Name>Section { }` where it is drawn) |
| Its test window | `dome-ui-harness/ui/kit-<name>-harness.slint`, `dome-ui-harness/tests/<name>_headless.rs` | `dome-ui-harness/ui/harness.slint` (one `export`) |
| Its strings | – | none by hand: `./scripts/translations.ps1` adds them to the Italian `.po`, which it keeps sorted by component |
| An exception to a source rule | – | the sorted list of the rule in `ui/tests/design_conventions.rs` (`EXEMPT`, `ALLOWED`, the owners lists `TEXT_OWNERS`, `IMAGE_OWNERS`, `POINTER_OWNERS`, `FOCUS_OWNERS`) or `ui/tests/design_cross_checks.rs` (`UNTESTED`) |

## Tokens

- **The token files are the source of every visual value**: one typed `global` per family in
  `crates/dome-ui/ui/tokens/`: `theme.slint` (`Theme`: colours per theme), `data.slint` (`Data`: file-category and
  age colours), `size.slint` (`Size`: spacing, sizes, radii, borders, opacity, layers; density), `type.slint` (`Type`:
  the font and the type steps), `motion.slint` (`Motion`: durations and easings). Typed (`length`, `color`, `brush`,
  `duration`, `int`): a wrong token does not compile.
- **Each token says what it is for** in its comment, and why its value is what it is when there is a reason (a
  measured contrast, a decision, a Windows size); a reason for several tokens sits once above their group (rule
  `token-comment`). The Kit's token page shows every token (rule `token-kit-coverage`). A token change shows in the
  diff and in the Kit.
- **Run-time switches**, set by Rust from the settings: `Theme.mode` (`dark`, `light`; it follows Windows when the
  setting is «System»), `Size.compact`, `Data.palette`, `Data.style` (`docs/design-system.md` § 4.4),
  `Motion.reduced`. Every value that depends on them is a conditional binding in the token file, so switching
  re-renders without restarting; no component reads them to pick a look.
- **Names say the role** (`row`, `control`, `panel-pad`, `surface`, `ink-muted`), not the value; only the spacing grid
  has numeric names (`space-8`), each its own value (`tests/design_tokens.rs`).
- **A value nobody has decided yet** is still a token, under a `// Pending design` comment with what it is for; a
  literal in a component or a screen is never the way.
- A component reads them by name (`height: Size.row; background: Theme.surface;`); `Label` maps a `TypeStep` to size,
  weight and line through `Type`'s pure functions.

## Components

- **Properties**: `in` by default; `out` only for what the component computes; `in-out` and two-way bindings
  (`<=>`) only when both sides really write, with a comment saying why. Everything that is not the component's
  interface is a private `property` (no direction).
- **Behaviour is never rewritten**: clicks, hover, press, Enter / Space and the focus ring come from
  `primitives/` (`Pressable`, `FocusTarget`, `FocusRing`; `Pressable` also says a middle click, which closes a tab);
  the ring shows only when `InputMode.keyboard` is set.
  Disabled is one `opacity: Size.disabled` on the component's root.
- **Text only through `Label`, icons only through `Icon`** with `Icons.*`; colours through `InkTone`. A new
  icon: the SVG from the pinned Lucide version, its property in `icons.slint`, its entry in the Kit
  (`tests/design_icons.rs` checks all three). A label that may be cut tells its control through `cut`; the control
  says the whole text in its tooltip.
- **A value the spec does not give** becomes a token under `// Pending design`, listed on the card for the
  owner. Never a literal, never a guess presented as decided.
- **Accessibility on every component**: `accessible-role`, `accessible-label`, `accessible-enabled`, and
  `accessible-checked` where it applies; an icon-only button always has its `accessible-label`. Where Slint has no
  role for the thing (a scroll bar), say so in the spec and let the content carry it.
- **A pointer area takes every press under it** (an enabled `TouchArea` always grabs the press): never lay one over
  something that must stay clickable (a label in a row) just to watch the hover.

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
  `SegmentedNav`, `RadioNav`, `TabNav`: `dome_ui::roving`, by `segmented_nav!`, `radio_nav!`, `tab_nav!`) and unit
  tested in Rust.

## The Kit

`cargo run -p diskdome-ui --features kit -- --kit` (`docs/design-system.md` § 9).

- **The Kit is the proof**: every component, variant and state appears in the Kit, in its own
  `kit/kit-<component>-section.slint` that `kit/kit.slint` places (test `kit-coverage`); states are shown with
  `kit-state`, which screens never set.
- **The Kit works, not only shows**: every interactive component in the Kit is wired so that using it does what it
  would in a screen (a check box in a menu flips, a choice is shown, a scroll bar scrolls real content), and the
  owner checks it by hand there. A sample says which option it shows (`KitScrollDemo`'s `name`).
- **A visual change is looked at in the off-screen shots** before it is called done:
  `DISKDOME_KIT_SHOTS=<folder> cargo test -p diskdome-ui --features kit --test kit_headless`. The shots are a local
  look only: never committed, never compared by a test. To find a new section, compare the shot with develop's:
  the first row that differs is where it starts. `--test kit_gestures_headless` saves a shot after each gesture it
  makes on the Kit.
- **The Kit fits the smallest window** (`window-min-w`) with every section shown, so its page never scrolls sideways
  there (`tests/kit_gestures_headless.rs` checks it): samples side by side that would be wider go in a `KitWrap`
  (`kit-parts.slint`, a `FlexboxLayout`: they wrap onto the next line), a sample wider than the page by definition (a
  bar at the smallest window) in a `KitSideScroll`, which scrolls it sideways in its own frame at its true size.
- **The Kit shot covers the whole Kit**: a new section raises `HEIGHT` in `tests/kit_headless.rs` until the last
  section is in the shot (the last drawn row stays above `HEIGHT`); a cut shot hides the new work silently.

## Off-screen tests

UI tests run off screen (`crates/dome-ui-headless`: Slint's software renderer into a buffer), never in a window.

- **One test window per component**: `kit-<component>-harness.slint` in `crates/dome-ui-harness/ui/`, exported from
  its `harness.slint`, with the component placed at points the test can compute and the values it reads as `out`
  properties. Positions and sizes come from tokens; the test asserts them against its own constants before using
  them.
- **The test windows have their own crate**, `crates/dome-ui-harness`: its build compiles only them, not the app or
  the Kit, so a component's test round (`cargo test -p dome-ui-harness --test <component>_headless`) does not
  rebuild the app's interface. Its tests run with the app's translation (`build.rs` copies the app's `.po` into the build folder). The
  Table's test window stays in `crates/ui/ui/kit/`, exported from `dev-app.slint`: its tests drive it with the Kit's
  fake rows and columns (`src/kit_table.rs`, `src/table_columns.rs`), which are written against the app's generated
  types.
- Expected values come from the spec (the token files give the sizes), and a test that passes at once is
  proved by a mutation: both rules are in `CLAUDE.md` › Implementation rules.
- **Time is simulated**: the headless platform gives Slint its own clock, which moves only by `Headless::wait`
  (exactly that long, a frame every 25 ms so a repeating timer fires at its pace), `Headless::advance` (no frame)
  and the gestures `sweep`, `drag` and `wheel_burst` (16 ms per event, the pace a pointer sends them, so a popup
  opened by a click has risen into place by the end of a sweep). Animations and timers are sampled at exact
  moments however slow the machine draws, so a frame mid-animation is read with `advance` or `wait`, never after a
  `std::thread::sleep`, which moves nothing: on the macOS CI a frame read after a real sleep came after the whole
  fade. `frame()` still returns its real drawing time (`table_frame_time_headless.rs`).
- A `Timer` or a `changed` handler is seen one frame later: let two frames run (`settle`) after an action.
- **Test an animation or a visibility by pixels** over frames (`Headless::pixel`), against the window's ground
  read away from everything; `press` / `release` / `hover` / `click_with` drive a held press or Shift+click,
  `middle_click` a middle click and `chord` a key under several modifiers (Ctrl+Shift+T).
- **An interaction test sends the events a real user sends, never one step**: a drag is a press, many moves and a
  release (`Headless::drag`, or `sweep` between `press` and `release` to check the state mid-drag), a turn of the
  wheel is a burst (`wheel_burst`), a double click is two clicks (`double_click`), a window resized is many sizes
  (`resize`), typing is key after key, each with a frame between the events. A jump from the press to the release
  skips the frames where the bugs live: a grip that followed only the first move, a glide that asked the model for
  every row at each frame. `tests/kit_gestures_headless.rs` drives the whole Kit that way and checks the state after
  each gesture; `tests/table_frame_time_headless.rs` limits the time of a glide frame.
- **A component's interaction is also tested inside a scrolling parent**, as it sits in the Kit under the page's
  `Flickable`, not only in its own test window: a parent that scrolls can take a drag from its child (the table's
  grip and scroll bar in the Kit), which a test window with nothing around the component never shows.
- **Anything that animates is tested as two frames that differ**, read some milliseconds apart, **and as two frames
  that do not under reduced motion** (`Motion.reduced`): one frame proves the end state, not the movement.
- **What a screen reader is told is read from the accessibility tree**, never from an `out` property added for the
  test: `i_slint_backend_testing::ElementHandle` finds an element by its accessible label and role and reads its
  description (the table's sorted header, `tests/table_headless.rs`). It needs the generated code's debug info, which
  `crates/ui/build.rs` turns on for the development builds only (`kit`, `spikes`); `dome-ui-harness` has none yet.

## Automatic checks

The rules read from the sources are tests: `crates/ui/tests/design_conventions.rs` reads the `.slint` files one at a
time, `design_cross_checks.rs` reads across files (the tests, the Kit, the docs' headings); what they share is in
`tests/conventions/`. Each rule fires on its fixture in `tests/fixtures/conventions/` (`bad_<rule>.slint` or `.rs`)
or on a unit test, `good.slint` breaks none, and each rule's blind spots are written beside it in the code. A break
the tree keeps on purpose goes in the rule's allow list with its reason (`ALLOWED`, `UNTESTED`); an
entry that no longer matches fails the test, so the lists only shrink. `docs/design-system.md` § 10 lists the first
rules; those added since:

| Rule | Checks | Blind spots |
| --- | --- | --- |
| `file-header` | every `.slint` file opens with a `//` comment line | what the line says |
| `variant-type` | in Dome UI and the screens, no `string` property or struct field named `variant`, `size`, `kind`, `tone`, `side`, `align`, `alignment` or `mode` (or ending in `-variant`, `-alignment`…): they are enums | such a string under another name; `<name>-size`, a size written out as text (`total-size`) |
| `callback-name` | in Dome UI and the screens, no callback ending in `changed` | a change said in other words (`updated`) |
| `index-name` | in Dome UI and the screens, no `int` property named (or ending in) `current`, `selected` or `highlighted`: indices end in `-index` | an index under another name |
| `popup-name` | no `popover` or `flyout` in a name, everywhere | comments and visible text |
| `in-out-reason` | in a component of Dome UI or the screens, an `in-out` property, or one declared with `<=>`, has a comment on its line, just above it, or above the declarations it is grouped with | what the comment says; a `<=>` on a child element; globals (Rust and Slint both write them); the Kit and the test windows |
| `token-comment` | every `out` property of a global in Dome UI's `tokens/` has a comment on its line, just above it, or above the declarations it is grouped with | what the comment says; one comment above a group covers every token of the group |
| `no-transform` | no `transform-rotation`, `transform-scale`, `rotation-angle`, everywhere: the software renderer draws neither (Slint 1.19 traps) | – |
| `flickable-viewport` | no `viewport-x`, `-y`, `-width`, `-height`, everywhere | – |
| `raw-element` (Dome UI) | in Dome UI, `Text` / `TextInput` only in `TEXT_OWNERS`, `Image` in `IMAGE_OWNERS`, `TouchArea` in `POINTER_OWNERS`, `FocusScope` in `FOCUS_OWNERS` | `PopupWindow`, `Flickable` and `Path` have no owners list |
| `accessible-role` | a file of Dome UI's `components/` or a screen that places `Pressable` or `FocusTarget` sets `accessible-role` | one role covers the whole file; a control on a raw `TouchArea` or `FocusScope`; the primitives |
| `sorted-lists` | the files listed by `index.slint` and `harness.slint`, and the names in the multi-line exports of `app.slint` and `harness.slint`, in byte order, each once; a list it expects and does not find fails | the names one file exports in `index.slint`; the Rust lists |
| `test-coverage` | every component Dome UI exports and every component of the app's `components/` is named outside the comments of a `*_headless.rs`, or placed (not only imported) in a `*-harness.slint` test window that one names | what the test checks; a component drawn only inside another one (`UNTESTED`) |
| `token-kit-coverage` | every `out` token of Dome UI's `tokens/` is named in the Kit as `Global.token`, with no exceptions; the `in-out` switches are set, not shown | a token named but not drawn |
| `test-sleep` | no `sleep(` in the `*_headless.rs` tests, `dome-ui-harness/src` and `dome-ui-headless` | a wait by other means; a helper outside those folders |
| `spec-ref` | in the `.slint`, `.rs` and `.md` files of `crates/` and the `.md` files at the root, in `docs/` and `.claude/`, comments included: every numbered `§` reference (a range's end and a list's numbers too: `§ 5.27 / 5.5`, `§ 5.2, 5.3`) names a numbered heading of `docs/design-system.md`, or of the `.md` path written just before it (beside the file's crate, at the root, or in `docs/`); every `<path>.md › <Heading>` (`«` allowed, the heading free to run on to the next line) names the exact text of a heading of that doc, case included | a `§` by title (`§ Performance targets`) and a `›` with no doc's path; a wrong but existing heading; a `›` heading followed by more words reads as that heading; a list item without a dot; after a doc's path, a later `§` of the sentence is read against the spec |

The screens, for these rules: `screens/`, the app's `components/` and the `.slint` files at the root of
`crates/ui/ui`.

Held only by review, since no check can read them: one primary button per view; the accent never in the data area;
the tone of the text; that a component does what its name says; screens never restyle a component; expected values
come from the spec; a test that passes at once is proved by a mutation.

## Slint 1.19 traps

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
  unless the element hands it over again once the global says it is wired (`BreadcrumbFit.wired`,
  `ToolBarFit.wired`, set last by their `install` macros).
- A layout puts a child shorter than its row at the top, not in the middle: a small icon beside a label is wrapped in
  a `VerticalLayout { alignment: center; }` (the table's sort arrow).
- `Flickable` takes `content-height` and `content-y`, not the deprecated `viewport-*`.
- A `Flickable` pans on a mouse drag unless told not to: while it can scroll it holds every left press back 100 ms
  and takes the drag from the element under the pointer once it moves 8 px within 500 ms of the press
  (`FORWARD_DELAY`, `DISTANCE_THRESHOLD`, `DURATION_THRESHOLD` and `handle_mouse_filter` in
  `i-slint-core-1.19.1/items/flickable.rs`; the element gets an `Exit` and loses its grab). Inside a scrolling
  page, a scroll bar's thumb, a column's grip or a header drag then moves the page instead. No child can keep the
  grab, so every `Flickable` sets `mouse-drag-pan-enabled: false`, as Slint's own desktop `ScrollView` does (rule
  `flickable-drag`): the wheel and a touch still scroll it, a mouse drag never does (Windows).
- The wheel goes to the element under the pointer first, then to the scrolling page around it if the element rejects
  it: an element that scrolls (the Table, the ScrollBar) rejects a wheel that cannot move it any further, so the page
  scrolls on past its end.
- A `for` over a model property rebuilds every instance when it gets a new model (`ModelRc` compares by pointer),
  and what they held goes with them: a pointer grab mid-drag, a cell's state. Where Rust gives a new model at each
  change (the table's `columns` after a resize, each row's `cells`), repeat over the count (`for at in
  columns.length`) and read `columns[at]`: a count keeps its instances.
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
  a badge, a hint) on one; draw it in `DomeWindow`'s top layer (`TooltipLayer`). A list that must leave the focus
  in a field (the SearchField's suggestions) calls the field's `focus()` right after `show()`: the keys then reach
  the field, and the list follows them through the field's own handlers. A click outside such a popup only closes
  it; the element under the pointer does not get it.
- Two components cannot import each other (`menu.slint` imports `search-field.slint` for the Combobox): the second
  builds from the parts of the first (`MenuFrame`, `MenuList`, `Placement`) and its own `PopupWindow`.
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
- A size computed from itself through a layout is a binding loop, and some loops crash the compiler with a stack
  overflow instead of an error (a width that depends on whether a scroll bar shows): lay the scroll bar over the
  content; a row whose height must not follow its text gets a fixed `preferred-height` and its inner layout an
  explicit `x` / `y`.
- A text or a size that depends on an `out` computed from the layout it sits in (a label's `cut`) is a binding
  loop: show it without changing the layout (`opacity`, a colour).
- A wrapping text in an element a `FlexboxLayout` places (a card in the Kit's `KitWrap`) panics at run time with
  «Recursion detected»: its height waits on the width the flexbox gives, which waits on that height. Give the
  wrapping element a width that does not come from the layout (`DriveCard`'s problem line).
- An element in a `for` can hand what it measured to its component by writing into a model element
  (`sizes[index] = size`: Rust's `VecModel` behind it, from a pure callback), for Rust to lay the instances out
  (`DriveTabs`, `src/drive_fit.rs`). Rust reads such a model in a binding with `row_data_tracked` and
  `track_row_count_changes`, or the binding is not run again when a row changes. A `changed` on the model's length
  misses a count that comes back to an earlier value between two frames (a tab closed and reopened): watch a counter
  raised by `changed` on the model itself.
- A component whose root sets its own `height` (`Button`) still reports its content's `min-height` and
  `max-height`: a wrapper that forwards those is shorter than what it draws (a `MenuButton` was 16 px around a 24 px
  button, its menu opening under the wrong edge). Forward `height` itself.
- Slint animates a change only from a value it has already read: a property first read when drawn (an
  `opacity`) and changed in `init` appears at once. Read the start value in `init` before changing it
  (`PopupSurface`).
- The software renderer puts things on whole pixels: a move of a few pixels runs `linear`, or eased it jumps.
- The software renderer draws no rotation and no scale (`rotate` and `scale` are empty, `// TODO (#6068)` in
  `i-slint-renderer-software`): `transform-rotation` and `transform-scale-*` do nothing on screen. A chevron that
  turns is two icons; a growing element changes its size.
- Off-screen shots do not advance time: animations and `Timer`s stay where they started, so a colour caught
  mid-animation in a shot is not a bug.
- `Text` has no `selectable` in 1.19: only `StyledText` has it, without font weight, letter spacing, wrap modes or
  elision. Selectable text is a read-only `TextInput` with no caret (`SelectableLabel`); it cannot elide.
- A `TouchArea` keeps `has-hover` while the pointer is over a child of its own, and loses it over a sibling laid on
  top: what shows on hover and holds buttons (a table row's actions) goes inside the hover's `TouchArea`, or it
  vanishes as soon as the pointer reaches it.
- Inside a `PopupWindow`, the off-screen tests' `ElementHandle::absolute_position` is also the popup's own: a
  test that checks where a popup opens reads its pixels (the row actions' menu in `table_actions_headless`).
- An `if` or a `for` that a click or a key turns on is built right after that event, before the next frame
  (`ensure_tree_instantiated` runs after every pointer and key event). Reading a layout's `preferred-width` does not
  build it. So a measure made on demand is read by a `changed` handler in the same event: the table's fit builds
  `TableColumnFit`'s header and cells only while a fit asks. A measuring child needs an explicit `x`, or its layout
  info merges into its parent's.
- A `Tooltip` told about a press puts itself away until the pointer and the focus leave it. Tell it only about a
  press on its own control: a row's press passed to every cell's tooltip silenced the whole row.
- A `FocusScope` takes the focus on a click unless `focus-on-click: false`: an area that wraps content (the
  `ContextMenu`) sets it, or its right click would take the focus from a selectable text and clear its selection.
- Segoe UI Semibold (600) has proportional digits; 400 and 700 are tabular, so the design uses only those (§ 3.3).
- A large window built in a debug build needs a deep stack: the Kit overflowed Windows' 1 MB main thread while the
  off-screen tests (2 MB test threads) passed. `crates/ui/build.rs` links the binary with an 8 MB stack on MSVC; a
  test passing off screen does not prove the window opens.

## Checklist before «done»

1. The behaviour was listed against Radix / shadcn on the card, and every open design value is a `Pending design`
   token named on the card.
2. The spec (`docs/design-system.md` § 5) has the component's interface table; `README.md` of Dome UI and
   `docs/decisions.md` follow any change of fact or decision.
3. The Kit shows every variant and state, working; `HEIGHT` covers it; the shots were looked at in dark / normal
   and light / compact.
4. A test window and a headless test prove each behaviour, with expectations from the spec, waits by the clock,
   and one mutation that made it fail.
5. `./scripts/check.ps1` passes (format, Slint format, clippy, every test, licences).
6. After the merge into `develop` and the push, its CI run is watched to the end, macOS included; a red run is
   fixed before the next card.
7. The card says what was done, what was measured, what waits for the owner.
