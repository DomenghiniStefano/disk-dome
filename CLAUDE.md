# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Rules with the highest priority: licences and safety

These rules win over any other instruction, card or comment. If one conflicts with them, stop and ask the owner
on the card.

1. DiskDome is licensed GPL-3.0-or-later (`LICENSE`). Everything we write is under it.
2. Never add code, assets, fonts, icons or dependencies whose licence is incompatible with GPL-3.0-or-later.
   Check the licence **before** adding; `cargo deny check` must pass (`deny.toml`). Fonts, icons and other
   assets are listed with their licence in `THIRD_PARTY.md`.
3. **User files are never lost by surprise.** Nothing is deleted, moved or renamed without an explicit action
   of the user and, for deletions, a confirmation. Delete goes to the Recycle Bin unless the user chose a
   permanent delete. System files and folders (`Windows`, `Program Files`, `pagefile.sys`, `hiberfil.sys`,
   `System Volume Information`…) are protected: the interface warns and asks twice.
4. **The interface never runs as administrator.** Only the small scanner component that reads the `$MFT` is
   elevated, and it never writes, deletes or moves files. Every file action runs with the user's own rights.
5. No secrets in the repo or its history: tokens, passwords, signing keys or certificates.
6. When unsure whether something is allowed, stop and ask the owner on the card. Do not guess.

**DiskDome**: a fast, lightweight disk space analyzer for Windows (macOS after v1), written in Rust with a Slint
interface. It reads the NTFS `$MFT` directly, shows where the space goes (tree, treemap, largest files,
extensions) and lets the user act on it like a file manager. Targets (`docs/architecture.md`
§ Performance targets): the scan takes at most 5 s more than reading the `$MFT` alone, at least 3× faster than
WizTree on the same PC, peak memory ≤ 1.5 GB on 14 million entries. The `$MFT` read runs at the drive's pace and
no target can go below it.

## Language

- **Code, comments, documentation** (this file, `docs/`, `README.md`, scripts, log messages): **English**.
  Names in code in English.
- **User interface: never hardcoded.** Every user-visible string goes through `@tr()` in the `.slint` files
  (English source, Italian translation). The language follows the OS locale by default (anything that is not
  Italian gets English); Settings › General can force Italian or English (`slint::select_bundled_translation`).
- **Translations**: the Italian `.po` is `crates/ui/lang/it/LC_MESSAGES/diskdome-ui.po`, built into the binary.
  A new `@tr` string: `./scripts/translations.ps1` adds it, then translate it by hand; `tests/translations.rs`
  fails on a string missing, untranslated or no longer used. Plurals always as
  `@tr("{n} file" | "{n} files" % count)`, never built from pieces; the same English word with two meanings gets
  a context, `@tr("Menu" => "Open")` (otherwise the context is the enclosing component).
- The engine sends **structured data, never sentences**: errors are codes with values, turned into text by the
  interface. A path or an OS message goes to the log, never into a user-facing sentence built in Rust.
- Every user-visible text follows the skill `dome-wording` (both languages): "tu", short sentences, verb first on
  buttons, no exclamation marks; errors as a noun title, a short cause and a suggested remedy.

## Current state

Steps 0–3 are done. Step 3, the technical proof, ended in a **go** (2026-11-24) on the owner's desktop C:
(3.4 million entries): scan 7.0 s against WizTree's 22–31 s, 0.40 GB against 1.6 GB, 99.1% of folder totals
identical (`docs/decisions.md`). The engine and the CLI are in place. Step 4, the design, is complete
(2026-11-25): every v1 feature is specified in `docs/screens.md` and drawn on the canvas
(https://claude.ai/artifact/9uEkqjsB82zrQAAr9x97CD), and the logos and icons are in `crates/ui/ui/assets/brand/`.
The design system is its own crate, Dome UI (`crates/dome-ui`, imported by the app as the Slint library `@dome-ui`,
name provisional; its map: `crates/dome-ui/README.md`). The design system is complete: its tokens
(`crates/dome-ui/ui/tokens/`), every component of § 5, reviewed to library grade, in `crates/dome-ui/ui/components/`
(the list: `crates/dome-ui/README.md` › Components), and the source checks of `docs/slint.md` › Automatic checks
(`crates/ui/tests/design_conventions.rs`, `design_cross_checks.rs`, `design_tokens.rs`). The Kit window shows every
token, every component and the review board, and checks text and digits. Slint draws with its software renderer only
(decision 9); Segoe UI at 400 and 700 only (decision 8). Menus and tooltips are ours (decision 11): every window
inherits `DomeWindow`, which draws the tooltip, and calls `design_system::install`; menus and the search field's
suggestions open through one private `AnchoredPopup` (`components/menu/anchored-popup.slint`), and every scrolled
content goes through `ScrollArea` (`components/scroll-area/`).
The app's own drive components, `DriveTabs`, `DrivePicker` and `DriveCard` (`crates/ui/ui/components/drive-card.slint`),
are in `crates/ui/ui/components/`, fed by Rust structs (`src/drives.rs`) and shown in the Kit over a fake PC; so are
Explore's `ViewSwitch` (`crates/ui/ui/components/view-switch.slint`) and the status bar's `ActionProgress`
(`crates/ui/ui/components/action-progress.slint`, `src/operations.rs`), shown over a fake queue of operations.
The app's main window (`crates/ui/ui/app.slint`, its screens in `crates/ui/ui/screens/`, `src/main_window.rs`) shows
this PC's drives: the own title bar with the drive tabs, the toolbar with the app menu, the Start tab and a drive's call
to action. «Scan» walks the drive's folders on a worker thread
(`src/scan.rs`: the progress view, the tab's ring, the status bar's operation, Stop with Resume, «scanned today at …»,
errors), or, in the drive's-index mode, reads an NTFS drive's `$MFT` through the elevated scanner (the UAC prompt owned by
the window, the time left); the mode is chosen with the line's «Change» (§ 6.7) and offered only from Program Files.
Explore on a scan (`crates/ui/ui/screens/explore.slint`, composed of `explore-api.slint`, `explore-bar.slint`,
`explore-table.slint` and `map-pane.slint`; `src/explore.rs`, with `src/explore_map.rs` and `src/explore_selection.rs`):
the tree table over the real `Tree` (`src/explore_tree.rs`, only the rows in view) with § 4.9's columns (Files from the
engine's per-folder count, Modified, Created in its Columns… menu; moved and resized by the user), the map under it with
its breadcrumb (`src/map_view.rs`, which the Kit's treemap uses too), the side panel of file types, the ViewSwitch and
the two splitters; the columns, the sort, the view and the splitters are saved in the settings when the window closes.
The bar's «Tree · File list» (Ctrl+Alt+T / L, commands) shows instead the File list (`src/file_list.rs`): every file,
largest first, narrowed by the filters, built and sorted on a worker, Folder sorting by the whole path, one selection
with the tree and the map; its columns are saved as the Tree's, its sort is not yet.
It reads the scan as a `SharedTree` and gives the later parts `explore::{selection, select, refresh, zoom_to}`,
`explore_map::set_dim` and `ExploreApi.item-menu-requested`.
The toolbar's search field and the written filters (`crates/ui/ui/screens/filters-api.slint`, `filter-bar.slint`;
`src/filters.rs`, over the engine's filters: the per-file predicate, the filtered folder totals, the name search, the
written-filter parser and suggestions, `diskdome_core::{Filter, FilteredTotals, NameQuery, parse_search, suggest}`)
narrow Explore per tab: counted on a worker, the last search wins; complete filters become chips named in the filter
bar; the tree keeps what passes with its folders faint, the side panel, the map's dim, the section bar and the status bar
count it; the suggestions show the drive's values; the recent searches live in the settings; a selected item hidden says
so in its badge and one notice; Back brings a search back. The toolbar's Filters (Ctrl+Shift+F, a chip of the bar opens
its group) opens the Filters panel (`crates/ui/ui/screens/filter-panel.slint`, `filter-panel-api.slint`;
`src/filter_panel.rs`), on Dome UI's `Popup`: each change writes its group's chips again, so the panel, the chips and the
written text say one filter; the saved filters (`src/saved_filters.rs`, three ready at the first launch) are kept in the
settings, chosen, renamed and deleted with Undo; `owner:` takes the drive's owners, named on a worker (`src/owners.rs`).
A scanned drive's section bar chooses its section (Ctrl+1…6; `crates/ui/ui/screens/nav-api.slint`, `src/navigation.rs`:
each tab's section and its 30-step history, Back and Forward with Alt+← / → and the toolbar's Back, Overview after a
drive's scan, Explore after a folder's). The Overview (`crates/ui/ui/screens/overview.slint`, `src/overview.rs`)
counts its figures on a worker under the tab's filters: the headline, the small map drawn from Explore's map colours,
«You can free» through Clean-up's own `cleanup::can_free_total`, the file types, where the space goes, the largest
files and, on the system drive, Windows' space, whose rows open Windows' own tools unelevated; each drive keeps its
last count; a folder or file drills into Explore, a file type is highlighted in Explore's map. The Timeline
(`crates/ui/ui/screens/timeline.slint`, `src/timeline.rs`) counts the file dates the same way, by local day: Modified
in the last 7 days, When the space arrived (24 months and «earlier», in the age ramp), the Calendar and «From the next
scan»; a bar or a cell opens Explore with its day or month added as a `modified:` chip. Above them, from a drive's second
summary, What changed and History and forecast (`src/timeline_changes.rs`, `crates/ui/ui/screens/changes-api.slint`):
the drive now against a saved summary (the scan before by default, «compared with…» or a History point picks another),
the rows where the change is with the moved folders and «Other folders», every scan's used space and the steady
trend's forecast; the same comparison is the Overview's «Since the last scan» line (`since-last-scan.slint`). Statistics (`crates/ui/ui/screens/statistics.slint`, `src/statistics.rs`) counts the same way every card of § 4.6 (the side tables' owners, links, streams, downloads and volume facts only from the drive's index, «Not available folder by folder» on a walk); Enter or a double-click on a row opens Explore with its chip or its entry selected, «Copy the numbers» puts the rows on the clipboard. The other sections are stubs (`crates/ui/ui/screens/section-stub.slint`) until their cards. A scan read to its end says so in the window's notice
(`crates/ui/ui/screens/notice-api.slint`, `src/notices.rs`; F6 reaches it), and the toolbar scans again or stops.
F5 reads the selected folder (a file's folder) again on a worker with the user's rights and swaps it into the scan
(`scan::rescan`, `Tree::replace_subtree` when no reader holds the tree), its row ringed and its box veiled in the map
meanwhile, the notice saying its change in size; the drive's file actions and scans wait for it. Ctrl+F5 scans the
drive again.
About DiskDome (`crates/ui/ui/screens/about-dialog.slint`, `src/about.rs`) shows the version and Windows with «Copy», the GPL
and the third-party components from `crates/ui/third-party.txt`, written by `scripts/third-party.ps1` and checked against
`Cargo.lock` by `tests/third_party.rs`.
The app's commands are one list (`src/commands.rs`, their words in `crates/ui/ui/screens/commands.slint`): each with its
id, § 6.2 shortcut and keywords, run by the handler its area registers, or disabled with its reason (§ 6.13) until it
has one. The app menu, the window's keys and the toolbar's and section bar's shortcuts come from it; Help and Report a problem
open the browser, the system's only from the app's own run (`main_window::run`): every test reaches a silent one.
Ctrl+K opens the command palette (`crates/ui/ui/screens/command-palette.slint`, `src/palette.rs`), Dome UI's searchable
`Menu` over that list, Settings' sections and main choices, the 5 largest items found by name on a worker, the saved
filters and the drives, its recent commands kept in the settings; Ctrl+\ the keyboard shortcuts
(`crates/ui/ui/screens/shortcuts-dialog.slint`, `src/shortcuts.rs`), by area, searched by action or keys.
Delete from Explore (`src/file_actions.rs` with `src/file_actions/{delete_dialogs,undo,failures}.rs` and the tree's side
in `crates/core/src/edit/actions.rs`, its dialogs `crates/ui/ui/screens/delete-*.slint`, `action-details-dialog.slint`
and `close-dialog.slint`): Del moves to the Recycle Bin and Shift+Del deletes permanently, each asking first over what
`src/delete_plan.rs` sorts out (five items listed, system items and items the filters hide left out until ticked, system
items asked twice, items too large for the Recycle Bin in their own confirmation, a permanent delete's default «Cancel»),
disabled while the filters count; the job runs on a worker (`src/file_queue.rs`, through `file_queue::FileOps`: the
system's only from the app's own run) with its row in the status bar, its rows pending, the tree and its totals edited
item by item, the drive not scanned again and its deletes waiting meanwhile; its notice offers Undo of that action (Ctrl+Z:
the drive shown's last, 10 actions) or, on a failure, the details, «Try again» and «Show in File Explorer»; the window
asks before closing while a job runs, and the app exits only once the item in hand is done.
Rename (F2) and Move to… (Ctrl+Shift+M) (`src/rename_move.rs`, `crates/ui/ui/screens/rename-move-api.slint`,
`move-dialog.slint`, `conflict-dialog.slint`, `system-dialog.slint`) run as jobs of the same queue: F2 opens the
table's field over the row (the map's popup in the Map layout), each name checked as Windows does and against its folder,
a failure said under its row, a system item asked twice; Move to… lists the items, the destination typed or browsed and the last 5 with their free
space, blocks a drive without the room, asks each conflict («Keep both», «Replace» to the Recycle Bin, «Merge», «Skip»,
«Cancel all», the same for the others); on another drive each item is copied whole, checked by its bytes, and only then
its original deleted (`file_queue`'s rule 3); the tree is edited item by item and Undo puts the old name or the old
folder back.
«Choose a folder…» (Ctrl+O), a recent path, «Open in a new tab» and «Open network path…»
(`crates/ui/ui/screens/network-path-dialog.slint`, `src/folder_scan.rs`) open a folder or a network path in a closable
tab of its own, always walked and leaving no summary (`drives::open_folder`); the network dialog checks the path and lets
Windows ask for a password in its own dialog; a scan that ends while the window is not in front is told by a Windows
notification. Dropping a folder is not built: Slint 1.19's winit backend hands no dropped file to the app.
The engine also has the file categories and the totals per extension (`diskdome_core::stats`), the numbers of the Overview, Timeline, Statistics and Big and old (`diskdome_core::views`, the age buckets in `diskdome_core::age_bucket`), the tree's in-place edits with their folder totals (`crates/core/src/edit.rs`, shared as `SharedTree`), the filters' writer (`Filter::written`), this PC's volumes, a volume's free space, Windows' own tools and the file actions
(`diskdome_platform::file_ops`: Recycle Bin and restore, permanent delete, rename, move, copy to a free place; copy and
cut and paste not yet called by the interface). Scan mode 1
has its elevated scanner, `diskdome-scanner` (`crates/scanner`), and the interface's call
`diskdome_platform::elevated::scan_volume` (UAC prompt, shared memory), which «Scan» uses in that mode. A drive scanned
to its end leaves its summary in `%LOCALAPPDATA%\DiskDome\scans\<volume serial>\` (`diskdome_core::{Summary, compare}`,
`docs/architecture.md` › Saved scan summaries); the Timeline and the Overview compare with them, and Settings › Saved
summaries (`src/saved_summaries.rs`, `crates/ui/ui/screens/settings-summaries.slint`) lists and deletes them, one with
«Undo» (deleted for good when its notice closes or the app exits). The settings are kept in
`%LOCALAPPDATA%\DiskDome\settings.txt` (`src/settings.rs`, `docs/architecture.md` › Settings): the language, theme,
density, units and window size apply at launch, «Like Windows» follows Windows. The Settings dialog
(`crates/ui/ui/screens/settings-dialog.slint` and its `settings-*.slint` sections, `src/settings_dialog.rs`; Ctrl+,, the
toolbar, the status bar's mode and unit, the map's «Change in Settings», the scan mode line) changes them at once through
`settings::update`: General, Appearance (the map styles as tiles drawn by the treemap's renderer), Scan (the mode is
kept between sessions), Columns, File Explorer; «Restore the defaults…» asks in its bar and keeps the saved filters and
recent lists. The plan and its status: https://claude.ai/artifact/6b7K1hVhjpupdAURw4CfFP.

## Commands

```
cargo run -p diskdome-ui            # the desktop app (binary `diskdome`)
cargo run -p diskdome-cli           # the command line (benchmarks, JSON export)
cargo run -p diskdome-ui --features kit -- --kit   # the Kit window: every component, variant and state
cargo test -p dome-ui-harness --test button_headless   # one component's off-screen test, without building the app
./scripts/check.ps1                 # format, clippy, tests, licences: what the CI runs
./scripts/slint-format.ps1          # format the .slint files (-Check: what the CI runs)
slint-compiler crates/ui/ui/dev-app.slint -L dome-ui=crates/dome-ui/ui/slint-project.json -f rust -o /dev/null   # check every .slint in seconds, before any cargo build (docs/slint.md › Off-screen tests)
./scripts/translations.ps1          # add new @tr strings to the Italian .po (cargo install slint-tr-extractor)
./scripts/third-party.ps1           # after Cargo.lock changes: About's third-party list (cargo install cargo-about --locked --features cli)
./scripts/proof.ps1                 # step 3 go / no-go on this PC's C: (asks for admin once)
./scripts/installer.ps1             # the Windows installer (Inno Setup 7, installer/diskdome.iss) into target\installer
cargo run -p diskdome-cli --release -- summary C: --out FILE   # write, time and read back a scan summary (§ 12 test 14)
cargo run -p diskdome-cli --release -- summary-list --synthetic 60   # time the list of 60 saved summaries
cargo run -p diskdome-cli -- elevated-scan C:   # scan mode 1 end to end, from a normal prompt (builds the scanner first: cargo build -p diskdome-scanner)
cargo run -p diskdome-cli --release -- views --synthetic 14300000   # time the views' numbers and their extra memory
cargo run -p diskdome-cli -- usn C: 30          # read C:'s USN journal as this user for 30 s and print the changes (live updates)
node scripts/kit-compare.mjs --canvas <copy> --out <folder>   # the Kit beside the design canvas (docs/slint.md › The Kit)
cargo deny check                    # licences and advisories (cargo install cargo-deny --locked)
```

## Architecture

Full description: `docs/architecture.md`.

| Folder | Package | Role |
| --- | --- | --- |
| `crates/core` | `diskdome-core` | data model, folder totals, sorting, per-extension statistics; no OS or UI dependency |
| `crates/scan-ntfs` | `diskdome-scan-ntfs` | Windows: reads the `$MFT`; empty on other platforms |
| `crates/scan-fs` | `diskdome-scan-fs` | directory walk: other drives, folders, network paths, no-admin mode, macOS |
| `crates/treemap` | `diskdome-treemap` | squarified layout, rendered by the CPU into a pixel buffer |
| `crates/ui` | `diskdome-ui` | the Slint app (binary `diskdome`): screens, the Kit |
| `crates/dome-ui` | `dome-ui` | the design system, Dome UI: a Slint library (`ui/`, imported as `@dome-ui`) and its Rust half; no DiskDome screen, drive or scan (its file family is about files on purpose, `crates/dome-ui/README.md`) |
| `crates/dome-ui-harness` | `dome-ui-harness` | the components' test windows (`ui/`) and their off-screen tests (`tests/`), built without the app or the Kit |
| `crates/dome-ui-headless` | `dome-ui-headless` | the off-screen Slint platform of every UI test and measurement: the software renderer into a buffer |
| `crates/cli` | `diskdome-cli` | benchmarks and export |
| `crates/scanner` | `diskdome-scanner` | the small elevated component of scan mode 1: reads one volume's `$MFT`, hands the tree back through shared memory |
| `crates/platform` | `diskdome-platform` | OS services outside the scanners (process memory, this PC's volumes and their free space, Windows' own tools, the own title bar, the directory walk's folder listing, the elevated scan's launch and hand-over, the scan summaries' folder, the file actions, the shell commands, the clipboard, Windows' pickers, a network share's answer and sign-in, and Windows' notifications) |

- Data flows one way: scanners write into `core`; `ui`, `treemap` and `cli` read without copying.
- The data model is one array per field with `u32` indices (for NTFS the index is the MFT record number),
  names in UTF-8 pages, children in CSR arrays, no full path stored (~70 bytes per entry measured).
- Every file action updates the model and the parents' totals at once; outside changes come from the USN
  journal.
- Administrator rights: three scan modes (UAC prompt / installed service / no admin); the UAC one is preselected
  when DiskDome runs from Program Files (else no admin), said in one line on the Start tab with «Change», and
  changeable in the settings; no first-launch dialog. See rule 4.

## Performance

Performance is the product. Every engine change is measured with `diskdome-cli` (time and peak memory) before
and after, and the numbers go in the PR.

- No per-entry heap allocation in the scan path; no `String` or `PathBuf` per entry.
- No hash map where an index works (the MFT record number is already a dense index).
- The interface asks only for the visible rows (Slint `Model`); nothing copies the whole tree.
- The treemap is redrawn only on resize or zoom.
- The targets (`docs/architecture.md` § Performance targets, met on both PCs, 2026-11-24 and 2026-11-26): scan ≤ `$MFT` read
  alone + 5 s, ≥ 3× faster than WizTree on the same PC, peak ≤ 1.5 GB on 14 million entries, ≥ 99% of folder
  totals identical to WizTree's. Any engine change is checked again with `./scripts/proof.ps1` (time, memory,
  `compare` against WizTree).

## Project rules

- **OS-specific code** (`#[cfg(windows)]`, `#[cfg(target_os)]`, Windows APIs) only in `crates/scan-ntfs` and
  `crates/platform` (process memory, the volumes, the title bar, the walk's folder listing, the file actions, the shell commands — Explorer, Properties —, the clipboard and the pickers). The CI builds
  on macOS too, so nothing Windows-only leaks elsewhere. Tests and `crates/dome-ui-headless` may branch on the OS
  where the platform under them differs (Segoe UI missing on macOS, Slint's Apple keys).
- **No `unwrap()` outside tests, no `_ =>` on an enum, no glob imports**: workspace lints in the root
  `Cargo.toml`, every crate opts in with `[lints] workspace = true`. Code generated by Slint is wrapped in a
  module that allows them (`crates/ui/src/lib.rs`).
- `cargo fmt` for Rust and `./scripts/slint-format.ps1` (Slint's own formatter) for `.slint`; nobody formats by
  hand. LF line endings (`.gitattributes`, `.editorconfig`).
- The docs say what the code does: a change to a fact written in this file, `README.md` or `docs/` updates it
  in the same commit. A new decision goes in `docs/decisions.md`.

## Implementation rules

Clean code, small components, one source of truth. They apply to Rust and Slint alike.

- **Library-grade components** (`docs/slint.md` › Library-grade components): a design-system component is as solid
  as a shadcn / Radix one: full behaviour, every placement, alignment and overflow case, accessible, parameterised with
  token defaults, no DiskDome screen, drive or scan. Its behaviour is listed against its Radix counterpart on the card
  before it is built. A Slint built-in that cannot follow the design is replaced by ours without waiting.
- **One job per unit.** A function, component or file does one thing and its name says which. Split when a
  name needs «and».
- **No magic values.** A number, string or colour with a meaning gets a name: a Rust `const`, a Slint token
  or a named property. Bare literals only for `0`, `1`, `100%` and the like.
- **Written once.** The second copy of a piece of logic is extracted (a function, a Slint primitive, a
  pure-function global), never pasted. Two components that do the same thing (a timer that waits, a type-ahead, a
  hover fill, a roving focus, a fade, a Kit feeder's mapping, a test helper) share one primitive, one Look or Nav
  global, or one Rust function. Before writing a handler, helper or constant, grep for its key line
  (`Key.Escape && tip.shown`, `fn settle`, `const GIB`): a hit elsewhere means the copy is extracted in the same
  commit. Where a rule can read it from the source, a check in `crates/ui/tests/design_conventions.rs` keeps the copy
  from coming back.
- **Test helpers have one home.** Pointer, keys, frames, pixels, shots and the waits derived from Motion tokens live
  in `crates/dome-ui-headless`; fixtures shared by several test files of one crate in its `tests/support/`. A
  `*_headless.rs` defines only what is specific to its component. A wait is named after its token, not the gesture.
  One behaviour per `#[test]`: each test installs the headless platform on its own thread. The checks `test-helper-home`,
  `test-waits` and `dup-block` (`crates/ui/tests/design_cross_checks.rs`) keep the copies from coming back.
- **One fact, one language.** A rule both Rust and Slint need (a title, an icon, a unit) is computed on one side and
  called from the other (`invoke_*`, a `Nav` callback); the Kit's fake data goes through the app's real builders and
  formatters. A comment «the same rule as …» is the sign of a copy.
- **The smallest complete change** (skill `ponytail`): reuse before adding, no option, wrapper or «for later» code
  nobody asked for, deletion beats addition; never fewer features, never a skipped test, accessibility or rule.
- **States and variants are enums**, never strings or loose bools; Rust `match` is exhaustive.
- **Comments say why**, not what the next line does. Every file opens with one line on its role and, when a doc
  section describes it, that section (`§ 6.2`).
- **Tests come with the change**: a behaviour gets a test, a bug fix starts with a failing one. UI tests run
  off screen (`crates/dome-ui-headless`), never in a window: a component's in `crates/dome-ui-harness` (its test
  window in `ui/`, its test in `tests/`), the app's, the Kit's and the Table's (fed by the Kit's fake rows) in
  `crates/ui/tests`.
- **A test that passes at once is proved**: break the behaviour on purpose (a mutation), see the test fail, then
  restore from a copy taken before the mutation, never with `git checkout` (it brings back the last commit and
  drops the uncommitted work).
- **Before «done»**: `./scripts/check.ps1` (format, clippy and tests with every feature, licences) passes. It takes
  over 10 minutes from a fresh worktree: run it in the background. From Windows PowerShell 5.1, cargo's progress on
  stderr reads as a failure: run it as `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check.ps1`
  from Git Bash and read its exit code. If a build runs out of the page file (`os error 1455`, «Il file di
  paging è troppo piccolo»; it did with full debug info, before the lighter `[profile.dev]`), run
  `check.ps1 -Jobs 2`.
- **After a push to `develop`, watch its CI run to the end** (`gh run list`, then `gh run view <id>`) and fix a
  red one before the next card; the CI builds on macOS too, which the local checks do not.
- **Expected values come from the spec**: compute them before running; a failing test is first read as a bug in the
  code, and only an expectation proven wrong by the spec is changed, with the reason in its comment.

### Slint

The Slint rules (layers, tokens, components, properties, globals, models and threads, the Kit, the off-screen tests, the
Slint 1.19 traps) and the checklist before «done» are in **`docs/slint.md`: read it before touching a `.slint`
file, a test window or a headless test.** The project skill `/slint` (`.claude/skills/slint/`) loads it.

## Interface and design

- **Compact and data-dense**: the owner wants small controls and no empty bands. The values, each with its use and
  reason, are Dome UI's token files (`crates/dome-ui/ui/tokens/`); the rules in `docs/slint.md`, the screens in
  `docs/screens.md`.
- **Design is decided with the owner, in dedicated sessions.** Do not invent or restyle interface on your own:
  until a design exists, a screen stays a functional placeholder (correct, translated, keyboard-usable). A
  visual problem you notice goes on a card for the owner, not into the code.
- Every visual value is a token; no `px` and no colour written by hand outside Dome UI's `tokens/`; a new
  component or variant appears in the Kit window first; screens never restyle a component (how: `docs/slint.md`).

## Standard

This project follows the Dome standard (skill `dome-standard`; EmuDome is its reference). Below: only its stack
mapping and its deviations.

- **Stack mapping** (Slint 1.19):
  - tokens: one `global` per family in `crates/dome-ui/ui/tokens/`, files named as EmuDome's (`theme`, `data`,
    `spacing`, `size`, `radius`, `border`, `shadow`, `opacity`, `layers`, `type`, `motion`); colours on two levels,
    the private ramps (`Palette`) and `Theme`'s roles, the only ones components read (rule `token-primitive`);
  - theme: `Theme.mode`, set from Rust, read by no component (rule `switch-branch`); no accent switch (one accent);
  - density: the `Size` global's `compact` switch, set from Rust, read by no component (rule `switch-branch`);
  - components: `crates/dome-ui/ui/components/<name>/` (Dome UI, one folder per component or family) and
    `crates/ui/ui/components/` (DiskDome's own), imported by screens only through `@dome-ui`;
  - variants: enums in the component's file (those a primitive needs too in `kit-state.slint`, `notice.slint`,
    `popup.slint` and `tones.slint`);
  - primitives: `crates/dome-ui/ui/primitives/`, used by components, never by screens;
  - the Kit: `cargo run -p diskdome-ui --features kit -- --kit`, its sections listed in `kit.slint`;
  - conventions check: `cargo test -p diskdome-ui --test design_conventions` (rules and blind spots in
    `docs/slint.md`).
- **Deviations**, each a product or stack difference that stays:
  - **two themes** (dark, light), no black/OLED theme: a desktop app;
  - **a separate harness crate** (`crates/dome-ui-harness`) for the component test windows: one crate holding every
    window made a test round slow;
  - **own primitives** (`Pressable`, `FocusTarget`, `Placement`, `PopupSurface`, `TooltipLayer`…): Slint has no
    headless component library;
  - **role names** `bg surface raised field control line edge`, not EmuDome's `surface-low…highest`: renaming buys
    nothing visible; new roles take EmuDome's names;
  - **density and sizes**: controls 24 · 28 · 32 (compact 20 · 24 · 28), rows 22, body text 13 px (Windows' size);
  - **type**: Segoe UI at 400 and 700 only (decision 8), not Geist;
  - **radii** square (1 to 4 px, no pills), **icon stroke** 2 px (the software renderer thins thinner strokes),
    **focus gap** 1 px (rows are 22 px);
  - **motion durations** 90 · 140 · 200 ms (desktop speed);
  - **no glass or backdrop blur**: the software renderer (decision 9);
  - **layers**: popups are Slint `PopupWindow`s, not a z-index scale;

## Workflow

- Work comes from the board, card by card, in priority order. Say on the card what was done, what was
  measured, and what could not be done.
- Git: `develop` is the development branch, `main` holds releases only. Work happens on branches named
  `<type>/<name>` (one per card, in worktrees under `C:\Projects\disk-dome.wt\<name>` on the desktop,
  `C:\PersonalProjects\disk-dome.wt\<name>` on the laptop) merged into `develop` as `merge: #<card> <branch>`;
  commit subjects end with `(#<card>)`; always commit and push the branch and `develop`; the CI must be green. **No push to `main`**: a release is `develop` merged into `main`
  plus a tag, done by the owner.
- **Never share a `target` folder between worktrees** (no common `target-dir`): Cargo leaves the path out of the
  hash of a workspace crate, so two worktrees reuse each other's build script and generated code, and one branch
  silently compiles another's `.slint` files (it happened, 2026-11-27). Worktrees compile through **sccache**
  instead (`winget install Mozilla.sccache`; `.cargo\config.toml` in the worktrees folder, outside the
  repository, sets `rustc-wrapper`): it keys each compilation on its sources and arguments, paths included, so the
  dependencies come from the cache and our crates never from another worktree. A merged worktree is removed
  (`git worktree remove`).
- Owner-only actions: anything on `main`, releases and tags, repository settings, code signing, licence
  changes, design decisions.
