# Screens

The product's screens: the main window (§ 2), how the data is shown (§ 4), the components with their variants and
states (§ 5, until each family's behaviour moves to its tests: cards «Ristrutturazione Dome UI · 5»), the patterns
(§ 6) and the tests the design waits on (§ 12). The numbers are those of the former design-system spec, so every
`§ n` reference keeps its meaning. The principles, the rules of the tokens, accessibility, the Kit and the automatic
checks are in `docs/slint.md`; the map of Dome UI in `crates/dome-ui/README.md`; what was decided, and why, in
`docs/decisions.md`.

Decided by the owner in the design sessions; the few points still waiting are marked **⟨open⟩**. The reference
mockup is the Design canvas «DiskDome — design system» (https://claude.ai/artifact/9uEkqjsB82zrQAAr9x97CD): the main
window at real size and interactive (dark / light, normal / compact), the accent choice, the map styles (with
«Folders» on a large window), the full and minimum windows, the Overview and the other new views (§ 4.5),
Statistics, the charts and the features (§ 4.6–4.8), the flows, every control, its states and the errors
(§ 6.11–6.14), the components, the data colours, the deletion dialogs and the first launch. Its values come from the
same source as the token files.

Sources: the owner's other projects (EmuDome's structure, tokens and checks; NoteDome's principles; rapportino's
one-scale density; GameDome's `tokens.json`), `docs/features.md`, `docs/architecture.md`, and Slint 1.19's
documented capabilities (`docs/slint.md` › Slint 1.19 traps).

How to read the tables: sizes are logical pixels (`px` in Slint: they follow the Windows scale factor, so
22 px is 33 physical pixels at 150 %). Colours are sRGB hex; where a colour is made from another one with
transparency, the hex is the result over its usual background, and the alpha form is given too.

## 2. The main window

### 2.1 Anatomy

```
+------------------------------------------------------------------------------------------+
| (D) [C: Windows ==] [D: Dati ==] [E: USB] [emu-dome x] [+]                     _  []  X  | title bar with drive tabs
+------------------------------------------------------------------------------------------+
| [<] [Analizza di nuovo] | [Cerca un file o una cartella  Aa .*] [Filtri]                   [S] [...] | toolbar
+------------------------------------------------------------------------------------------+
| Panoramica  Esplora  Pulizia  Timeline  Statistiche  Attivita  670 GB  usati . 284 liberi | section bar
+----------------------------------------------------------+-------------------------------+
| [Albero|Elenco file] [Tabella|Entrambi|Mappa] [P]     # Data 115 GB  [Mostra] [Cestino] [...] | Explore bar
+----------------------------------------------------------+-------------------------------+
| Nome                 Dimensione   %          File  Modif. | # .pak    119 GB  17,8% 1.503 |
| v C:\                   670 GB  ===== 100%      ...       | # .vhdx  53,3 GB   8,0% 2.498 |
|   > Users               310 GB  ===   46,4%     ...       | # .dll   44,1 GB   6,6%  275 k |
|   > Program Files (x86) 123 GB  =     18,3%     ...       | ...                           |
+-------------------------------- splitter ----------------+-------------------------------+
| [home][up] C: > Users > stefa    docker_data.vhdx . 48,5 GB    [x] Spazio libero  [...] | map header
| +-------------+-----------+------+                                                       |
| |             |           |      |   map (treemap), full width                           |
| +-------------+-----------+------+                                                       |
+------------------------------------------------------------------------------------------+
| 3.789.066 file . analizzata oggi alle 21:14 | 1 selezionato . 48,5 GB  | o in tempo reale | GB  | status bar
+------------------------------------------------------------------------------------------+
```

Window: default 1280 × 800, minimum 960 × 600, size and splitter positions remembered.

| Region | Height normal / compact | Ground | Content |
| --- | --- | --- | --- |
| Title bar | 32 | `frame` (a step deeper than `bg`) | app mark, **drive tabs** (below, `crates/ui/ui/components/drive-tabs.slint`) and «+», drag area (a right click there, or Alt+Space, opens the window menu: Restore, Move, Size, Minimize, Maximize, Close with Alt+F4, disabled where Windows disables them), caption buttons (Dome UI's `CaptionButtons`: 46 × 32 cells, Windows' 10 px glyphs, a red Close under the pointer); the active tab takes `bg` and joins the toolbar, with a 2 px `accent` mark under its content; while another window is active the tabs' names, labels and icons and the caption glyphs turn `ink-faint`, as Windows 11 dims an inactive caption (only the ink changes; a caption glyph under the pointer is `ink` again) |
| Toolbar | 36 / 32 | `bg` | only what works everywhere: Back; «Scan again» (secondary; before the first scan the call to action is in the middle, § 2.2) or «Stop»; search («Search for a file or folder», case and regex toggles) and Filters once the drive is scanned; Settings; «⋯», the app menu (Export…, Command palette, Keyboard shortcuts, Settings, Help, Report a problem, About DiskDome; § 6.19) |
| Filter bar | 28 / 24, only when a filter is active | `bg` | filter chips, «Clear filters» |
| Info bar | 32 / 28, only when there is a message | state soft fill; `control` when neutral | one message with its action (scan mode, errors) |
| Section bar | 28 / 24, once the drive is scanned | `bg` | the six sections (§ 6.11) left; the drive's summary right, a link to Statistics |
| Explore bar | 28 / 24, Explore only, full width | `bg` | «Tree · File list», the layout «Table · Both · Map», the File types panel toggle; on the right the **selection**: swatch, name, size and «Show», «Move to the Recycle Bin», «⋯» (the right-click menu), or with nothing selected «No item selected» in `ink-faint` |
| Content | rest | `surface` | the current section; in Explore the table and the side panel |
| Splitter | 1 (6 to the pointer) | `line` | resizes table vs treemap |
| Map header | 28 / 24 | `bg` | home / up, breadcrumb of the zoom root; on the right the hovered item (or the zoom root's summary), the «Free space» checkbox and the options menu (style, names, shape and colours, § 4.5) |
| Map (treemap) | ≥ 120 | `bg` | the treemap, full width |
| Status bar | 22 / 20 | `bg` | From the left: the drive's counts and when it was scanned (or the scan's progress), the selection; then, at the right, the running operations (`crates/ui/ui/components/action-progress.slint`), «Live», the scan mode, the unit. Nothing in it wraps: at narrow widths the left texts shorten first, then the operations' label (`docs/slint.md` › Layers and collisions) |

**Drive tabs**: one tab per **local drive, always present** (they are few and fixed; a USB drive appears when plugged in
and leaves when removed, its scan kept until then), plus one **closable** tab per folder or network path the user
opened. Switching tab is instant: each scanned tab keeps its model, selection, expanded folders and zoom. Selecting a
tab not scanned yet shows the «not scanned yet» state of § 2.2.

- **Start** (owner, 2026-11-24; called «Start» in Italian too): a tab before the drive tabs, never closed: every drive
  and recent folder at a glance and the ways to choose what to analyze (§ 6.16). The app opens there the first time;
  afterwards it opens where the user left it. Once a drive has been scanned, the drive cards become the All drives
  chart (§ 4.7; artboard «StartDopo»): one row per drive on a shared scale, with «Open» or «Scan», then the recent
  folders.
- **Unplugged**: a USB drive removed while its tab is not current leaves at once; the current one stays, says «Not
  connected…» and closes like a folder tab.
- **Placement** (owner, 2026-11-24): the title bar, if test 1 passes; otherwise the toolbar. The three options stay in
  the mockup («schede» in the Tweaks):
  - **title bar** (proposal): as Explorer, Terminal and browsers on Windows 11. No extra height. Needs DiskDome's
    own title bar (§ 12, test 1). The window title «DiskDome — C:» stays the window's name for the taskbar.
  - **toolbar**: at its left, letters only (labels in the tooltip), search narrows to 220 px. No custom title
    bar; tight at 960 px.
  - **own row**: a 30 px strip under the native title bar. Simplest; costs one table row.
- **Memory**: every scanned tab keeps its model (C: is ~0.9 GB, `docs/architecture.md`). If the total passes a limit
  (to be set after test 2, § 12), the least recently used tab releases its model (an MFT rescan takes seconds) and
  shows it as a state, `released`, whose tooltip says § 6.14's «Scanned 10 minutes ago: read again when needed, to
  save memory».

The side panel (extensions / categories) sits on the right of the table, 300 px by default (266–480: at its narrowest
its four columns are at their own minimums, 72 + 72 + 56 + 56, with the scroll bar's 10 beside them, so it never
scrolls sideways; `Size.side-panel-min`). Both splitters are remembered; the side panel can be hidden from the toolbar
and with Ctrl+Alt+P. The panel toggles and the search's `Aa` / `.*` are `ToggleButton`s.

**File types panel** (`crates/ui/ui/file-types-panel.slint`): its own header at the tab bar's height, with the section label
«File types» and the `SegmentedControl` «Extensions | Categories», filling the rest of the header. With the map
coloured by age (§ 4.5) the section label is «File ages», the control is hidden and the rows are the six age buckets. While
a highlight is active, a small ghost button, `x` alone (its name and tooltip «Clear the highlight»: with its text it
leaves the control 110 of the 300 px), clears it.
A table with: swatch (10 × 10, radius `swatch`, the exact shade), extension (`.js`, `body`) or category name, size,
%, files. Category mode groups rows under the category with its total; a category row expands to its extensions. A
click highlights in the treemap and the table (§ 4.4); a double-click adds it as a filter chip. The footer (row
height, `bg`): «312 extensions · 931 GB».

**Layouts of Explore** (owner, 2026-11-24: «give all the space to the squares, or only to the folders, so it is easy for
anyone»): a `SegmentedControl` with icon and word in Explore's bar, remembered:

| View | Shows | Use |
| --- | --- | --- |
| **Table** (Tabella) | Explore's bar, table, side panel; no map | lists, numbers, keyboard work |
| **Both** (Entrambi) | the table above, the map full width under it: 42 % of the content height (header included) until the user moves the splitter, then the splitter is remembered | the default |
| **Map** (Mappa) | the map fills the content beside the side panel (its legend); no table | the most intuitive view for someone who has never used a disk analyzer |

Shortcuts Ctrl+Alt+1 / 2 / 3. «Map» is the view to try first with non-technical people (§ 12).

What each window size gets (owner, 2026-11-24: «a full window and a reduced one, as examples»; computed by the
mockup's layout, artboards «Main», «MappaFull», «MappaRidotta»). Names counted with «Names: Many» (§ 4.4) on the
mockup's C: drive.

| Window | Density | «Both»: table rows · map | Names in «Both» | «Map»: map beside the side panel | Names in «Map» |
| --- | --- | --- | --- | --- | --- |
| 1920 × 1032 (maximized at 1080p, taskbar visible) | normal | 22 · 1920 × 344 | 94 | 1619 × 857 | 206 |
| | compact | 27 · 1920 × 358 | 98 | 1619 × 875 | 217 |
| 1280 × 800 (default) | normal | 16 · 1280 × 247 | 62 | 979 × 625 | 94 |
| | compact | 20 · 1280 × 261 | 62 | 979 × 643 | 100 |
| 960 × 600 (minimum) | normal | 10 · 960 × 163 | 34 | 659 × 425 | 56 |
| | compact | 13 · 960 × 177 | 30 | 659 × 443 | 55 |

(With the section bar and Explore's full-width bar of § 6.11.)

The search field is 320 px wide in the toolbar; below 1100 px of width it narrows to 200 px; above 1600 px it grows
to 400 px. Nothing else changes with the size: the same regions, more rows and a larger map.

### 2.2 Window states

| State | What the window shows |
| --- | --- |
| **Drive not scanned yet** (its tab is open) | **one call to action**, centred, 560 px wide: drive icon 32, «Find out what takes up space on E:» (`display`), label · file system · used of total (from Windows, no scan) and a 6 px usage bar; the **hero** button «Scan E:» (`primary`, 40 px, `crates/dome-ui/ui/components/button/button.slint`), the only primary on screen, with «It only reads: nothing is changed.» beside it; one line on the scan mode with «Change» (§ 6.7); then «Other drives» (one row each, «Scan» or «Open» secondary) and «Scan a folder…» with the drop target. No section bar; the toolbar shows only Settings and «⋯». The scan shows its progress in place, with «Stop» |
| **Empty** (no scan yet) | the **Start** tab (§ 6.16): «What do you want to analyze?», every drive of this PC as a card with Windows' numbers, the recommended one with the only primary button, «Choose a folder…», «Open network path…», the drop target, the scan mode line and «How it works» in three steps (artboard «Inizio») |
| **First launch** | the empty state above, no dialog (§ 6.7, proposal) |
| **Scanning** | a drive never scanned: the content becomes the **progress view** (artboard «Analisi»): «Analysis of Windows (C:)» and the percentage, an 8 px bar, what it is doing now («Reading the drive's index: 8.2 of 13.7 GB») with the time left on the right, three counters growing (files found, folders, space counted), the phases each with its state and its own bar, «You can keep using the PC. At the end C:'s Overview opens.», «Stop». A drive already scanned: its last scan stays on screen, a 2 px progress line under the toolbar (determinate when the MFT size is known, else an indeterminate segment sliding) and the same words in the status bar. With a folder walk Explore fills while it reads; until it does, a folder walk shows the same progress view, «Reading folders: 8.2 of 13.7 GB» without the time left or the phases (one phase, and no estimate it could keep), its percentage held at 99 % until the walk ends (`crates/ui/ui/screens/scan-progress.slint`). An index read says «Waiting for your permission to read the drive's index» until the scanner answers, then «Reading the drive's index: 8.2 of 13.7 GB» with the time left beside the percentage, both from the share of the index's records read (no phases yet) |
| **Ready** | everything shown; the status bar says when the drive was scanned and, the same day, how long it took («scanned today at 21:14 in 31 s», «… in 1 min 35 s») |
| **Live** | the status bar's dot is `success` with «Live»; an outside change updates rows in place, no animation |
| **Live updates off or paused** | dot `ink-faint` with what applies: «Live updates paused» (by the user, or the journal overflowed), «Live updates off» (Settings), «No live updates» (not NTFS, network path, folder walk, a folder scanned apart); a click opens a popup with the reason and its one action (§ 6.17) |
| **Scanning another drive** | the current tab stays usable; the scanning tab shows a progress ring instead of its icon and the status bar lists «Analysis of E:» among the running operations, with «Stop» (`crates/ui/ui/components/action-progress.slint`, § 6.17) |
| **Scan stopped** | folder walk: what was read stays, with a `warning` info bar «Scan of E: stopped at 42%: partial results, totals lower than real.» and «Resume»; drive's index: the previous scan stays (§ 6.17) |
| **Error** | an info bar (danger) under the toolbar with what happened and what to do; the previous scan stays visible if there is one |

## 4. Showing the data

### 4.1 Numbers and units

- **Sizes**: three significant figures, the unit switching at 1000 of the current unit: `512 B`, `1,23 KB`,
  `12,3 MB`, `123 GB`, `1,02 TB` (Italian) / `1.23 KB` (English). Zero is `0 B`.
- **Units** (owner, 2026-11-24): a setting with three choices: **like File Explorer** (binary values labelled `KB MB
  GB TB`, the default: the same numbers the user sees in Windows, 931 GB for a «1 TB» drive), binary with honest
  labels (`KiB MiB GiB TiB`), decimal (`KB MB GB TB`, ×1000).
- **Size cell**: the number right-aligned and the unit in its own 24 px slot, left-aligned, `ink-muted`, a space
  (`table-unit-gap`, 4 px) after the number; so numbers align on their last digit whatever the unit.
- **Counts**: grouped by the interface language (`13.817.523` / `13,817,523`); in the narrow side panel and the
  status bar, counts ≥ 100 000 are shortened to three figures (`13,8 M`, `4,1 M`) with the full value in the
  tooltip.
- **Percentages**: one decimal (`42,7%` / `42.7%`), `<0,1%` for a non-zero value under 0.05 %, `100%` without
  decimals.
- **Dates**: the OS short date and 24-hour time (`24/11/2026 18:05` on an Italian Windows); ISO
  (`2026-11-24 18:05`) if the OS format cannot be read. Folders show their own modification time.
- **Missing values**: `—` in `ink-faint` (a folder's allocated size before the scan finishes, a date the file
  system does not have).
- **Attributes**: Explorer's letters in `caption`, `ink-muted`: R (read-only), H (hidden), S (system), A
  (archive), C (compressed), E (encrypted), L (reparse point: links, junctions, OneDrive placeholders), P (sparse);
  each letter spelled out in the tooltip («H: hidden · S: system»). No attribute: an empty cell.
- **Shown, not counted** (owner, 2026-11-25, card «Albero ed Elenco file»): folder totals, the map, the
  percentages and sorting by size count only the space on this drive, once. A size that is shown but not counted
  is in `ink-faint`: an OneDrive online-only file (its declared size; Allocated 0), the second and later names of a
  hard link (the clusters count once, on the first name, as WizTree). A link or junction shows `—`: its target is
  counted where it is. A folder whose content is all online shows its online size in `ink-faint`; a folder that
  also holds local files shows the local size, with the rest in the tooltip («Another 12.6 GB online only, not
  counted»).
- Formatting lives in the interface crate (Rust), from the structured values the engine sends; the engine
  never builds a sentence.

### 4.2 Percent bar

In the `%` column: a 56 px bar (`bar-h` tall: 6 / 4) with the number on its right, right-aligned in a slot as wide
as «100.0%» in every row (`table-percent-slot`), so the bars line up whatever their number. Track `bar-track`, fill
`bar-fill` (neutral: the accent is not for data). The bar shows the share of the **parent** folder.

### 4.3 Sorting

Default: size, largest first. A click on a header sorts by that column (numbers and dates descending first,
text ascending first, read «sorted A to Z» / «sorted Z to A» by a screen reader, numbers and dates «sorted largest
first» / «sorted smallest first»), a second click reverses; Ctrl+Shift+1…9 does the same for the n-th visible column. The
table takes the first way and the words from the column's kind (`crates/dome-ui/ui/components/table/table.slint`). The
sorted header is `ink` with a 12 px arrow (`accent-text`): before the label in right-aligned (number) columns,
after it in left-aligned ones, so the label stays aligned with the values; the others `ink-muted`.

- **Ties** sort by name. **Missing values** (a link has no size, a file no file count) go last in both directions.
- **Name**: folders first, then natural order like File Explorer («file2» before «file10»), case ignored.
- **Size** and **%** sort by the counted size (§ 4.1): online-only files and second hard-link names go to the
  bottom of a size sort, which is what someone freeing space wants.
- **Folder** (File list) sorts by the whole path; **Modified** and **Created** newest first.
- Sorting is instant and keeps the selection and the cursor in view; the tree sorts every level the same way.
- Each table (Tree, File list) keeps its own sort, saved with its columns (§ 4.9).

### 4.4 The map (treemap)

Drawn by the CPU into a pixel buffer (`diskdome-treemap`), shown by an `Image`; the interface draws only
what changes on top (hover, selection, labels). Redrawn only on resize, zoom, rescan, theme, style
or option change. In the interface it is called **«Mappa» / «Map»**, a word anyone understands; «treemap» stays in
the code and the docs.

The map's header is the screen's, built from existing components: `house` and `corner-left-up` (ghost, small), the
`Breadcrumb`, then on the right the hovered item (swatch, name, size, %, category; the zoom root's summary when nothing
is hovered), the «Free space» `Checkbox` and an `ellipsis` menu with «Map style», «Names», «Shape» and «Colours»
(§ 4.5).

- **Layout**: squarified, files only. Rectangles under 2 px are merged into their folder's remainder, coloured
  with the folder's largest category.
- **Folder separation** (owner, 2026-11-24: «in Vignette the folders don't show»): **every style** leaves gaps in
  `bg` of 3, 2 and 1 px between the folders of the first three levels under the zoom root; deeper folders have no
  gap (it would turn into noise). A style only changes how a file's rectangle is painted.
- **Styles** (owner, 2026-11-24: «more options for the coloured squares, so I choose the best or we keep them
  all»): a setting «Map style», all drawn by the same renderer and compared on the canvas. Tiles, Outline and
  Folders were dropped by the owner the same day; Folders came back for large windows, at the owner's request.
  All ship as a setting (T4: every style redraws in under 2 ms). **Default: Folders** (owner: with colours by
  file type, Vignette does not say which folder a rectangle comes from).

| Style | How each file rectangle is drawn | Character |
| --- | --- | --- |
| **Vignette** (Vignetta) | radial gradient: the full category colour up to 35 % of the radius (centre at 50 % / 42 %), then darker toward the corners, 32 % toward black | depth without lightening the colours |
| **Diagonal light** (Luce diagonale) | linear gradient at 135°: 10 % toward white at the top left, the full colour at 45 %, 22 % toward black at the bottom right | soft relief, colours almost full |
| **Mosaic** (Mosaico) | flat colour with a 1 px inner border of the same colour 35 % toward black; no `bg` lines | every file visible, like stained glass |
| **Structure** (Struttura) | flat colour, a 1 px right / bottom edge 18 % toward black; gaps in `bg` between folders of 3, 2 and 1 px at the first three levels | folders readable without headers |
| **Flat** (Piatto) | flat colour, a 1 px `bg` line on the right and bottom edges | the densest, no effect |
| **Cushion** (Cuscino) | van Wijk & van de Wetering cushions: light from the top left, ambient 0.40, diffuse 0.60, height 0.75, 0.85 per level | the classic WinDirStat / WizTree depth; lightens colours toward the centre |
| **Relief** (Rilievo) | flat colour, a 1 px top-left edge 38 % toward white and a 1 px bottom-right edge 38 % toward black | «key» look, retro |
| **Folders** (Cartelle), default; a setting like the others at every window size (owner, 2026-11-24) | every folder down to 4 levels that is at least 96 × 60 gets a frame: an 18 px header with its name (`caption-strong`) and size (`caption`, `ink-muted`) on `bg` mixed 6 % toward `ink` (+2.5 % per level), its children 2 px inside; smaller folders are drawn flat with 1 px gaps. Names of files never cover a header. In a small map only the folders that fit get a header; the rest are drawn as in Vignette | SpaceSniffer-like: folders named everywhere. Dropped at 1280 × 800 (too many small frames); at 1920 × 1032 the Map view gets 34 headers and still 184 names (artboard «MappaCartelle») |

- **Options menu** (owner, 2026-11-25, decision 32): the `ellipsis` button at the right of the map header opens a `Popup`
  (`crates/dome-ui/ui/components/popup/popup.slint`; a `Menu` cannot hold segmented controls; `crates/ui/ui/screens/map-options.slint`)
  holding three `SegmentedControl` rows
  (`crates/dome-ui/ui/components/segmented-control/segmented-control.slint`), labelled with a section label: **Shape**
  Rectangles · Rings · Layers (§ 4.5, § 4.7), **Colours** File type · Age (§ 4.5; Age disabled with its reason when no
  file of the scan has a date), **Names** None · Few · Many · All;
  then one line «Style: Folders» with «Change in Settings». Rings and Layers have no style and no free space: the line
  says so and the «Free space» checkbox is disabled with that reason. Under a separator: «Save as image…» (the export
  dialog on «Map image», § 6.18) and «Copy as image» (to the clipboard at the size on screen, with a notice). The
  choices are kept per window, like the layout, in the settings. «Change in Settings» closes the popup and opens
  Settings › Appearance (§ 6.10). Until the export exists, «Save as image…» and «Copy as image» are disabled with the
  reason «Not available yet».
  With nothing hovered the header says how to go into an item («Double-click a rectangle to go into it»; an arc in the
  Rings, a bar in the Layers). In the Rings, the bands a map wider or taller than square leaves beside the disc list the
  zoom root's largest items (a swatch in the arc's colour, name and size, a `row` each), hit as their arc; a band
  narrower than `column-min` stays empty.
- **Names** (owner, 2026-11-24: «as many names as possible, even small ones»): option «Names» in the map
  header's menu: **None**, **Few**, **Many** (default), **All**. Placed greedily, never overlapping:
  first the folders whose files are drawn as one piece, then every file, largest rectangle first. A name needs
  room for at least four characters (plus the folder icon for a folder), else the rectangle gets none. Three
  tiers, top left of the rectangle, elided at the end, in `on-data` of the colour as drawn (for Vignette the
  colour 20 % toward black, for Cushion 10 % toward white):

  | Tier | Rectangle at least | Text | Padding | Names |
  | --- | --- | --- | --- | --- |
  | name + size | 72 × 30 | name `caption-strong`, size `caption` under it | 4 px | Few, Many, All |
  | name | 36 × 15 | `map-name` (11 / 13, 700) | 3 px | Many, All |
  | small name | 22 × 11 | `map-name-xs` (10 / 11, 700) | 2 px | All |

  At most 64 names (Few), 260 (Many), 700 (All). The sizes are logical pixels: on the map's physical pixels the
  placement multiplies them by the screen's scale (at 150 % a name and size needs 108 × 45). The free-space block,
  when shown, keeps its own label. Placement is computed in Rust on the layout (`diskdome-treemap`) whenever the
  layout changes; Slint draws the names over the image, so the treemap crate needs no text rendering (test 10, § 12).
  In the mockup the placement of 933 rectangles took 8–23 ms in JavaScript.
- **Hover**: a 1 px `ink` outline; the right side of the map header (`caption`) shows the category swatch,
  name, size, % of the zoom root, category and extension. No floating card: nothing covers the data. No tooltip on the
  treemap either (it has its header).
- **Selection**: a 2 px `ink` outline with a 1 px `bg` halo outside, readable on every category colour; the
  same items are selected in the table (§ 6.1).
- **Pointer** (as in File Explorer's icon views, which the map's users know): a click selects one item, Ctrl+click adds
  or removes one, Shift+click selects every item from the anchor (the last plain or Ctrl click) to the clicked one in
  the map's own order (largest first, folder by folder). A press on an item already selected with others keeps the
  selection until the release, so the press can start a drag of all of them (dragging out to Explorer waits for
  Slint's drag and drop, still experimental); a release without a drag keeps only that item.
  Ctrl+wheel zooms in on the rectangle under the pointer and out a level, one step per notch; the wheel alone is left
  to the page that holds the map.
- **Zoom**: double-click on a rectangle, or Enter, zooms to its folder; the header's breadcrumb shows the zoom
  root; Backspace or Alt+↑ goes up one level, the house button to the drive. Instant.
- **Highlight**: choosing an extension or category in the side panel, or an active search, dims every other
  rectangle and its name (blended toward `bg` by `Opacity.dimmed`, drawn by the app into the buffer); the rest keeps
  its colour.
- **Free space** (owner, 2026-11-24: «see the free space, or hide it with a tick»): a **«Free space» checkbox** in
  the map header, off by default, remembered. Only for drives (disabled on a folder tab). When on, at the drive's
  root the map is split into two blocks, squarified by size: all the used data in one, the free space in the
  other, so the data keeps its shape and the free space reads as one area. The free block is hatched (`surface`
  with a 1 px `line` stripe every 7 px at 135°, a 1 px `line` edge),
  labelled «Free space · 284 GB · 29.8 % of the drive» in `ink-muted`, hoverable, not selectable, not zoomable.
  Zoomed into a folder, free space is not shown. The value is the drive's free space (`GetDiskFreeSpaceExW`,
  total free bytes); with disk quotas the user's own free space goes in the tooltip. The tab bar's summary always
  says «670 GB used · 284 GB free».

### 4.5 More views from the same scan

Owner, 2026-11-24: «more views: we could go well beyond WizTree with the information we collect». A proposal,
drawn in the mockup (artboards «Panoramica» and «Viste»). **All of them ship in v1** (owner, 2026-11-24: «and as
many features as possible»).

Every view below uses **only what the scan already reads**: from the `$MFT`, for every file, size, allocated
size, last-modified date, attributes (hidden, system, compressed, sparse, reparse point) and link count; from
the USN journal, what changes while DiskDome is open. No extra pass over the disk, no file is read (a file the
journal says changed is opened for its attributes only), nothing is written. A view whose data is missing in a scan
mode (no-admin walk, a drive that is not NTFS) says so with an `EmptyState` and what to do; it never shows invented numbers.

| View | Where in the app | Data | Answers |
| --- | --- | --- | --- |
| **Overview** (Panoramica) | first section | totals, categories, folders, dates, system files | «what is going on with this drive», in one screen |
| **Rings** (Anelli) | map options menu › Shape: Rectangles / Rings / Layers (§ 4.4, § 4.7) | the folder tree | the same as the map, for people who do not read rectangles |
| **Colours: Age** (Colori: Età) | map options menu › Colours: File type / Age, with every shape | last-modified date | «what big things have I not touched in years?» |
| **Timeline** | section | last-modified date, saved scan summaries | «when did the space arrive?», «what changed since Tuesday?» |
| **Activity** (Attività) | section | USN journal | «what is growing right now?» |
| **Windows' space** (Spazio di Windows) | a card in Overview, system drive only | system files and folders | «what does Windows keep for itself, and where do I manage it?» |

WizTree has none of them; WinDirStat has none; DaisyDisk and Filelight have rings only.

#### Overview

The first section (Ctrl+1; open decision 16: the first view after scanning a drive). A grid of `Card`s on
`surface`, 12 px apart, each with a section label as its title and, on the right of the title, its key number in
`caption-strong`. It scrolls if the window is short; no card has a fixed height.

| Card | Shows | Acts |
| --- | --- | --- |
| **Headline** (no card) | one sentence: «C: is 70 % full: 670 GB used, 284 free. The biggest things are games (129 GB) and archives (104 GB). You can free up to 182 GB without touching personal files.», and the usage bar | — |
| **The map** (first card, 484 px wide) | a small map of the drive in the chosen style, names on the largest rectangles, one caption line on how to read it | a click, or «Open the map», opens Explore › Map |
| **File types** | one stacked bar of the twelve categories (category colours, 1 px `bg` gaps), the legend with size and % | a click on a category highlights it in the map (§ 4.4) and switches to the map view |
| **Where the space goes** | the six folders where the space really is: a folder is listed only when none of its sub-folders holds more than 35 % of it, and never together with its ancestor or descendant (so «Registrazioni OBS», not «C:\Users») | a click selects the folder in the tree |
| **You can free** (Puoi liberare), beside the map, with the screen's primary button «Free up space…» → Clean-up | the same groups as the Clean-up view (§ 6.8): rebuildable folders, temporary files (`%TEMP%`), Downloads not modified for over a year, then the Recycle Bin, the hibernation file and Windows Update (Windows' tools); total «up to 186 GB», the same as Clean-up's header («up to»: they are suggestions) | buttons only navigate («Open Clean-up», «Show») or open Windows' own tool (external-link icon). **Nothing is deleted from this card**: deleting stays in the views and goes through § 6.4 |
| **Modified in the last 7 days** (moved to Timeline by the new-user walk-through) | bytes of the files whose last modification falls on each of the last seven days, one bar per day | a click filters the tree by that day |
| **Largest files** | the five largest files, name, folder (elided in the middle), size | «All» opens Explore › File list |
| **Since the last scan** (no card: one line under the headline, from the second scan of the drive) | «Since yesterday: +3.2 GB. Mostly docker_data.vhdx (+2.4 GB) and Temp (+0.6 GB).» | «See what changed» opens Timeline › What changed |
| **Windows' space** (last row, system drive only) | the rows of § 4.5 «Windows' space», total and share of the drive | each button opens Windows' own tool |

«Modified in the last 7 days» is not growth: a single scan has no earlier state. Real growth is the Activity
view's, when live updates are on.

#### Rings (map shape)

The same hierarchy as the map, drawn as a sunburst: the zoom root in the centre (name `title`, size `caption`
`ink-muted`), then one ring per folder level, four rings; the angle is the size. A folder's ring takes its
dominant category, its depth shown by lightness: level 1 `darker`, 2 base, 3 `lighter`, 4 `lighter` 18 % toward
white. 1 px `surface` lines between arcs; arcs under 0.35° are not drawn (they are inside their parent's span).
Names on level-1 arcs of at least 16° and level-2 arcs of at least 14°, `map-name`, `on-data`. Hover, selection,
double-click to zoom and Backspace work as on the map. Drawn by the CPU renderer like the map (a second layout in
`diskdome-treemap`).

#### Colours: Age

The map's rectangles coloured by the file's **last-modified** date with the age ramp (`docs/slint.md` › Colour) instead of the
category. Last-access dates are not used (Windows updates them lazily or not at all); creation dates are not used
(a copy resets them). The side panel's «Categories» list becomes the six age buckets with their totals; hover and
selection as usual. Works with every map style and with Rings. A file with no date has no age: it is drawn in Other's grey
and is in no bucket, so no age's highlight keeps it. On a scan with no date at all the options show «File type», and «Age»
stays chosen for the next scan with dates.

#### Timeline

A section (Ctrl+4). Order (owner, 2026-11-25, decision 32): first what changes between scans, then what the file dates say —
What changed and History and forecast (§ 4.7; from the second scan), Modified in the last 7 days, When the space
arrived, Calendar. Before the second scan the first two are replaced by one card at the bottom, «From the next
scan», saying what they will show and that DiskDome keeps a summary of every scan (a few MB, no file contents).
The blocks from the file dates:

- **When the space arrived**: a bar chart of GB by month of last modification, the last 24 months plus one bar
  «earlier», coloured with the age ramp. Values in the tooltip; a click on a bar filters the tree and the map to
  that month (a filter chip, § 6.6), the «earlier» bar to what is older than the 24 months.
- **Modified in the last 7 days** beside it, a bar per day in `chart-space`; a click filters to that day.
- **Calendar**: the last 53 weeks, a column per week, Monday at the top; a day with nothing in `bar-track`, the others
  in four steps, each a quarter of the days with something (so one huge day does not leave the rest in the faintest
  step); a click filters to that day. Each card's key number is its bytes; a click adds its chip to the filters in
  force.
- **Sizes and lost space** (moved to Statistics, § 4.6): the files in six size buckets (under 4 KB, 4–64 KB, 64 KB–1 MB, 1–100 MB, 100 MB–1 GB,
  over 1 GB), each with two bars side by side: how many files and how much space (the small files are millions
  but weigh little). Under them three `StatTile`s: **lost to rounding** (allocated minus size, every file takes at
  least one cluster), **saved by NTFS compression** (size minus allocated, for compressed files), **hard links**
  (as WizTree, every link shows the file's size and its clusters are counted once, on the first name,
  `docs/decisions.md`; the tile says how much more a tool that counted every link's clusters would show).

#### Activity

A section (Ctrl+6), live: what changed on the open drives while DiskDome is open, from the USN journal. One row per
folder (open decision 17: the level at which changes are added up): folder, a sparkline of the last 10 minutes,
added (`+`) and removed (`−`) bytes, the time of the last change. The header repeats the live dot and the
totals («+530 MB and −1.20 GB in the last 10 minutes»). No animation: rows update in place at most once a
second. With live updates paused (status bar, § 2.2) the view is an `EmptyState` saying why and what to do.

#### Windows' space

What Windows keeps for itself, explained: the page file, the hibernation file, restore points
(`System Volume Information`), updates and components (`WinSxS`, `SoftwareDistribution`, `Installer`: partly hard
links, so the real space is smaller, and the card says so) and the Recycle Bin. Each row: `shield-alert` icon in
`warning`, what it is in one line, the size, and a button that **opens Windows' own tool** (performance options,
power options, system protection, Disk Cleanup, the Recycle Bin), with an external-link icon.

DiskDome never deletes, moves or changes these (rule 3: system files are protected) and never elevates to open a
tool (rule 4); a tool that needs administrator rights shows its own prompt. The commands live in
`crates/platform`. In no-admin mode `System Volume Information` cannot be read: its row says «Not readable
without the scanner» and points to the scan mode setting.

#### New pieces these views need

Built in the Kit window first (`docs/slint.md` › The Kit), from tokens only, drawn with Slint `Rectangle`s and `Path`s; no chart
library:

- `StackedBar` (the File types bar), `BarChart` (vertical bars with a click filter, a baseline and a value
  tooltip), `Sparkline` (1.5 px line, no axes), `StatTile` (a number at `title` and a `caption` under it on `bg`).
- The `Card` (`crates/dome-ui/ui/components/card/card.slint`) with an optional right-hand header slot.
- Tokens: the age ramp (`docs/slint.md` › Colour) and the two map name steps (`docs/slint.md` › Typography).

### 4.6 Statistics

A section (Ctrl+5) of cards in three columns, every row `label · detail · value` at row height, the value
right-aligned in tabular figures, the detail in `caption` `ink-faint`. **A row is a link**: Enter or a double-click
(a click chooses the row) opens Explore › File list with that row as a filter chip (hidden files, a size band, an owner
bar), or the tree with its folder or file selected; a row whose list would not be exactly what it counts opens nothing
(`docs/decisions.md`, 2026-12-29). «Copy the numbers» puts them all on the clipboard as text. Mockup:
artboard «Statistiche».

| Card | Rows | From |
| --- | --- | --- |
| Content | files, folders, mean and median file size, empty files, empty folders, the folder with most files, distinct extensions, files without extension | the model |
| Sizes | the Concentration curve (§ 4.7) above six size bands, each with a bar of bytes (`chart-space`) and the file count; header «4 % of the files hold 78 % of the space» | size |
| Space on disk | size of the files, space really allocated, lost to rounding, saved by NTFS compression, sparse files (allocated of declared), hard links (clusters counted once), OneDrive online-only (no space here) | allocated size, attributes, reparse tag |
| Attributes | hidden, system (`shield-alert`, `warning`), compressed, encrypted (EFS), read-only, temporary: size and count | attributes |
| Links | symbolic links, junctions, app aliases, OneDrive placeholders, alternate data streams. «DiskDome does not follow them: nothing counted twice» | reparse points, named `$DATA` |
| Owners | ranked bars of bytes per owner (the user, SYSTEM, TrustedInstaller, Administrators, others) | security descriptor (`$Secure`) |
| Names and paths | longest path, files over 260 characters (`triangle-alert`: File Explorer may fail on them), deepest folder, names in non-Latin scripts, most common name | names |
| From the internet | files downloaded (Windows' «mark of the web»), those older than a year, the main source | the `Zone.Identifier` stream, resident in the MFT record |
| NTFS | cluster size, MFT size and records in use, USN journal size and the days it covers, files in more than 16 fragments («matters only on hard disks») | volume data, data runs |

### 4.7 Charts

Seven charts on the same data (artboard «Grafici»), each placed where it answers a question:

| Chart | Form | Reads |
| --- | --- | --- |
| **Concentration** | cumulative curve, log x (share of files, largest first) vs share of space; the key point as a dot with its value on hover, the sentence in the card header | how few files hold the space |
| **Calendar** | 53 × 7 heatmap of GB modified per day, five steps of `chart-space` from `bar-track` | the days the space arrived |
| **Big and old** | scatter of the largest folders, log x (days since the newest file) × log y (size); the quadrant «over a year, over 10 GB» on `hover`, its dots in `ink`, the rest `bar-fill` | space you probably no longer need |
| **Layers** | icicle: the zoom root as a 22 px bar, then one row per folder level, width = size, the Rings colours | the hierarchy with readable names |
| **History and forecast** | line of the used space at every scan, the capacity as a hairline, the trend of the last 10 weeks as a lighter line | «when will the drive be full?» (a projection, said so) |
| **What changed** | diverging bars per folder against a scan the user picks (by default the previous one): grown right (`delta-up`), shrunk left (`delta-down`), net total in the header | what grew since Tuesday |
| **All drives** | one row per drive on one shared axis: the five largest categories plus Other, free space hatched; a drive not scanned shows used (`bar-fill`) and free only, from Windows | every drive at once |

**Where every chart lives, when it appears, what stands in for it** (owner, 2026-11-25, decision 32; artboard
«GraficiSchermate»; in the «Main» artboard the map options menu and the Tweak «storico» show both states):

| Chart | Where | Appears | Before, or without the data | Click |
| --- | --- | --- | --- | --- |
| All drives | Start, in place of the drive cards (artboard «StartDopo») | once at least one drive has been scanned | the first time, the drive cards with used and free from Windows (§ 6.16) | opens the drive's Overview |
| Since the last scan (line) | Overview, under the headline | from the second scan of the drive | not shown | Timeline › What changed |
| Small map | Overview, first card | after every scan | — | Explore › Map |
| File types | Overview; Explore's side panel | after every scan | — | highlights the category in the map |
| Windows' space | Overview, last row | system drive only | not shown on other drives | opens Windows' own tool |
| Map: Rectangles | Explore › Map, the default shape | always | — | selects; double-click enters |
| Rings, Layers | Explore › Map › options › Shape | by choice | — | Rings: enters the folder; Layers: selects, double-click enters |
| Colours: Age | Explore › Map › options › Colours, with every shape; the side panel becomes «File ages» with the six buckets | by choice | without dates (rare), the option is disabled with the reason | highlights that age |
| Big and old | Clean-up, right column «To review» (§ 6.8) | at least one folder of 10 GB untouched for over a year | the column says «Nothing big untouched for over a year» | «Show» in Explore; nothing is selected or deleted here |
| What changed | Timeline, first card, with «compared with…» (§ 4.8, comparing with a saved scan) | from the second scan of the same drive or folder | the card «From the next scan» at the bottom | the folder in Explore |
| History and forecast | Timeline, beside it | history from the second scan; forecast with at least 4 weeks of scans and a steady trend | the same card; then «Not enough scans for a forecast yet» | a point: compare with that scan |
| Modified in the last 7 days, When the space arrived, Calendar | Timeline | always (file dates) | — | that day or month in Explore |
| Concentration | Statistics › Sizes, above the bands | at least 1,000 files | the six bands only | the largest files in Explore |
| Owners | Statistics › Owners | scans from the drive's index (NTFS) | «Not available folder by folder» | filter by owner |
| Live (sparklines) | Activity | NTFS drive, live updates on | «Here you see what changes while DiskDome is open. Nothing yet.»; paused: why and how to resume | the folder in Explore |

A chart without its data is never drawn empty: its place says what it will show and from when. No chart deletes
anything; every bar, point or cell opens Explore with the filter set.

Rules for every chart (the `dataviz` method, with DiskDome's tokens): one y-axis, never two; marks thin, a 1–2 px
`surface` gap between touching marks, 2 px lines, dots ≥ 8 px with a 2 px `surface` ring; hairline solid grid in
`line`; text always in `ink` / `ink-muted`, never in a series colour; a legend for two series or more; every mark
has its value on hover and its row in a table view; every bar, cell or dot is clickable and becomes a filter in
Explore. Bytes are `chart-space`, counts `bar-fill`, growth and shrinkage `delta-up` / `delta-down`; status
colours are never series. Drawn with Slint `Path` and `Rectangle` (the heatmap and the scatter by the CPU
renderer if they pass a few thousand marks).

| Token | Contrast (dark / light) | Use |
| --- | --- | --- |
| `chart-space` | 7.5 / 3.7 | bytes in every chart (lines, bars, heatmap steps) |
| `delta-up` | 7.5 / 3.7 | grown (diverging bars) |
| `delta-down` | 6.9 / 3.5 | shrunk (diverging bars) |
| counts | = `bar-fill` | file counts, context dots |

### 4.8 Features beyond WizTree

Twenty proposals (artboard «Funzioni»). The owner chose the four groups marked v1 below on 2026-11-24, plus the
File Explorer menu entry and the command line (§ 6.16); the rest stays «after v1» until chosen. `docs/features.md`
changes only then.

| Group | Feature | Data | Proposal |
| --- | --- | --- | --- |
| Understand | Compare scans: what changed since a past scan | saved scan summaries | v1 |
| | History and forecast | saved summaries | v1 |
| | Written filters: `ext:mp4 size:>1GB modified:<2024 attr:hidden owner:stefa path:Downloads`, saved filters | MFT | v1 |
| | OneDrive and online-only files: declared vs local space | MFT | v1 |
| Discover | Links and junctions: where they point, never counted twice | MFT | v1 |
| | Space per owner | MFT (`$Secure`) | v1 |
| | Downloaded from the internet, and from where | MFT (`Zone.Identifier`) | v1 |
| | Duplicates: a group of Clean-up (§ 6.8); candidates by size from the MFT; content compared only on request, in the background, with the user's rights; the last copy can never be ticked | MFT + reading files | v1 |
| Act | Guided clean-up: rebuildable folders, Temp, old Downloads in one list, always to the Recycle Bin | MFT | v1 |
| | Move to another drive, with progress; across drives it is a copy plus a delete, and says so | file actions | v1 |
| | Compress with NTFS (LZX) for games and programs, reversible | file actions | after v1 |
| | Free up OneDrive space (make files online-only) | OneDrive | after v1 |
| Watch | Live activity (the Activity section) | USN journal | v1 (owner, 2026-11-24) |
| | Alerts: a drive under 10 % free, a folder growing over 5 GB a day (Windows notification) | USN journal | after v1 |
| | Scheduled scan through the service, summary only | service | after v1 |
| Convenience | Export: CSV, JSON, a self-contained HTML report, the map as PNG | the model | v1 |
| | Command palette (Ctrl+K) | — | v1 |
| | Shortcuts list (Ctrl+\) | — | v1 |
| | Bookmarks: favourite folders as fixed tabs | — | after v1 |
| | Compare two folders side by side | MFT | after v1 |

**Saved scan summaries** (what Compare, History and the instant view at the next launch use): after every scan
of a whole drive read to its end DiskDome writes the folders down to 6 levels that hold at least 0.01 % of the drive,
each with its MFT file reference (record and sequence, so a moved or renamed folder is still the same folder; a
folder walk has none and matches by path), the totals per extension and category,
and the drive's used and free space; 1–3 MB per scan, in `%LOCALAPPDATA%\DiskDome\scans\<volume serial>\`, never a
file's content. Kept: the last 30 and one per month (owner, 2026-11-24).

**Comparing with a saved scan** (owner, 2026-11-25, card «Analisi salvate e confronto»; working in «Main» › Timeline):

- **«compared with…»** in What changed's header: the net change («+3.5 GB»), «compared with» and a ghost button with
  the scan's date («17 Nov, 21:14» with `chevron-down`). Its menu lists the saved scans of the same drive or folder,
  newest first, in two groups, «Last scans» and «One a month»: date and time, then «the scan before · 7 days ago · 666
  GB used»; the chosen one has `check`. The default is the scan before. At the bottom «Manage saved scans…» opens
  Settings › Saved summaries with this drive open.
- Under the header one line: «From 17 Nov, 21:14 (7 days ago) to today: 666 → 670 GB used. Folders are recognised by
  their number in the MFT, even if you moved or renamed them.»
- **Rows**: the folders that changed most, grown right and shrunk left of the axis, each with its parent path in
  `ink-faint` and the value; «Other folders» takes the rest so the rows add up to the net change. A click on a row
  opens it in Explore. A **moved** folder is one line, not a minus and a plus: «ISO moved: Downloads → Documents ·
  5.40 GB, counts neither more nor less» (`folder-input`); renamed folders keep their new name. Folder walks have no
  MFT numbers: they match by path, and the line says «matched by path: a moved folder shows as shrunk here and grown
  there».
- **History**: every point of History and forecast is a target («17 Nov: 666 GB · click: compare with this scan»);
  the compared one has an `accent` ring, and the caption says which.
- **Saved summaries** in Settings (§ 6.10): each drive's row opens to its scans, one per row (date, «the scan of
  now», «among the last 30» or «one a month», used space) with «Delete» on each but the current one; the notice has
  «Undo». Deleting the compared scan moves the comparison to the scan before it; with no scan left the Timeline shows
  «From the next scan».

In the app (`crates/ui/src/timeline_changes.rs`, `crates/ui/ui/screens/changes-api.slint`, the cards in
`timeline.slint`, the Overview's line in `since-last-scan.slint`; Settings in `crates/ui/src/saved_summaries.rs` and
`settings-summaries.slint`): the drive as it is now (a summary of its tree, counted on a worker as the Timeline's dates)
is compared with a saved summary; the drive's newest summary is the scan of now, left out of «compared with…», once its
root folder's totals are the tree's or the tree has been edited since (the summary is written after the window has the
tree). A row is a folder none of whose folders holds more than 35 % of its change the same way, never one inside
another, at most 8, then the moved folders, then «Other folders». The forecast needs a steady trend: a least-squares
line over the summaries of the last 10 weeks, at least 4 of them over at least 4 weeks, R² ≥ 0.8; it runs as far ahead
as it looks back, or to the day the drive is full. A summary deleted is hidden at once and deleted for good when its
notice closes without «Undo», or when the app exits; inside Settings the notice waits for the dialog to close, and
summaries deleted one after the other wait together under one notice that counts them, whose «Undo» brings them all
back. A drive's
«Delete…» deletes every summary of it for good, after asking. Folders and network paths leave no summary, so their
Timeline shows neither these cards nor «From the next scan». Not done, waiting for Dome UI: «compared with…» sits under
the card's header (the `Card` has no slot for a control there) and has no trailing `chevron-down` (`MenuButton` has no
`icon-end`); a moved folder's row has no `folder-input` icon (`DivergingBars` has no icon per row). A summary that
cannot be read is left out, said in the log only (§ 6.14 `SummaryCorrupt`).

**Memory.** Performance is the product, so every per-entry field is paid for 14 million entries. Done on
2026-11-24 (card 4.T13, `docs/architecture.md`): size on disk as `u32` clusters (`alloc`), last modified as `u32`
Unix seconds (`mtime`, equal to what File Explorer shows), attributes `u16` (`attrs`), the security descriptor's
number `u16` (`security`, the owner resolved from it later), link and fragment flags in the existing `flags` byte.
The model stays at 61.5 bytes per entry; peak 0.89 GB on 14.3 million generated records, 0.39 GB on the owner's C:.
Rare data (link targets, alternate streams, download sources, very fragmented files) goes in side tables sorted by
entry index, never a hash map.

### 4.9 Tree and File list

The heart of the app: Tree, File list and Clean-up are the same component with different columns
(`crates/dome-ui/ui/components/table/table.slint`). Columns, sorting, resizing, reordering and the special entries:
owner, 2026-11-25 (card «Albero ed Elenco file»; artboard «Tabella», and working in «Main»).

| Column | Tree | File list | Width (normal density) | Shows |
| --- | --- | --- | --- | --- |
| Name | always, first | always, first | Tree: the rest, ≥ 200 · File list: 300 | `text` |
| Size | yes | yes | 100 | `size` (§ 4.1); `ink-faint` when not counted |
| % of the folder | yes | — | 120 | `percent` (§ 4.2) |
| Allocated («Spazio occupato») | yes | yes | 112 | the clusters really used: less when compressed or sparse, 0 when online only |
| Files | yes | — | 80 | files inside, at every level |
| Modified | yes | yes | 128 | `date` |
| Folder | — | yes | the rest, ≥ 160 | `path`, the containing folder, middle-elided, whole in the tooltip |
| Folders | hidden | — | 72 | folders inside |
| Type | — | hidden | 72 | the extension |
| Created | hidden | hidden | 128 | `date`; needs the created time in the model (`u32`, 4 bytes per entry, measured with `./scripts/proof.ps1`) |
| Attributes | hidden | hidden | 76 | `flags` (§ 4.1) |
| Owner | hidden | hidden | 120 | the account name («stefa»); the full one («DELLDOMENGHINI\stefa») in the tooltip |

The defaults are the owner's of 2026-11-24 (Tree: Name, Size, %, Allocated, Files, Modified). Widths include the
cell padding; a column's header label fits its default width with the sort arrow. The File list holds every file
of the tab, largest first, narrowed by search and filters; its menu adds «Show in the tree».

Each column has a minimum: its kind's (numbers 72, dates 88, text 72) unless the column declares its own (counts 48,
Folder 160, Name 200 in the Tree, 160 in the File list); the widest text column (Name in the Tree, Folder in the File
list, Name if Folder is hidden) takes the space left. The Columns… menu is titled «Tree columns» / «File list
columns». Saved per table (Tree, File list), for every tab: visible columns, order, widths, sort.

Row states and special entries, as the tables show them:

| State | Look |
| --- | --- |
| pending (delete / move running) | `pending` opacity; a 16 px progress ring (2 px, `accent` on `line-strong`) instead of the icon, its arc as long as the progress and turning once every `spin` (1 s; still from the top with reduced motion); not selectable until the file system confirms; the tooltip says the action and its percentage |
| protected (system item) | `shield-alert` badge «system» in `warning` after the name; nothing else changes until an action touches it |
| rebuildable (`node_modules`, `target`, caches) | `recycle` badge «rebuildable» in `ink-muted` |
| filtered-out ancestor (search) | name in `ink-faint`, kept to show the path to a match |

| Entry | Icon | After the name | Size · Allocated | Behaviour |
| --- | --- | --- | --- | --- |
| Junction, folder symbolic link | `folder-symlink`, `ink-muted` | «→ C:\Users» in `ink-faint`, shrinks first | `—` · `—` | no chevron; never followed (nothing counted twice); Enter, double-click or «Go to the target» (§ 6.3) selects the target, opening its drive's tab if needed |
| File symbolic link | `file-symlink` | «→ target» | `—` · `—` | as above |
| OneDrive online-only file | `cloud`, `ink-muted` | — | declared size and 0, both `ink-faint` | not counted (§ 4.1); tooltip «Online only: 7.82 GB on OneDrive, nothing on this drive» |
| Folder with online-only content | `folder` | a 12 px `cloud` in `ink-faint` | the local size | tooltip «Another 12.6 GB online only, not counted»; only on the folder that holds them |
| Hard link, second name | the file's icon | `link-2` badge «hard link» | size in `ink-faint` | counted once, on the first name; tooltip names the first |
| Compressed (NTFS) | normal | — | Allocated smaller | letter C; Allocated tooltip «Compressed by NTFS: saves 1.70 GB» |
| Sparse | normal | — | Allocated smaller | letter P; tooltip «Sparse file: declares 48.5 GB, uses 29.2» |
| Unreadable folder (no-admin mode, network) | `folder-lock` | `warning` badge «unreadable» | `—` · `—` | no chevron; tooltip «Access denied: we don't know how much it holds. Scan as administrator to read it»; the status bar: «2 folders unreadable: the totals leave them out · Scan as administrator» |

## 5. Components

Every component is one `.slint` file in its folder of `crates/dome-ui/ui/components/` (one folder per component, or
per family sharing parts), exported through `index.slint`, the only file of the `@dome-ui` library an app can import.
Variants and sizes are enums, declared in the component's file. Each one appears in the Kit window in every variant ×
state × theme × density before a screen uses it. Screens never restyle a component: a missing look is a new
variant, decided with the owner. A component's behaviour is held by its tests and the header comment of its file
(its interface and what it does not do yet), not by this document; the map of components is
`crates/dome-ui/README.md`.

DiskDome's own components, the ones that know a drive, a scan or a view (`DrivePicker`, `DriveCard`, `DriveTabs`,
`ViewSwitch`, `ActionProgress`, the map's header, § 4.4), live in the app, `crates/ui/ui/components/`, built from Dome
UI's generic components (`docs/slint.md` › Names); the `Treemap` itself, the view of a pixel buffer, is Dome UI's.

States, with the same meaning everywhere:

| State | Look |
| --- | --- |
| rest | as specified per component |
| hover | a control with no fill at rest (a ghost button, a toggle that is off, a tab, a segment, a menu item, an empty check box, a sortable column header): `state-hover`, laid over its ground (`StateLook`, `crates/dome-ui/ui/primitives/state-look.slint`); a filled one: its next fill (`control-hover`, `accent-hover`); a text or search field: its edge `line-strong`, the fill unchanged; a table row: `hover`; `fast` |
| pressed | `state-press`, `control-pressed` or `accent-pressed`, by the same rule; no scaling (desktop, dense) |
| focused (keyboard) | focus ring in `focus`, the neutral `ink` (`docs/slint.md` › Borders and focus); a focused field's edge is `accent-text` |
| disabled | `disabled` opacity on the whole control, no hover, reason in the tooltip |
| checked / active / selected | `accent-soft` fill or `accent-text`, per component |
| busy | the control keeps its size; its icon becomes a 2 px progress arc in its text colour |

## 6. Patterns

### 6.1 Selection

Owner, 2026-11-25 (card «Selezione multipla»; artboard «Selezione», and working in «Main»).

- **One selection shared by every view**: selecting in the tree selects in the map and in the file list (when the
  item is there), and the reverse. Each tab (drive or folder) keeps its own; Back restores it.
- **Table** (Tree, File list): click selects one; Ctrl+click adds or removes; Shift+click selects from the anchor
  (the last plain or Ctrl click) to here; Shift+arrows extend; Ctrl+arrows move the cursor without selecting and
  Ctrl+Space toggles the cursor's row (Windows' rule; the cursor is not the selection); Ctrl+A selects the items of
  the cursor's level; Esc clears.
- **Map**: click selects one; Ctrl+click adds or removes; **no area selection** (owner: dragging stays free to drag
  files to File Explorer). Every selected rectangle has its own outline (§ 4.4).
- **Right-click** on a selected item opens the menu for the whole selection; on another item it selects that one.
- **Nested items are counted once** (owner): with a folder and something inside it both selected, the inner item
  keeps a lighter highlight (`accent-soft` at 45 %, name in `ink-muted`) and the tooltip «Already included in
  «Users»: counted once»; totals and actions take the folder only.
- **Explore bar with several items** (§ 2.1): no swatch, «2 items · 349 GB», then a `Badge` «1 already included»
  when nested items exist, a `warning` badge with `shield-alert` «1 system item» when some are system items, and
  a ghost `x` «Clear selection (Esc)»; the actions stay the same and apply to all.
- **Menu with several items** (§ 6.3): a header line «2 items · 349 GB»; the verbs that need one item (Open
  terminal here, Zoom here in the map, Rename) are disabled with the reason «one item at a time» on the right;
  «Copy full path» copies one path per line; «Show in File Explorer» opens one window per folder.
- **System items** stay in the selection but every deletion leaves them out until included (§ 6.4).
- **After an action**: what succeeded leaves the selection; what failed stays selected and the report says why.
- **Filters and search that hide selected items** (owner, 2026-11-25: «nothing hidden, nothing the user does not
  understand»): the items **stay selected** and are shown apart, never silently dropped. The Explore bar adds a
  `neutral` badge with a `filter` icon after the name, «+1 hidden by the filters» (or «by the search»); its tooltip
  names them with their sizes and says «Actions leave it out; when deleting you can include it». The badge opens a
  menu: «Remove from the selection», «Clear the filters» (or «Clear the search»). A notice says it once, when it
  happens: «"docker_data.vhdx" is selected but hidden by the filters: it stays selected and actions leave it out».
  The status bar adds «1 hidden, left out of actions»; the map keeps its outline on the (dimmed) rectangle. Every
  action takes only what is visible; deleting asks (§ 6.4). With only hidden items selected, the bar says «Nothing
  visible» with the badge. Clearing the filters brings them back into view, still selected.
- **Status bar and Narrator**: «2 selected · 349 GB · 1 already included, counted once»; Narrator reads «2 items
  selected, 349 GB, plus 1 already included».

### 6.2 Keyboard

| Keys | Action |
| --- | --- |
| ↑ ↓ PgUp PgDn Home End | move in the table |
| → / ← | expand / collapse, or go to the first child / the parent |
| Num * | expand the whole subtree |
| Enter | open the file; zoom the treemap to a folder when the treemap has the focus |
| F2 | rename (inline) |
| Canc / Del | move to the Recycle Bin (confirmation) |
| Maiusc+Canc / Shift+Del | delete permanently (confirmation) |
| Ctrl+C | copy the files (as Explorer) |
| Ctrl+Maiusc+C / Ctrl+Shift+C | copy full path (Windows 11's «Copy as path») |
| Ctrl+X, Ctrl+V | move (cut, then paste into the selected folder) |
| Ctrl+Maiusc+M / Ctrl+Shift+M | Move to… (§ 6.5) |
| Ctrl+Z | undo the last file action of the drive shown (§ 6.5), up to 10 in the session |
| Ctrl+A | select the items of the cursor's level (§ 6.1) |
| Ctrl+Maiusc+1 … 9 / Ctrl+Shift+1 … 9 | sort the table by its n-th visible column; again reverses (§ 4.3) |
| Tab (from the rows) | the table's header: ← → columns, Enter sorts, Ctrl+← → moves, Shift+← → resizes, Shift+F10 «Columns…» (`crates/dome-ui/ui/components/table/table.slint`) |
| Esc | clear the selection; cancel a cut; close a menu or a dialog |
| Alt+Invio / Alt+Enter | Windows Properties |
| Ctrl+E | show in Explorer |
| Ctrl+Maiusc+E / Ctrl+Shift+E | Export… (§ 6.18) |
| Ctrl+F | search |
| F5 / Ctrl+F5 | rescan the folder / the drive |
| Ctrl+1 … 6 | sections: Overview, Explore, Clean-up, Timeline, Statistics, Activity (§ 6.11) |
| Ctrl+Alt+1 / 2 / 3 | Explore's layout: Table / Both / Map |
| Ctrl+Alt+T / L | Explore's table: Tree / File list |
| Alt+← / Alt+→ | back / forward (section, filter, selection, zoom) |
| Ctrl+K | command palette (§ 6.19) |
| Ctrl+\ | keyboard shortcuts (§ 6.19) |
| F1 | Help, in the browser (§ 6.19) |
| Ctrl+O | scan a folder |
| Ctrl+Shift+F | the Filters panel (§ 6.6) |
| Ctrl+Tab, Ctrl+Shift+Tab | next / previous drive tab |
| Ctrl+T, Ctrl+W, Ctrl+Shift+T | «+» menu, close a folder tab, reopen the last closed one |
| Ctrl+Shift+PgUp / PgDn | move the current drive tab one place left / right (Edge, Windows Terminal) |
| Backspace, Alt+↑ | treemap: up one level |
| Ctrl+Alt+P | show or hide the side panel |
| Ctrl+, | settings |
| Menu key, Maiusc+F10 | context menu |
| F6 | with a notice shown, move the focus to its first button; F6 again or Esc there gives it back (Esc also closes it). With none, move the focus between toolbar, table, side panel, treemap |

Shortcuts are declared with Slint's `KeyBinding` (1.16) and shown in menus with the menu item's `shortcut`. They use
keys that need no Shift on the Italian keyboard (owner, 2026-11-25): «/», «?» and «=» are Shift+7, Shift+' and
Shift+0 there, so the shortcuts list is Ctrl+\ (the key left of 1), not Ctrl+/. A binding matches the character,
not the key's position, so Ctrl+\ works on other layouts too (above Enter on a US keyboard).

Ctrl+Shift+T reopens the last 10 tabs closed, the last first, each the current tab: a folder or a network path is walked
again; a drive back from the «+» menu is scanned again if it had a scan. A tab scanned again shows, once read to its end,
the section it closed on. With no tab closed it is disabled, «No tab to reopen».

### 6.3 Context menu (tree, file list, map, lists)

In Explorer's order, the verbs Windows uses (Italian on an Italian Windows):

1. **Open** (Enter) · Open in a new tab (§ 6.16; a file's folder for a file) · Show in Explorer (Ctrl+E) · Open
   terminal here · Windows Properties (Alt+Enter); for a link or a junction, **Go to the target** (Enter) comes first
   (§ 4.9)
2. Copy (Ctrl+C) · Copy full path (Ctrl+Shift+C) · Copy name · Copy parent folder · Copy the selection as a list ·
   Export the selection… (§ 6.18)
3. Rescan this folder (F5) · Zoom here in the map · Show in the tree · Filter: this extension, this folder
4. Rename (F2) · Move to… (Ctrl+Shift+M) · Cut · Paste
5. Move to the Recycle Bin (Del) · **Delete permanently** (Shift+Del, `danger`)

For several items, the verbs that need one item (Rename, Open terminal) are disabled with their reason.

The copy verbs with several items (owner, 2026-11-25): «Copy full path», «Copy name» and «Copy parent folder» put
one line per item (each parent once). «Copy the selection as a list» puts a tab-separated table with a header row —
Name, Folder, Size (as shown, in the units setting), Bytes (exact), Allocated, Modified (ISO 8601 date and time) —
one row per item in the order on screen, nested items counted once, so it pastes into Excel or a document; the
notice says «12 rows copied». Paths over 260 characters are copied whole.

### 6.4 Deleting (rule 3)

Nothing is deleted without a confirmation; the Recycle Bin is the default; system items ask twice. Every
confirmation is a `Dialog` (`crates/dome-ui/ui/components/dialog/dialog.slint`); a disabled primary says its reason in
its tooltip.

1. **Move to the Recycle Bin** (Del): dialog `normal`. Title «Move 3 items to the Recycle Bin?». Body: up to 5
   rows (icon, name, size; «and 12 more»), the total «4.2 GB». If some items are too large for the Recycle Bin,
   Windows would delete them permanently: a `warning` InfoBar inside the dialog says so and lists them. They are
   left out (owner, 2026-11-25): the primary button acts on the others and says so («Move the other 2 to the
   Recycle Bin»), and the InfoBar's ghost button «Delete these permanently…» opens the permanent-delete
   confirmation (point 2) for them alone, with «Cancel» as the default.
   Buttons: «Move to Recycle Bin» (`primary`, default), «Cancel».
2. **Delete permanently** (Shift+Del): title «Delete 3 items permanently?», body as above plus «You won't be able
   to recover them.» Buttons: «Delete permanently» (`danger`), «Cancel» (default: Enter does not delete).
3. **System items in the selection** (`Windows`, `Program Files`, `pagefile.sys`, `hiberfil.sys`, `System Volume
   Information`, the NTFS metafiles…): the first dialog shows a `warning` InfoBar «2 items are system files:
   Windows may stop working.», and they are **left out** unless the user ticks «Include system items»; unticked,
   the button acts on the others and says so («Move the other 11 to the Recycle Bin»), and with only system items it
   is disabled. Ticked,
   the button reads «Continue» and a second dialog follows: title «Delete system files?», only the system items
   listed, «Delete system files» (`danger`), «Cancel» (default). For `pagefile.sys` and `hiberfil.sys` the
   dialog says they are usually locked while Windows runs and points to Windows' own settings (virtual memory,
   hibernation) to shrink them. A system item is known by its place on the volume, however the scanned root is
   spelled: a folder tab opened inside one (`C:\Recovery`, `C:\$Recycle.Bin`) is all system items, a drive's
   administrative share (`\\server\C$`) is that drive's root, and a short name, a link, a `subst` drive or this PC's
   own share (`\\localhost\C$`) into Windows' folders counts.
4. **Selected items hidden by filters or the search** (§ 6.1, owner, 2026-11-25): as system items, they are
   **left out** unless included. A neutral InfoBar (`filter` icon) under the list: «"docker_data.vhdx" (48.5 GB) is
   selected but hidden by the filters: it is left out, unless you include it.», and a checkbox «Include the hidden
   one too» («Include the 2 hidden ones too»). Ticked, they join the list with a «hidden» badge and the title and
   total count them; if one is a system item, point 3 applies. With only hidden items and the box unticked, the
   title says «No visible item to move to the Recycle Bin» and the primary button is disabled.
5. **Special entries in the selection** (owner, 2026-11-25): a neutral InfoBar (`info`, on `control`) between the
   list and the body, one line, the first that applies:
   - a link or junction: «"Progetti DaVinci" is a link: the action touches only it, not "D:\Video\Progetti DaVinci",
     which it points to.»;
   - an online-only file: «"Backup telefono 2023.zip" is online only: you also remove it from OneDrive, and you free
     no space on this drive.»;
   - a second hard-link name: «"Montaggio vacanze 2025.mp4" is another name of "Videos\Montaggio vacanze 2025.mp4":
     the space is freed only by deleting that one too.»
   The buttons and the Recycle Bin rule do not change; the notice reports what was really freed («0 bytes freed»).
6. While the file system works: the rows are `pending` (`crates/dome-ui/ui/components/table/table.slint`); as each item
   is done, the model and every parent's totals update at once (`docs/architecture.md`). A toast reports the result
   («3 items moved to the Recycle Bin · 4.2 GB freed») with «Undo» (§ 6.5).
   A failure for some items: a toast `danger` with «Show details», listing each item and the reason.

### 6.5 Rename, move, copy, drag, undo

Owner, 2026-11-25 (card «Azioni sui file»; artboard «AzioniFile»; Rename, Move to…, Open above 10 and Undo work in
«Main»). Rule 3 everywhere: nothing is lost without the user knowing; rule 4: every action runs with the user's
rights.

- **Rename (F2)**: in the table the name cell becomes a `TextField` in place, the name selected without its
  extension; in the Map layout a small popup with the same field opens over the rectangle. Enter confirms,
  Esc, a click elsewhere and a scroll cancel: nothing is renamed by surprise (Q121). Errors in a bubble under the field,
  which stays open: the characters `\ / : * ? " < > |`,
  Windows' reserved names (CON, PRN, AUX, NUL, COM1–9, LPT1–9), a trailing dot or space, a name already used in the
  folder (case ignored). Errors after Enter (file in use, permissions): an `InfoBar` under the row with the reason,
  the old name back (in the Map layout, where no row shows, the notice says it); when the rows move (a sort, a folder
  opened above, the other table) the bar hides rather than stand under another item. A name typed acts on the item F2 was
  pressed on: if the rows moved under the field meanwhile, the field closes and nothing is renamed. A system item asks a
  second time (§ 6.13). The model, the tree's order and the map update at once.
- **Move to… (Ctrl+Shift+M)**: dialog `normal` with the items (up to five, «and 7 more», the total), «Move to» with
  a path field and «Browse…» (Windows' folder picker), the last 5 destinations with their free space, and one line
  on what will happen: on the same drive the move is immediate; on another drive or a network folder DiskDome
  copies each item whole, checks the copy's bytes against the original, and only then deletes the original; if
  interrupted what is not yet copied stays where it is. A path that does not name its drive or share («Archive»)
  is refused with «Incomplete path. Try writing the whole path, like D:\Archive». System items are left out until their box is ticked, and
  «Move» then asks a second time (§ 6.13).
  When the destination has not enough space, a `danger` InfoBar says how much is free and how much is needed, and
  «Move» is disabled. Progress in `ActionProgress` (`crates/ui/ui/components/action-progress.slint`) with «Stop».
  Moves and copies too update the model and every parent's totals as each item is done.
- **Conflicts**: «A file with the same name» («A folder with the same name» when the item there is a folder), with
  both items, each with its own icon (size, modified, «newer»), and the choices «Keep both» (`primary`: adds
  « (2)»), «Replace» (the existing one goes to the Recycle Bin, and the dialog says so; disabled, with its reason,
  when the Recycle Bin cannot take it whole), «Skip», «Cancel all»; «Do the same for the other 6 conflicts», which
  stops at a conflict that needs its own answer. Replace never touches the folder holding the item moved, and neither
  «Replace» nor «Merge» runs on a drive that cannot tell two names of one item apart. For two
  folders «Merge» replaces «Replace»: the files inside whose names meet are kept both (« (2)») without asking, and
  the folder merged has no Undo (it is mixed with the one it went into). A system item there is said in the dialog,
  and «Replace» or «Merge» asks a second time (§ 6.13), the place recognised where it really is (a short name, a link or
  a `subst` drive into Windows' folders counts). Merge refuses a folder that is the item itself or inside it. A
  destination that cannot be read for one item is never taken as empty: nothing moves, and every item of the move is
  said as not moved with that cause, «Try again» taking them all. On another drive a copy whose size cannot be read
  back is removed and its original kept («Copy not verified»).
- **Copy, Cut, Paste**: Ctrl+C puts the files on the clipboard as File Explorer does (paste them in Explorer, on the
  desktop or in another DiskDome tab); Ctrl+X cuts: the rows stay at 55 % opacity until pasted, Esc cancels;
  Ctrl+V pastes into the selected folder, or the selected file's folder, from DiskDome or from Explorer. A copy in
  the same folder takes Windows' name («Photos - Copy»). Ctrl+Shift+C copies the path, not the files.
- **Drag and drop**: dragging the selection shows a ghost «2 items · 73.5 GB». Windows' rules: same drive moves,
  another drive copies, Shift always moves, Ctrl always copies. Over a folder row, or a drive tab, the row is
  highlighted with the verb in `accent-text` («Move into "Archive"», «Copy to "D:"») before the drop. A folder
  dropped from Explorer outside the rows shows a dashed `accent` frame «Analyze "Projects 2021"» (§ 6.16). Dragging
  works between DiskDome and Explorer because the interface is never elevated (Windows blocks it across integrity
  levels).
- **Open above 10 items** (decision 24): dialog `small` «Open 12 items?», «Each one opens with its program: there
  may be 12 windows.», «Open 12 items» (`primary`), «Cancel». Up to 10, no question.
- **Partly done**: a `warning` toast «8 of 10 moved to Z:\Archive · errors: 2», with «Show details»: a dialog listing
  each item with its reason in plain words and what to do («Item in use by OBS Studio. Try closing it and repeating
  the operation.»), «Try again» or «Show in File Explorer» per row, «Try again» for all. What failed stays selected
  and in place.
- **Undo**: every file action's notice that has something to take back has «Undo» for at least 8 seconds
  (`crates/dome-ui/ui/components/notice/toast.slint`) that undoes that action only; Ctrl+Z undoes the last action of the
  drive shown, even once its notice has gone, then the previous, up to 10 in the session. Recycle Bin: restores to the
  original folder; Move, Cut and Paste: brings back; Rename: the old name; Copy and Paste: the copy goes to the Recycle
  Bin. Delete permanently cannot be undone
  (that is why its default button is «Cancel»). When the files changed in the meantime, Undo does nothing and says why;
  an item Undo cannot take back out of the Recycle Bin is said in its notice, with the details. A failed Undo's details
  have no «Try again».

### 6.6 Search and filters

Owner, 2026-11-25 (card «Filtri»; artboard «Filtri», and working in «Main»).

**Search** filters every view to the items whose name matches; the tree keeps their ancestors (in `ink-faint`),
expanded. The tab bar's summary says «1.204 matches · 96 GB». Wildcards, regex and case as in the `SearchField` (`crates/dome-ui/ui/components/search-field/search-field.slint`). Without the
regex toggle every word must be in the name, and a word with a wildcard must be the whole name; a folder whose name
matches shows with its whole content. A wildcard
(`*`, `?`) pattern needs no toggle; an invalid regular expression turns the field's edge `danger` and says why in the
tooltip, without a dialog. A search that matches nothing shows an `EmptyState`: «No matches» / «Nothing matches “*.psd”
on C:» / «Clear search».

**Filters** narrow what every view shows, by the files' properties.

- **The Filters panel** (toolbar «Filters», Ctrl+Shift+F): a 640 px panel under the button, not a dialog (`raised`,
  `edge`, level-2 shadow). Changes apply at once: there is no «Apply», and the table, the map and the numbers change
  behind it. Esc or a click outside closes it; the filters stay. Groups, two columns:
  - **Saved filters** (when there are any), on top: one `Chip`-like button each (`bookmark` icon), the active one
    `accent-soft`; on hover a `pencil` to rename (in place) and an `x` to delete (the notice has «Undo»).
  - **Type**: the twelve categories as toggle chips with their swatch (`control`, on: `accent-soft` /
    `accent-text`); «Extensions» field (`.mp4, .mkv`, Enter adds).
  - **File size**: Any · ≥ 100 MB · ≥ 1 GB · ≥ 10 GB · < 1 MB, and «From … to» fields («500 MB», «2 GB»).
  - **Path**: «Inside» (a folder name or a piece of path) and «Exclude» (Enter adds; each excluded folder a chip).
  - **Modified**: the six age buckets of the map (§ 4.5) as toggle chips with the age swatches, and «From … to»
    dates.
  - **Attributes**: Hidden, System, Online only (OneDrive), Links, Compressed by NTFS, each a
    `SegmentedControl` «All · Only · Without».
  - **Owner**: All and the owners found on the drive; «Not available folder by folder» in that scan mode.
  - Footer: «4 files · 27.9 GB of 668 GB» (live), «Clear filters» (ghost), «Save these filters…» (secondary,
    disabled with no filter), which turns into a name field with «Save» and «Cancel».
- **Rules**: within a group one choice is enough (Video *or* Images); across groups all must hold (Video *and*
  ≥ 1 GB). Size, dates, type and owner are the file's: a folder stays when at least one file inside passes.
  Hidden, System, Compressed and Path also apply to folders and everything they hold.
- **What changes**: folders show the total of what passes, and % is of the filtered folder; the map keeps its
  shape and dims what does not pass (nothing moves, `docs/slint.md` › Principles); the File types panel, the status bar («With filters:
  1,739 of 3,803,268 files · 55.1 GB») and every section of the tab count only what passes (Overview, Explore,
  Clean-up, Timeline, Statistics, Activity). The free space stays Windows'. While a scan reads, filters apply to
  what was read.
- **Filter bar** (§ 2.1, under the toolbar, only when a filter is active): a `filter` icon, one `Chip` per filter
  («Type: Video», «Size: ≥ 1 GB», «Modified: more than 1 year ago», «Without system items», «Owner: stefa», «Path:
  Downloads», «Without: Windows»); a click opens the panel at that group, `x` («Remove filter») removes it. On the right
  «1,739 files · 55.1 GB of 668 GB» (`ink-muted`), «Save…» and «Clear filters» (ghost). The Filters button shows the
  count as a `neutral` badge.
- **Selection**: selected items that a filter hides stay selected, shown apart in the Explore bar («+1 hidden by the
  filters»), and actions leave them out unless included when deleting (§ 6.1, § 6.4).
- **Per tab**: each tab keeps its filters; Back restores them.
- **Nothing passes**: an `EmptyState` «No results with these filters» · «No file on this drive passes every filter.»
  with «Change the filters» and «Clear filters».

**Written filters** in the search field, with the name: `ext:mp4 size:>1GB vacanze`. A space means «and», a comma
«or» inside a value, a minus excludes (`-attr:system`, `-path:Windows`); double quotes keep a value with spaces or
commas whole (`-path:"Program Files"`).

| Key | Examples | Filters |
| --- | --- | --- |
| `ext:` | `ext:mp4,mkv` | extension |
| `type:` | `type:video` | category (the twelve, in the interface language or English) |
| `size:` | `size:>1GB`, `size:<4KB`, `size:100MB..1GB` | file size; B, KB, MB, GB, TB |
| `modified:` | `modified:<2024`, `modified:>2026-11-01`, `modified:2025`, `modified:2026-11` | modification date: before, after, during a year, month or day; also 01/11/2026 |
| `age:` | `age:>1y`, `age:<7d` | how long ago: d, w, m, y |
| `attr:` | `attr:hidden`, `-attr:system` | hidden, system, online, link, compressed, readonly, encrypted, temporary, sparse |
| `owner:` | `owner:stefa` | owner (MFT scans only) |
| `path:` | `path:Downloads`, `path:Users\stefa`, `-path:Windows` | a folder with that name, or a piece of path |

- Keys are English in both languages (as in Everything and WizTree); Italian aliases work too (`est:`, `tipo:`,
  `dim:`, `modificato:`, `età:`, `proprietario:`, `percorso:`).
- A complete filter becomes a chip when Space or Enter follows it; the name stays in the field. Backspace in an
  empty field removes the last chip.
- **Suggestions** while typing, in a list under the field (`raised`, level-1 shadow): the keys with an example,
  then the values really on the drive (extensions with their size and count, categories, owners, attributes,
  common sizes and ages); click or Enter picks one.
- **Recent searches** in the same list while the field is empty, as it takes the focus: under «Recent searches»,
  newest first, each with the `history` icon and an `x` («Remove from recent searches»); click or Enter writes it in
  the field and searches at once, Delete on the highlighted one or its `x` removes it. The field keeps none: the
  screen gives them and drops the one removed.
- **Errors** block nothing: the field's edge turns `danger` and a bubble under it says what is wrong and what to
  write («Unknown filter "sise:". Did you mean "size:"?», «size: a number with its unit, e.g. size:>1GB»); the
  rest of the search works.

**Saved filters**: «Save these filters…» in the panel or «Save…» in the bar, with a name proposed from the chips.
They are listed on top of the panel and in the command palette (Ctrl+K), for every drive and folder; a click
replaces the active filters. Three come ready at first launch, to keep or delete: «Large files» (≥ 1 GB), «Large and
old» (≥ 100 MB, more than a year ago), «Videos and photos».

**Where filters come from** (§ 6.11, drill-down): every bar, row, dot or cell outside Explore opens Explore with the
matching chip: Statistics' «Hidden files» → «Only hidden»; a size band → «Size: 100 MB–1 GB»; a Timeline month →
«Modified: November 2026»; a double-click on `.mp4` in File types → «Extension: .mp4»; an owner → «Owner: SYSTEM»;
«Show» on «Large and old» in Clean-up › To review → its two chips. Back returns with the filters of before.

**Keyboard**: Ctrl+Shift+F opens and closes the panel; inside, Tab between groups, arrows between chips, Space
chooses, Esc closes. In the bar, the chips are one Tab stop (a `ChipGroup`): ← → between chips, Del or Backspace removes
one and the keys go to the chip in its place (the one before after the last; none left: the next control), Enter
opens the panel at its group. Narrator: «Filters, 3 active: type video, size at least 1 GB, without system items. 4 files, 27.9 GB».

### 6.7 First launch: the scan mode

**Decided (owner, 2026-11-24), replacing the first-launch dialog**: no dialog at first launch. The recommended mode
is already chosen and said in one line under the call to action («DiskDome reads the drive's index: Windows will
ask for permission» · «Change»); «Change» opens three `OptionCard`s below the line, in place:

1. **Drive's index, asks each time** · Recommended — «Reads the drive's index (MFT). Windows asks for permission
   (UAC) at every scan.»
2. **Drive's index, never asks** — «Installs a small service once that reads the index. Asks for permission only now.»
3. **Folder by folder** — «No administrator permission. Slower scan; some system folders cannot be read.»

«You can change it in Settings.» under them. The UAC prompt appears only when the user presses «Scan». Artboards
«Start» and «PrimaVolta»; the old dialog stays on the canvas as «Avvio», no longer used.

In the app (`crates/ui/ui/screens/scan-mode-line.slint`): the line says the mode chosen, «DiskDome reads the drive's
index: Windows will ask for permission» or «DiskDome reads folder by folder: no permission needed». «Change» (named
«Change the scan mode» for a screen reader) opens and closes the three cards in an `OptionCardGroup`, as wide as the
empty state's text. The card chosen applies to the next «Scan», for the session; Settings › Scan shows the same cards
(`ScanModeCards`) and keeps its choice between sessions. The drive's index is offered only when
DiskDome runs from Program Files (`docs/architecture.md` › Administrator rights): elsewhere its card is disabled with
the tooltip «Only when DiskDome is installed in Program Files», and «Recommended» moves to «Folder by folder», which
is then the mode chosen. «Never asks» is disabled, «Not available yet», until the service exists. «You can change it in
Settings.» is a link that opens Settings › Scan. Start and the call to action scroll when the opened cards do not fit.

### 6.8 The Clean-up view

Owner, 2026-11-25 (card «Pulizia guidata completa»; working in «Main», section Clean-up). The Clean-up section (Ctrl+3)
is the guided clean-up of § 4.8: one list in groups, the drive of the tab, nothing preselected (owner, 2026-11-24).

- **Header** (recycle icon, `accent-text`): «You can free up to 186 GB: 167 GB here, 19.1 GB with Windows' tools» and
  one caption: «Nothing is chosen for you: tick what to remove. Everything goes to the Recycle Bin.» The total is the
  same as Overview's «You can free» card, which lists the same groups.
- **Table** columns: checkbox (34), Name (240, icon), Where (the folder, middle-elided, whole in the tooltip), Size,
  Modified, and a ghost «Show» on hover (opens Explore with the item selected). Rows `row`, sorted by size.
- **Groups**, each a 34 px sticky header on `bg` with a chevron (collapse), a tri-state checkbox for the whole group
  (`minus` when some are ticked), the group's icon in `accent-text`, its name in 700, «why it is safe» in `caption`
  `ink-muted` (whole in the tooltip), the ticked sum in `accent-text` and «24 items · 147 GB» on the right:
  1. **Rebuildable folders** (`recycle`): «They are rebuilt by the next build or install: node_modules, target, the
     npm, pnpm, cargo and gradle caches.»
  2. **Temporary files** (`clock`): the user's `%TEMP%`. «Programs create them and forget them. Files in use and files
     modified in the last 24 hours are skipped.»
  3. **Downloads not modified for over a year** (`arrow-down`): one row per file or folder in Downloads.
     «Downloaded and never touched again: look at the list before removing them, they do not come back by
     themselves.»
  4. **Identical copies** (`copy`, owner 2026-11-25: a group of Clean-up, card «Duplicati»), below.
  A group shows its first 8 rows and «Show the other 16 · 44.8 GB». An empty group keeps its header with «Nothing on
  D:» on the right, so the user sees what was looked for.
- **Identical copies**: files of the same size (at least 1 MB) found at once from the MFT; hard links (the same
  file) and online-only files (comparing them would download them) never count.
  - **Before comparing**: the header says «File with the same size: maybe copies. Compare the content first, then
    choose which to remove», «4 sets · up to 28.6 GB» and a secondary button «Compare the content». Each set is a
    row (`copy` icon, the name in 700, «2 files of 17.0 GB», a `neutral` badge «to compare», the space it would free
    and «to free»), followed by its copies indented by 20 px with their folder and date, the oldest marked «the
    oldest». The checkboxes are disabled («Compare the content first»): nothing that might differ can be ticked.
  - **Comparing**: a background job with its `ActionProgress` («Comparing the content of 4 sets · 26.2 GB»,
    «Stop»), reading the files with the user's rights: first a sample of the start and the end, then the whole
    content; the app stays usable. The notice at the end: «Comparison done: 3 identical sets, 1 different, removed
    from the list».
  - **After**: the badge turns `success` «identical, verified»; sets that differ leave the list, and the group's
    caption says so («1 set had the same size but different content: it is not in the list»). The checkboxes work;
    **the last copy of a set can never be ticked**, in this group or in any other (`cbx` at 35 %, tooltip «It is
    the last identical copy: you keep it»), so a copy that is also an old Download cannot be lost twice. On hover
    each copy offers «Keep this one» (ticks the others) and «Show». The group's checkbox ticks every copy but the
    oldest of each set. The confirmation adds «One identical copy always stays: "C:\Users\stefa\Videos\…"».
  - **Errors**: a file that cannot be read leaves its set with «unreadable»; a file that changes during the
    comparison marks the set «changed during the comparison: compare again».
  - The header's total counts only verified copies, once even when a copy is also in another group; before
    comparing it says «plus the copies to compare». Overview's «You can free» counts them the same way.
- **With Windows' tools** (no checkboxes, `external-link` header): the Recycle Bin («Open the Recycle Bin»), hibernation
  (`shield-alert` in `warning`, «Power options»: «if you don't use hibernation, Windows can remove it»), Windows Update
  and Windows' Temp («Disk Cleanup»: «needs administrator rights, which DiskDome does not use to touch files», rule 4).
  Each row has a secondary button with `external-link`; DiskDome only opens the tool.
- **Footer** (44 px, `bg`): «3 chosen · 43.7 GB» (or «Nothing chosen: tick what you want to remove»), «Clear the ticks»
  (ghost) and «Move to the Recycle Bin…» (`primary`, disabled with nothing ticked). It opens the usual confirmation
  (§ 6.4) with the ticked items; for Temp the dialog adds «Temporary files in use and modified in the last 24 hours
  are skipped: they stay where they are.» Cancel keeps the ticks.
- **While and after**: the rows are `pending` (`crates/dome-ui/ui/components/table/table.slint`); the notice says what was really freed and what was skipped:
  «4 items moved to the Recycle Bin · 48.7 GB freed · 214 files in use skipped (420 MB): they stay in Temp». Temp
  then shows what is left, with «in use: they stay while a program keeps them open». Items too large for the Recycle
  Bin follow § 6.4.
- **Nothing at all**: the header says «Nothing to clean on D:» and the caption «No rebuildable folder, no temporary
  file, no old download. For the largest files look at "To review" or the File list.», with «Open the File list».
- Filters (§ 6.6) apply here too.

**To review** (owner, 2026-11-25, decision 32): a 380 px column on the right, on `surface` with a left `line`: section label «To
review» and the total, the Big and old chart (§ 4.7) and the five largest folders of its quadrant, each with its
age, size and «Show» (to Explore). One caption: they do not rebuild themselves, look at what they hold, delete them
from Explore with the usual confirmation. Nothing here has a checkbox. Without such folders the column says
«Nothing big untouched for over a year»; under 960 px it moves under the table.

### 6.9 Messages and tone

Interface text (both languages) follows the skill `dome-wording`: «tu» in Italian, short sentences, verb first on
buttons, no exclamation marks. Errors are a noun title, a short cause and a suggested remedy: «Error reading the index
of D:. Try again, or try scanning it folder by folder.» with the action «Scan folder by folder». No codes in sentences
(the engine sends codes; the interface words them; details go to the log).

**Global terms where Italian users use them** (owner, 2026-11-24): «Start», «Home», «Timeline» stay in English in
the Italian interface; Italian everywhere else.

**Say what DiskDome does and what it found, not how well it does it** (owner, 2026-11-24). No timings or speed to
show off in the interface: not «Scanned in 6.8 s», «a few seconds», «fast». While something works, a progress bar
tells how it is going (percentage, what it is doing, numbers growing, time left); when it ends, a short notice says
what was found or what changed («Analysis of C: complete · 3,789,066 files»); results that arrive together become one
notice («2 actions done · …»). Scan modes are named by what they do
(«Drive's index», «Folder by folder»), not by speed; the speed difference is said once, where the user chooses
(«it takes longer»). Timings belong in the log and in `diskdome-cli`. Each screen's purpose, and what it says first:
artboard «Scopo».

### 6.10 Settings

Owner, 2026-11-25 (card «Impostazioni»; working in «Main»: the toolbar's `settings` button, Ctrl+,).

A dialog 780 × 560 (at most the window minus 16 px), `raised`, level-3 shadow, over the `scrim`. On the left a 168 px
column on `bg` with the section label «Settings» and six sections (the current one `control` with a 2 px `accent` mark on
its left); on the right the section, scrolling; at the bottom a 48 px bar. **Changes apply at once**, the window
behind changes with them: no OK, no Apply, no Save. Esc or «Close» closes it. It opens at General; «Change» next to
the scan mode (Start, § 6.7), the scan mode and the units in the status bar, and «Change in Settings» in the map's
menu open it at their section. A notice about what happens in Settings appears inside the dialog, above the buttons.

Each setting is a row: the label (150 px) on the left, the control, then one `caption` line on what it does. The
theme, the density and the units are a `SegmentedControl`.

| Section | Settings |
| --- | --- |
| **General** | Language: «Like Windows (Italian)» · Italian · English (the default follows Windows: Italian if Windows is Italian, otherwise English; applies at the next launch). Units (§ 4.1): «Like File Explorer» · «Binary (GiB)» · «Decimal», with an example line («A 1 TB drive shows 931 GB, the same numbers as File Explorer»). CSV files (§ 6.18): «Like Windows ( ; )» · Comma · Semicolon · Tab, the separator of exported CSV files; «Like Windows» reads the regional list separator, which is what Excel expects on a double-click. Notifications: a switch «Tell me when a scan ends and DiskDome is not in front» (on). |
| **Appearance** | Theme: «Like Windows» · Dark · Light (follows Windows even when it changes). Density: Normal · Compact, with a live preview of three table rows. Map style: the eight styles as 96 × 64 tiles, each a small live map of four rectangles in that style, the chosen one with a 1 px `accent` ring (Folders the default). Map colours: Standard · Soft · Vivid. Map names: None · Few · Many · All (also in the map's menu). |
| **Scan** | Mode: the three `OptionCard`s of § 6.7. With «never asks» chosen and no service yet: an InfoBar «The service is not installed yet. Windows asks for permission once.» with «Install the service» (`primary`, `shield-alert`: the UAC prompt); installed: «Service installed and running · it only reads the index: it does not write, delete or move.» with «Remove the service» (UAC again); it stays installed if another mode is chosen, and the line says so. One caption: «The interface never runs as administrator: the permission is only for the small index reader» (rule 4). Live updates: a switch (on; «from NTFS's journal; not on folder walks and network paths»). At launch: a switch «Rescan NTFS drives when you open DiskDome» (on; folders and network paths rescan only when asked). Drives: one checkbox per drive, «shown in Start and in the "+" menu»; unticked ones are only here. |
| **Saved summaries** | «DiskDome keeps a summary of every scan, only on this PC: the last 30 and one per month. Timeline, History and "Since yesterday" use them.» One row per drive or folder: name, «31 summaries · 74.2 MB · since 24/10/2025», «Delete…». Delete asks in place: «Delete the 31 summaries of C:? Timeline, History and "Since yesterday" start again from the next scan.» with «Delete» (`danger`) and «Cancel» (default). Under the list the total and the folder («%LOCALAPPDATA%\DiskDome») with «Open the folder». |
| **Columns** | The Tree's and the File list's columns as checkable lists (the same as «Columns…», `crates/dome-ui/ui/components/table/table.slint`), each with «Restore»; order and widths are changed by dragging in the table. |
| **File Explorer** | A switch «Show "Analyze with DiskDome" on folders and drives» (on; also on the background of an open folder; on Windows 11 it is under «Show more options»; a folder on a drive already scanned opens there without reading it again), and the command line `diskdome.exe <path>`, which does the same (§ 6.20). |

- **Bottom bar**: «Restore the defaults…» (ghost) and «Changes apply at once: nothing to save.» on the left,
  «Close» (secondary) on the right. «Restore the defaults…» asks in the bar: «Put every setting back as at the
  start? Saved summaries and saved filters stay.» with «Restore» (`danger`) and «Cancel» (default).
- Settings are stored on this PC with DiskDome's data (`docs/architecture.md`); nothing is sent anywhere.
- Keyboard: Ctrl+, opens; ↑ ↓ in the section list, Tab into the section; every control is reachable; Esc closes.
  Narrator reads the section's name, then each row's label, control and caption.

In the app (`crates/ui/ui/screens/settings-dialog.slint`, one file per section `settings-*.slint`, the rows
`settings-row.slint`, `src/settings_dialog.rs`): each choice goes through `settings::update`, which saves it and sets the
same switches the launch sets; sizes and maps already shown are written and drawn again. The map styles' tiles are drawn
by the treemap's own renderer on a fixed tree of four files in two folders, in the theme and palette now. «Restore»
keeps the saved filters, the recent lists, the window, Explore's layout and sort and the map's shape, colours and free
space, and shows again every drive it hid. Settings › Scan lists every drive Windows listed, network drives included
(`main_window::all_drives`); a drive unticked is left out of the tabs and the «+» menu at the next launch, and never
recommended; at once, it leaves the «+» menu and its tab closes if it was never scanned (a scanned one goes at the next
launch, as the caption says), and ticked again it comes back in the letters' order (`main_window::set_drive_shown`).
Not done yet:

- the section list is an `OptionCardGroup` without indicator (the current one with its `accent` edge), not the
  `control` row with its 2 px mark: Dome UI has no vertical tabs yet;
- the notice inside the dialog: the language's caption says when it applies;
- the service's InfoBar (the service comes after v1, its card is disabled);
- live updates and the rescan at launch are kept but turn nothing on yet;
- the File Explorer switch is disabled, «Not available yet», and the command line is not listed, until § 6.20 exists;
- sizes shown outside Explore (the drive tabs, the Overview) keep the old units until they are built again; the map
  colours change nothing visible until the Soft and Vivid palettes exist.

### 6.11 Flows and navigation

Owner, 2026-11-24: «fix the flows too: what you see before and after the analysis, the sections and how to reach
them». Artboard «Flussi»; in the «Main» artboard the sections and Back work.

**Three levels, always the same.** 1 · **drive** (the drive tabs: what to look at) → 2 · **section** (the section
bar: how to look at it) → 3 · in Explore only, the **layout** (Tree · Both · Map) and what the table lists
(Tree · File list). Search, filters and Back work at every level.

| Section | Keys | Content | Also reached from |
| --- | --- | --- | --- |
| Overview | Ctrl+1 | § 4.5: one sentence on the drive, the map, what you can free | automatically after a drive's scan |
| Explore | Ctrl+2 | the table (Tree or File list), the map, the side panel | the map and every number, row, bar or dot elsewhere; Enter in the search |
| Clean-up | Ctrl+3 | § 6.8 | «Free up space…» (Overview's primary button) and «Open Clean-up» |
| Timeline | Ctrl+4 | what changed and history (from the second scan), the last 7 days, months, calendar (§ 4.5, § 4.7) | the day bars; «See what changed» in Overview |
| Statistics | Ctrl+5 | § 4.6 | the summary in the section bar and the status bar |
| Activity | Ctrl+6 | § 4.5; empty at first: «Here you see what changes while DiskDome is open. Nothing yet.» | «Live» in the status bar |

- **Section bar**: a row at `tabbar` height under the toolbar, full width, present once the drive has been scanned:
  the six section tabs left, ordered by use (Overview, Explore, Clean-up, Timeline, Statistics, Activity), the summary «670 GB used · 284 GB free» right (a ghost button to Statistics). It
  replaces the old view tabs (Tree, Largest files, Clean-up): Largest files becomes Explore › File list.
- **Explore's bar** (full width under the section bar, Explore only): «Tree · File list» (Ctrl+Alt+T / L), the layout
  «Table · Both · Map» and the panel toggle, which therefore never appear disabled in other sections; on the right
  the selection with its main actions (§ 2.1), so nothing needs a right-click.
- **The toolbar** holds only what works everywhere (§ 2.1).
- **Drill-down**: a click on any number, row, bar or dot outside Explore opens Explore with the matching filter
  chip (or selection) already set; **Back** (toolbar's first button, Alt+←; Alt+→ forward) returns to the section,
  filter, selection, zoom and scroll position of before. History per drive tab, 30 steps.
- **Before the analysis** (a drive never scanned): no section bar, no search, filters or layout control; the
  content is the one call to action of § 2.2 («Scan C:», `hero`), the mode line with «Change», the other drives and
  «Scan a folder…».
- **While scanning**: the progress view of § 2.2 (percentage, bar, what it is doing, counters, phases, time left,
  «Stop»). With the drive's index the sections wait for the end; with a folder walk Explore fills while it reads and
  Overview arrives at the end.
- **After the scan**: Overview, the section bar, search and filters, a toast «Analysis of C: complete · 3,789,066 files in 270,761 folders. From now on changes update by themselves.»,
  the drive tab's usage bar, live updates on; «Scan again» appears in the toolbar, secondary.
- **Next launch**: the tabs come back as they were. A drive with a saved summary shows it at once with an info
  bar «Yesterday's scan at 21:14 · updating», and NTFS drives rescan by themselves (a setting, on by default for
  MFT scans, off for folder walks and network paths; owner, 2026-11-24).
- **Without administrator rights**: everything works, slower; an info bar (`warning`) says what is missing
  («214 folders could not be read: totals are lower than real») with «Change mode»; Activity is disabled.

| Part | Before the analysis | After |
| --- | --- | --- |
| Section bar | absent | the six sections |
| Content | the Home: one card per drive | the chosen section; Overview after a scan |
| Drive tab | letter and label, faint | plus the usage bar |
| Primary button | «Scan C:», large, in the middle | «Scan again», secondary, in the toolbar |
| Search and Filters | absent | in the toolbar, on the whole drive |
| Table · Both · Map | absent | in Explore's bar |
| Status bar | mode and units | plus files, scan time, «Live» |

### 6.12 Every control

The owner asked for the analysis to include every single button. The complete inventory, region by region, is the canvas
frame «Comandi» (https://claude.ai/artifact/9uEkqjsB82zrQAAr9x97CD; in Italian, from the same source: `controls.py` of the
design work). «→» means it leads to another section. A new control is added to that frame before it is drawn; the Kit
(`docs/slint.md` › The Kit) lists the same ids.

### 6.13 States of every control

When each control of § 6.12 is enabled, disabled, hidden or asks first, in ten situations (artboard «Stati»). A disabled
control **stays in place**, so nothing moves, and its tooltip says why («No item selected», «Needs the USN journal», «E:
is not connected»); a hidden one has no meaning in that situation. **File actions are never disabled because another one
is running** (owner, 2026-11-24: «disabling them looks slow; only a loading modal would justify it, and we have none»):
they run in parallel, each listed in the status bar (`crates/ui/ui/components/action-progress.slint`); only closing the
window asks while one runs.

| Control | Never scanned | MFT scan | Folder walk | Ready, nothing selected | One item | Several items | System item | No-admin mode | File action running (in parallel) | Drive unavailable | Note |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Back | disabled | on | on | on | on | on | on | on | on | on | disabled with no history |
| Scan (middle) · Scan again (toolbar) | on | on | on | on | on | on | on | limited | on | disabled | never scanned: large in the middle; after: secondary in the toolbar; while scanning: Stop |
| Rescan the folder (F5) | — | disabled | disabled | disabled | on | disabled | on | limited | on | disabled | one folder only |
| Search, Filters | — | — | limited | on | on | on | on | on | on | on | during a walk: on what was read; drive gone: on the last scan |
| Table · Both · Map | — | — | on | on | on | on | on | on | on | on | in Explore’s bar |
| Selection: Show · Bin · ⋯ | — | — | limited | — | on | on | confirms twice | on | on | disabled | in Explore’s bar; the Bin asks first |
| Sections | — | disabled | limited | on | on | on | on | on | on | on | during a walk Explore only |
| Activity | — | disabled | disabled | on | on | on | on | disabled | on | disabled | needs the USN journal |
| Open (Enter) | — | — | limited | disabled | on | confirms | on | on | on | disabled | more than 10 files: asks |
| Show in File Explorer | — | — | limited | disabled | on | limited | on | on | on | disabled | several: if in the same folder |
| Open terminal here | — | — | limited | disabled | on | disabled | on | on | on | disabled | one item only |
| Properties | — | — | limited | disabled | on | on | on | on | on | disabled |  |
| Copy path, name, list | — | — | on | disabled | on | on | on | on | on | on | also with the drive gone |
| Rename (F2) | — | — | disabled | disabled | on | disabled | confirms twice | on | on | disabled | one at a time |
| Move to…, Cut, Paste | — | — | disabled | disabled | on | on | confirms twice | on | on | disabled | Paste onto a folder only |
| Move to the Recycle Bin (Del) | — | — | disabled | disabled | confirms | confirms | confirms twice | confirms | confirms | disabled | always confirmed (§ 6.4) |
| Delete permanently | — | — | disabled | disabled | confirms | confirms | confirms twice | confirms | confirms | disabled | «Cancel» is the default |
| Zoom in the map | — | — | limited | disabled | on | disabled | on | on | on | on | a folder |
| Free space | — | — | disabled | on | on | on | on | on | on | disabled | drives only, not folders |
| Clean-up: Move to the Recycle Bin | — | — | disabled | disabled | confirms | confirms | — | confirms | confirms | disabled | needs at least one ticked folder |
| Export | disabled | disabled | disabled | on | on | on | on | on | on | on |  |
| Close tab (folders) | on | limited | limited | on | on | on | on | on | confirms | on | stops a scan; asks during an action |
| Close the window | on | on | on | on | on | on | on | on | confirms | on | asks only during a file action |
| Settings | on | limited | limited | on | on | on | on | on | on | on | a changed mode applies to the next scan |

### 6.14 When something goes wrong

Eighteen cases (artboard «Errori»), each shown by one component: an **info bar** for what blocks or limits the
scan (it stays until solved or closed), a **toast** for an action that failed in part (with «Show details»), an
**inline error** in the field or dialog that caused it, an **empty state** for a tab that cannot show anything. The
engine sends the code; the interface words it (what happened, what to do), never a path or an OS message in the
sentence; the details go to the log (§ 6.9), and a verb Windows does not run shows Windows' own message under its
«Show details» only.

| Case | Shown in | Message | Actions | Engine code |
| --- | --- | --- | --- | --- |
| Permission refused (UAC) | info bar, warning | Permission denied: the drive’s index cannot be read. | Try again · Scan folder by folder | `ElevationDenied` |
| Drive not NTFS | info bar, neutral | E: is exFAT: scanning it folder by folder, it takes longer. | — | `NotNtfs { fs }` |
| The index reader is missing | info bar, danger | DiskDome’s index reader missing. Try reinstalling DiskDome to read the index. You can scan C: folder by folder now. | Scan folder by folder | `ScannerMissing` |
| Not an administrator account | info bar, danger | Administrator account needed to read the drive’s index. Try answering Windows’ prompt with yours, or scanning C: folder by folder. | Scan folder by folder | `CallerRejected` (another account typed in the prompt) |
| The index read failed | info bar, danger | Error reading the index of C:. Try again, or try scanning it folder by folder. | Try again · Scan folder by folder | `LaunchFailed`, `ScannerFailed`, `BadHandOver` |
| Drive locked (BitLocker) | info bar, danger | Drive locked by BitLocker. Try unlocking it in File Explorer. | Try again | `VolumeLocked` |
| The service does not answer | info bar, danger | DiskDome’s service does not answer. | Restart the service · Ask for permission this time | `ServiceUnavailable` |
| Folders not readable | info bar, warning | 214 folders protected by Windows not read: their space is missing from the totals. Try scanning with the drive’s index to count them all: Windows will ask for your permission. Where the drive’s index cannot be read (DiskDome not run from Program Files, or not a local NTFS drive) the second sentence is «Some system folders can be read only as administrator.» | Show the list · Scan with the index (`primary`, `shield-alert`, only where the index can be read: turns the drive’s-index mode on, § 6.7, and scans the drive again behind Windows’ prompt) | `Unreadable { count }` |
| Drive removed while scanning | info bar, warning | E: was removed: the scan stopped. | Scan again (when it’s back) | `VolumeGone` |
| Drive removed afterwards | info bar, neutral | E: is not connected: showing the 14:02 scan. File actions are off. | — | `VolumeGone` |

In the app (`ScanLook` in `crates/ui/ui/screens/scan-api.slint`): a drive not NTFS is walked with no info bar (FAT,
exFAT and network drives are never offered the index read); a stopped index read says nothing and leaves the drive as
it was.
| Network path unreachable | empty state | \\nas\foto is not responding. Try checking the connection and the path. | Try again | `NetworkUnreachable` |
| File in use | toast, danger | Error moving 2 items to the Recycle Bin | Show details → «Item in use by Steam. Try closing it and repeating the operation.» · Try again | `InUse { by }` |
| No permission for the action | toast, danger | Access denied. DiskDome doesn’t ask for administrator rights for file actions. | Show in File Explorer | `AccessDenied` |
| Not enough space to move | the dialog | D: has 12 GB free, 48.5 are needed. | «Move» disabled · Choose another folder | `NoSpace { free, need }` |
| Too large for the Recycle Bin | the dialog | 2 items are too large for the Recycle Bin: Windows would delete them permanently. They are left out. | «Move the other 3 to the Recycle Bin» · «Delete these permanently…» (its own confirmation) | `TooLargeForBin` |
| Invalid or taken name | the field | Name already used by another item. | the field stays open | `NameTaken / NameInvalid` |
| Path too long | toast, warning | File Explorer can’t open paths this long (318 characters). | Open terminal here · Copy path | `PathTooLong` |
| A verb Windows does not run (Open, Show in File Explorer, Open terminal here, Properties, the copies, Statistics' «Copy the numbers», About's «Copy», Saved summaries' «Open folder») | toast, danger | The verb's title (Error opening the file · Error showing the item, for an item gone · File Explorer is not responding · Error opening the terminal · Error opening the properties · Error copying · Error copying the path), then the cause and what to do (Item not found. Try scanning the drive again. · No program is associated with this file type. Try choosing one in File Explorer. · Access denied. · Clipboard in use by another program. Try again. · Windows is not responding. Try again.) | Show details, when Windows gave a message → Windows’ own message, the one place it is shown. A UAC prompt declined or Windows' own dialog cancelled is the user's choice: no notice, the log only. «Show in File Explorer» from a file action's failure that File Explorer cannot show goes to the log, so the action's notice keeps its «Try again» | `ShellError { cause }` |
| Journal overrun | status bar, warning | Live updates paused: too many changes at once. | Scan again | `JournalWrapped` |
| Memory at the limit | the tab | Scanned 10 minutes ago: re-read when needed to save memory. | Scan again (2 s) | `ModelReleased` |
| Internal scan error | info bar, danger | Error during the scan. Details in the log. | Try again · Open the log | `Internal { id }` |
| Saved summary unreadable | no message | Home says «last scan: not available»; the rest goes to the log. | — | `SummaryCorrupt` |

### 6.15 The new-user walk-through

Owner, 2026-11-24: «go round again as a new user, it must be intuitive: if scanning is the first thing to do, it
can't be a small hidden button; reason like this». The path redone as someone who opens DiskDome for the first
time to learn what fills the drive and how to free it, with four questions at every screen: is the thing to do now
the most visible one? Is every control where it applies? Can it be reached without right-click and without
shortcuts? Are the words those of a Windows user? Artboards «Giro» and «PrimaVolta».

| # | Moment | What a new user meets | Change | Status |
| --- | --- | --- | --- | --- |
| 1 | First launch | A dialog asks how to scan (UAC, service, no admin) before the app is seen. | No dialog: the recommended mode is chosen and said in one line under the button; «Change» opens the options in place; Windows asks for permission when Scan is pressed. | done in the mockup |
| 2 | First launch | Scanning is the first thing to do, but the button was small in the toolbar and Home had three equal small buttons. | One large call to action: «Find out what takes up space on C:», a usage bar, «Scan C:» 40 px tall (new `hero` size), «A few seconds. It only reads: nothing is changed.» | done in the mockup |
| 3 | First launch | Search, Filters and the layout control shown disabled. | Before the first scan the toolbar has only Settings and «⋯»; search and filters arrive after. | done in the mockup |
| 4 | First launch | Two primary buttons: «Scan» in the toolbar and «Scan C:» in the middle. | The toolbar button appears only after a scan, as «Scan again», secondary. | done in the mockup |
| 5 | After the scan | Overview had no map, the most intuitive view for newcomers. | The map is Overview's first card (click → Explore › Map), «What you can free» beside it. | done in the mockup |
| 6 | After the scan | No sentence saying what is going on. | One sentence at the top: how full, the biggest things, how much can be freed. | done in the mockup |
| 7 | After the scan | «What you can free» had five different buttons and no main step. | A primary «Free up space…» to Clean-up; Clean-up gathers rebuildable folders, Temp and old Downloads (guided clean-up, to decide). | done in the mockup |
| 8 | After the scan | Clean-up was the last section. | Order by use: Overview, Explore, Clean-up, Time, Statistics, Activity. | done in the mockup |
| 9 | Explore | The layout control and the panel toggle sat in the toolbar, disabled in the other sections. | They live in Explore's bar with «Tree · File list»; the toolbar keeps global things only. | done in the mockup |
| 10 | Explore | Delete, show or open only through right-click. | With a selection, Explore's bar shows name, size, «Show», «Move to the Recycle Bin», «⋯». | done in the mockup |
| 11 | Explore | Double-click to zoom into the map is not discoverable. | The map header says «double-click a rectangle to go into it» when nothing is hovered. | done in the mockup |
| 12 | Words | «regex», «MFT», «UAC», «USN journal» in visible text. | «Search for a file or folder» (syntax in the tooltip); «Fast scan» in the status bar; «the drive's index» for MFT in user text. | done in the mockup |
| 13 | Words | «Esplora risorse» in the menu, «Esplora file» elsewhere. | «Esplora file» everywhere, as Windows 10 and 11. | done in the mockup |
| 14 | Words | «GiB» instead of «GB». | Proposal: like File Explorer (binary values labelled GB) by default; GiB and decimal GB in Settings. | done in the mockup |
| 15 | Words | «Tempo» as a section name says little. | Proposal: «Cronologia». | done in the mockup |
| 16 | Activity | Empty right after opening, looks broken. | An empty state that explains it. | to decide |

### 6.16 The flow from zero

Owner, 2026-11-24: «how do I choose the drive or folder to analyze? You take too much for granted: everything must
have a source, the user's or another; start from a flow as if you knew nothing about the subject». The path is
redone for someone who does not know what DiskDome does, what «C:» is or which drive is full (artboard «DaZero»),
and drawn at real size, clickable in Play, as the canvas's first row: Inizio → Permesso → Analisi → Panoramica →
Main, plus Cartella and Ritorno.

**Every piece of information on screen has a source**, one of five:

| Source | What it gives |
| --- | --- |
| Windows | the list of drives, their names (as in «This PC»: «Windows (C:)») and type, used and free space, the system drive, the known folders (Downloads, Documents, Temp), Windows' own dialogs (folder picker, UAC, Recycle Bin) |
| Scan | size, dates and attributes of every file and folder, from the drive's index or folder by folder |
| Saved | the summaries of past scans, recent folders, settings: all on the PC |
| User | what they choose, drop, type or confirm |
| DiskDome | rules and texts we write: which drive to recommend (the system drive, or the fullest above 90 %), which folders are rebuildable, time estimates, «What is it?» (not for now, owner 2026-11-24⟩ |

**Where the user comes from**: the Start menu (first time: the Start tab); Windows' «low disk space» warning
(Windows does not open DiskDome; the drive is marked «almost full» on Start); File Explorer › right-click a drive or
folder › «Analyze with DiskDome» (v1, owner 2026-11-24: a menu entry registered by the installer, no shell extension;
what DiskDome then does is § 6.20); a folder
dropped on the icon or the window; the next launches (the tab and section of before, § 6.11).

**All the ways to choose what to analyze**

| Way | Where | Source | What happens |
| --- | --- | --- | --- |
| A drive's card | Start | Windows | scans the drive: fast if it is an internal NTFS drive (asks permission), folder by folder for USB, exFAT, network |
| The drive's tab | title bar | Windows | never scanned: its call to action; else its last scan |
| «Choose a folder…» | Start, «+» | User, Windows' folder picker | a new closable tab, scanned folder by folder, no permission |
| Drop a folder | anywhere in the window | User | as «Choose a folder…» |
| «Open network path…» | Start, «+» | User | type `\\server\share` or pick it under Network; mapped network drives are listed with the drives |
| Recent | Start, «+» | Saved | reopens the tab with its last scan and updates it |
| Right-click a folder in Explore › «Open in a new tab» | DiskDome | Scan | a new closable tab of that folder, walked as «Choose a folder…» (the scan's own entries are not reused yet) |
| «Analyze with DiskDome» | File Explorer | User | § 6.20: the drive's tab, the folder inside its scanned drive, its own tab, or a new folder tab |
| Command line `diskdome D:\Projects` (v1) | terminal | User | as «Analyze with DiskDome» (§ 6.20) |

**Step by step**: (1) opening: «What do you want to analyze?» and one sentence on what DiskDome does (it only
reads); (2) the drives as in «This PC», each with a usage bar, used and free, type, «never scanned», and one
«recommended» with its reason; (3) or a folder through Windows' picker; (4) the permission, explained before the
click, with a way out («Scan folder by folder») after «No»; (5) the scan: a bar with the percentage, what it is doing, files, folders and space counted growing, the phases, the
time left and «you can keep using the PC»; at the end a notice says what it found; (6) the result: one sentence, the map with its caption, «Free up
space…»; (7) a file: name, folder, type, size (not for now) «What is it?», two lines we write for the most
common large files and folders (`hiberfil.sys`, `pagefile.sys`, `.vhdx`, `node_modules`, Steam libraries,
OneDrive…), offline; (8) freeing space: the Recycle Bin by default, why each Clean-up item is safe, system files
left out; (9) the next time: where they were, the last scan at once and «since yesterday +3.2 GB» with where it
came from.

### 6.17 Scanning more: network paths, a folder again, several drives, live updates

Owner, 2026-11-25 (card «Analisi»; artboard «AnalisiPiu», and working in «Main»).

- **Open network path…** (Start and the tabs' «+»): a dialog `normal` «Analyze a network path», a monospace field
  `\\server\folder` (focused), «RECENT» with the last paths (path, «scanned on 12/11/2026 · 1.40 TB» or «never
  scanned»; a click fills the field), «Browse the network…» (Windows' folder picker on Network) and one caption: it is
  read folder by folder with the user's rights, slower on a slow network, no live updates, and mapped drives (Z:) are
  already among the drives. «Analyze» (`primary`, disabled while empty) and «Cancel». Errors stay in the dialog, under
  the field in `danger`: a drive letter («Z: is a drive. Try opening it from the tabs or the "+" menu.»), a path
  without `\\` («Invalid network path. The format is \\server\folder.»), a server that does not answer («\\nas\foto is
  not responding. Try checking the connection and the path.»). Credentials are asked by Windows in its own dialog; meanwhile a neutral InfoBar says
  «Windows is asking for a user name and password for this server. DiskDome does not see them or save them.» and
  «Analyze» waits. The path opens as a closable tab with the `network` icon, scanned at once; no rescan at launch.
- **Rescan this folder** (F5, or the menu; on a file, its folder; Ctrl+F5 the drive): only that folder is read
  again while everything stays usable. Its row shows the 16 px progress ring instead of the icon and «rescanning
  35%» after the name in `ink-faint`; its numbers stay, in `ink-faint`, until the new ones arrive. In the map its
  box is dimmed (`bg` at 40 %) with a 2 px `accent` line along its top edge that grows. At the end every total
  changes at once and the notice says the difference: «"Downloads" rescanned at 15:27: +1.2 GB since last time»
  or «no difference since last time».
- **Another drive while you look at this one**: a scan runs in its tab while another tab is shown. The scanning tab
  shows a progress ring (`Size.ring`) instead of its icon (tooltip with the percentage); the status bar lists «Analysis
  of E:» among the running operations (`crates/ui/ui/components/action-progress.slint`), with «Folder by folder · 42% ·
  you can keep looking at C:» and «Stop» in its popup. At the end a notice «Analysis of E: complete · 4,552 files, 32.2
  GB · you'll find it in its tab» and, when DiskDome is not in front, a Windows notification (Settings › General). Two
  drive's-index scans of the same drive never run together.
- **Stopped**: a folder walk keeps what it read: a `warning` info bar under the toolbar «Scan of E: stopped at
  42%: partial results, totals lower than real.» with «Resume» (reads again from the start, keeping the
  partial view until the new one is ready); the tab's tooltip adds «scan stopped». A drive's-index scan is all or
  nothing: the previous scan stays («stopped: the scan of today at 21:14 stays»), or the call to action comes back.
- **Live updates** (§ 2.2): the status bar's dot and label say the state; a click opens a 320 px popup with the
  state, why, and one action:

| Label | When | Action |
| --- | --- | --- |
| Live (`success` dot) | NTFS, drive's index, on | Pause |
| Live updates paused | paused by the user; resuming brings the changes of those minutes from the journal | Resume |
| Live updates paused | the journal overflowed (`JournalWrapped`, § 6.14) | Scan again |
| Live updates off | off in Settings › Scan | Turn on |
| No live updates | not NTFS, network path, folder walk | Scan again · Change mode |
| No live updates | a folder scanned apart (its drive may be live) | Rescan (F5) |

  Activity without live updates is an `EmptyState` with the same reason and action.

### 6.18 Export

What a scan found, taken out of DiskDome as a file (owner, 2026-11-25; artboard «Esportazione»). Exporting only
reads the model and writes the one file chosen, with the user's rights (rule 4); it never touches the files analysed.

**From where.** The app's ⋯ menu › «Export…» (Ctrl+Shift+E; Ctrl+E stays «Show in File Explorer») starts on the
whole drive; the context menu › «Export the selection…» (in the Copy group) starts on the selection; the map's options
menu › «Save as image…» starts on «Map image» and the folder open in the map (§ 4.4). The command palette lists
«Export…» and «Save the map as an image…». The dialog remembers the last format and its options; the starting point
decides «What» every time.

**The dialog** (720 px, fits 960 × 600 without scrolling; artboard «Esportazione»):

- **What**, a radio list with the counts on the right: «All of C:» (or «All of the folder …» for a folder tab),
  «The folder open in the map» (only when the map is zoomed), «The selection» (disabled with its reason when nothing
  is selected, or, for an image, when it is not one folder). Selected items hidden by filters or the search are left
  out until «Also include …» is ticked, as when deleting (§ 6.1, § 6.4). With filters or a search active, a ticked
  «Only what passes the filters: Video» makes rows and totals follow what is on screen; for an image the filters stay
  as on screen (dimmed).
- **Format**, a list of four with what each is for: **CSV** «for Excel and spreadsheets», **JSON** «for scripts and
  other programs», **HTML report** «to read, print or send», **Map image** «PNG».
- **Options** of the chosen format, on the right:
  - CSV and JSON: rows (folders and files · only folders · only files) and depth (all, or up to N levels from the
    starting point, 1–20, with a stepper).
  - CSV: columns (Path plus the table's visible columns in their order, or all: Path, Name, Type, Extension,
    Category, Size, Allocated, % of folder, Files, Folders, Modified, Created, Accessed, Attributes, Owner) and sizes
    (in bytes, to calculate; or readable, as in the table). The separator is not chosen here: it is a setting
    (Settings › General › «CSV files», § 6.10), by default Windows' list separator («;» in Italian), and the dialog
    says which one it will use («Separator: «;», like Windows · changed in Settings › General»).
  - HTML report: what it contains, ticked by default: the map, the 50 largest folders, the 50 largest files, file
    types, what can be freed, what changed (only with a saved scan, naming its date); and «Hide your user name in
    paths» (`C:\Users\…\`), unticked.
  - Map image: size (as on screen · 1920 × 1080 · 3840 × 2160, with the screen's size written under), «With folder
    names», «With the colour legend and the total».
  - Under the options, one line saying what the file is like.
- **Save in**: the whole path in one field and «Browse…» (Windows' Save As). The first time Documents, then the last
  folder used; the name «DiskDome C 2026-11-25.csv» (with the folder's name, or «selection», when it is not the whole
  drive), «(2)» added when it exists.
- Left of the buttons, the estimate: «4,075,050 rows · about 544 MB» (pixels for an image, «with the filters» when
  they apply), updated at every choice. «Export» is the default button.

**Cases.** Over 1,048,576 rows in a CSV: a `warning` InfoBar with the real number and what to do («Only folders»,
fewer levels, another program); it does not block. A name that exists: an InfoBar and the button becomes «Replace»;
the old file goes to the Recycle Bin (rule 3) and the focus moves to «Cancel». A destination without permission, a
full disk or a drive removed is found while writing (below).

**While and after.** The dialog closes at once and the export is an operation in the status bar
(`crates/ui/ui/components/action-progress.slint`), «Exporting C: to CSV», with «Stop»; work goes on and several can run.
It reads a snapshot of the model taken when it starts, so changes from the journal do not mix into the file. It writes
to `name.ext.part` beside the target and renames it at the end: stopping or failing leaves no half file and never
touches a file with that name. At the end a notice «Exported "DiskDome C 2026-11-25.csv" · 544 MB · 4,075,050 rows» with
«Show in File Explorer» and «Open» (Windows' default program). On failure a `danger` notice that stays until closed says
why (space, permission, drive gone) and offers «Choose where to save…» and «Retry»; the full path and the OS error go to
the log (§ 6.14).

**The files.**

- **CSV**: UTF-8 with BOM (Excel reads the accents); a header row with the column names in the app's language; text
  in double quotes (quotes doubled); dates «2026-11-25 14:00» in local time, which Excel recognises; percentages with
  Windows' decimal separator; folders end with `\`. One row per item, parents before children.
- **JSON**: UTF-8; sizes always in bytes, dates ISO 8601 in UTC, keys in English (it is for programs): `diskdome`
  (version), `drive` (letter, label, file system, capacity, free), `scanned`, `scope`, `filters`, `depth`, then
  `root`, nested like the tree, each item with `name`, `size`, `allocated`, `files`, `folders`, `modified`,
  `created`, `category`, `attributes`, `owner` and `children`. The command line writes the same format.
- **PNG**: the map redrawn at that size by `diskdome-treemap` (not scaled up), in the current style, colours and
  theme, with names and legend when ticked; no selection, no hover.
- **HTML report**: one `.html` file of about 2–3 MB with its style, the map (PNG inside) and tables; no script, no
  font, image or link fetched from the internet, no form: it opens offline in any browser and can be attached to a
  mail. A header (drive, scan date, usage bar and counts), then the parts ticked; each table shows 10 rows and «Show
  all 50» opens the rest (a `details` element). It follows the reader's light or dark theme
  (`prefers-color-scheme`) with DiskDome's colours, prints light on white, A4 portrait, a part never split across two
  pages. The footer says it was made by DiskDome on this PC, that nothing was sent, and what a GB is. No PC name.
- Sizes follow the units setting (§ 4.1) where they are readable; in bytes they depend on nothing.

**Copy as image** (map options menu) puts the map at the size on screen on the clipboard and says so in a notice
(«Map copied to the clipboard as an image · 1240 × 410 px»).

### 6.19 The app menu, the command palette, shortcuts, About

The app's own commands (owner, 2026-11-25; artboard «PaletteComandi»).

**The app menu.** The `ellipsis` button at the end of the toolbar, after Settings, opens a `Menu` that never changes:
«Export…» (Ctrl+Shift+E), «Command palette» (Ctrl+K), «Keyboard shortcuts» (Ctrl+\) · «Settings» (Ctrl+,) · «Help»
(F1) and «Report a problem», each with a small `external-link` because they open the browser · «About DiskDome».
Help opens the user guide in the repository (the README until a guide exists). Report a problem opens a new GitHub
issue with the version and Windows' version already written; DiskDome itself sends nothing. The menu holds only the
app's commands, never a file's: those are in the context menu and in Explore's bar.

**The command palette** (Ctrl+K, or the app menu): a popup (`docs/slint.md` › Layers and collisions: one at a time) at the top centre, 40 px from the
window's top, over the toolbar, 640 px wide (8 px from the edges in a narrow window), at most the window's height
less 80 px. A field «Type a command, a folder or a filter…» (a `SearchField` with no toggle) with `search` and an
`Esc` key cap; the results; a footer with the keys (↑ ↓ to move, Enter to run, Esc to close, Ctrl+\ all the shortcuts).

- **Empty**: «Recent» (the last 5 commands run from the palette, as VS Code's, kept between sessions), «Sections» with
  Ctrl+1…6, «DiskDome» (the app menu's commands). The palette never lists itself.
- **Typing**: «Commands» (up to 8), «Settings» (up to 3: each section of Settings and the main choices, «Theme: Dark»),
  and from two letters «Folders and files» (the 5 largest whose name contains the words, with path and size), «Saved
  filters», «Drives and open folders» (a drive also from its letter alone, «d» or «d:»). Words match at the start of a
  word of the name or of its keywords, which include the English names in the Italian interface («rename», «export»);
  case and accents do not matter.
- **Rows**: 30 px, `Menu` items with an icon, the name, a hint in `ink-faint` (a path and size, a filter) and the
  shortcut as a `Kbd`. A command that cannot run now stays, dimmed, with its reason where the shortcut goes («select
  something first», «one item at a time», «no filter on»), as disabled controls do (§ 6.13); it sinks below the
  ones that can run.
- **Keys**: ↑ ↓ move the highlight (the pointer too), Enter runs the highlighted row and closes, Esc closes. A folder
  or a file opens Explore with it selected; a saved filter applies; a drive opens its tab; a setting opens Settings on
  its section.
- **Nothing found**: «No results for "xyz". Try another word, or search the files with Ctrl+F».
- The commands, their names, shortcuts and reasons are the list of § 6.12 (artboard «Comandi»): one source for the
  menus, the palette and the shortcuts dialog.

**Keyboard shortcuts** (Ctrl+\, or the app menu; owner, 2026-11-25: not Ctrl+/, which needs Shift on the Italian keyboard): a 780 px dialog, «Keyboard shortcuts», a search field at the top
right («Search an action or a key», a `SearchField` with no toggle), the shortcuts of § 6.2 by area in two columns — General, Drives and sections,
Search and filter, Explore, Selection, Files — each row the action and its keys as `Kbd`, written as Windows writes
them in the interface's language (Maiusc, Canc, Invio, PagSu in Italian). Searching filters by action or key
(«ctrl+e»); with nothing found it says so. The footer: «Windows' shortcuts work here too. In menus and in the palette
every command shows its own.» and «Close». A shortcut added to § 6.2 appears here, in the menus and in the palette.

**About DiskDome** (the app menu): a 560 px dialog with three tabs of the same height:

- **DiskDome**: the mark at 48 px, the name, «Version 0.1.0 · 25 November 2026 · Windows 11 24H2, x64» with «Copy»
  (for a report), one sentence on what it does, the copyright («© 2026 Stefano Domenghini», the owner confirms the
  holder), the GPL notice («DiskDome is free software: you can redistribute it and/or modify it under the terms of
  the GNU General Public License, version 3 or, at your option, any later version. It comes with no warranty.»),
  «Source code» and «Report a problem» (browser), and «DiskDome does not connect to the internet and sends no data to
  anyone. The buttons with the arrow open your browser.»
- **Licence**: the full text of the GNU GPL v3 shipped with the program (`LICENSE`), scrollable; the English text is
  the one that applies. The GPL asks that an interactive program show it to the user.
- **Third-party components**: component, version, licence and what it is for — Slint (used under GPL-3.0-only),
  windows-sys and rayon (MIT or Apache-2.0), Lucide (ISC) — then every crate they use, each expandable to its licence
  text, generated at build time from `Cargo.lock` (cargo-about), plus the assets of `THIRD_PARTY.md`. The font is
  Windows' Segoe UI, not shipped.

### 6.20 «Analyze with DiskDome» from File Explorer and the command line

Owner, 2026-11-25 (artboard «AnalizzaCon»; in «Main», Tweaks › «Prova: Analizza con DiskDome»).

**In File Explorer.** One entry, «Analyze with DiskDome», with the mark: on a folder, on a drive (in «This PC») and on
the background of an open folder (it analyses that folder); never on a file. The installer registers it for the user
(HKCU) as a static verb: no shell extension, no administrator rights (rule 4); Settings › File Explorer removes and
restores it (§ 6.10). On Windows 11 it is under «Show more options» (Shift+F10): the first menu takes only apps with a
signed package identity, after v1 with code signing. Several folders selected: one tab each, up to 8; a notice says how
many were left out.

**From the command line.** `diskdome [path …]` does what the entry does, path by path, and returns to the prompt at
once. Relative paths against the terminal's folder (`.`), quotes around spaces; a letter alone (`C:`) is the drive;
`\\server\share` is a network path; a file opens its folder with the file selected. The installer registers
`diskdome.exe` under App Paths (Win+R too) and adds its folder to the user's PATH. Scripts that want data without a
window use `diskdome-cli`, whose JSON is the export's (§ 6.18).

**What DiskDome does**

| What you open | What DiskDome does |
| --- | --- |
| A drive | its tab; never scanned: the scan starts at once (USB, exFAT folder by folder; an internal drive with its index: Windows' permission prompt first); scanned: as it was, kept current by live updates |
| A folder on a drive already scanned | the drive's tab, Explore, the folder selected and the map zoomed on it; nothing is read again, and a notice says so: «"Downloads" is in C:, scanned today at 21:14: shown here, not read again» with «Read it again (F5)» |
| A folder that already has its tab | that tab, no second one; the notice says when it was read, with «Read it again (F5)» |
| A folder on a drive not scanned | a new tab for the folder, read folder by folder with the user's rights: faster than the whole drive |
| A network path | the «Network path» dialog with the path written in; Enter starts (§ 6.17) |

- **DiskDome closed**: it opens straight on that tab, not on Start; the tabs of the last session reopen behind it.
- **DiskDome open**: one window. A second launch hands its paths to the first and exits; the window comes to the front
  (restored if minimised); the tab shown before keeps its state (Alt+← goes back).
- **A scan running**: the new one runs alongside in its tab, both listed in the status bar
  (`crates/ui/ui/components/action-progress.slint`).
- **A dialog open** (Export, Settings): it stays; the new tab opens behind it and its notice waits (`docs/slint.md` › Layers and collisions); a network
  path waits and its dialog opens when the other closes.

**Errors** are `danger` notices that stay until closed (`crates/dome-ui/ui/components/notice/toast.slint`), with what
to do; with DiskDome closed it opens anyway, on Start or the last tab, so the notice is seen:

- a drive that is not there: «Drive F: not connected. Try plugging it in again.» with «Try again»;
- a path that does not exist: «"C:\Progetti" not found. It may have been moved or renamed.» with «Choose a folder…»;
- a path that is not valid (command line): «Invalid path "…". It needs a drive letter or \\server\share.» with
  «Choose a folder…»;
- a network path that does not answer: the error inside its dialog, which «Analyze» checks again (§ 6.17);
- a folder the user's rights cannot read: the tab opens and says why (`folder-lock`, «"System Volume Information" not
  readable with your rights.»), with «Analyze all of C: (asks permission)» — the drive's index reads it, then the
  folder is shown there — and «Close the tab».

The full path and Windows' message go to the log, never into the sentence (§ 6.14).

## 12. Tests before the code relies on them

Spikes and measurements, each a card, each with a clear «passes if». The design waits on 1, 2 and 6;
the rest is checked in the Kit as the components are built.

| # | Test | How | Passes if |
| --- | --- | --- | --- |
| 1 | **Own title bar with tabs** in Slint on Windows 10 and 11 | a spike window with `no-frame`, our caption buttons, tabs, drag area; resize edges; `crates/platform` handles `WM_NCHITTEST` (Snap Layouts on the maximize button) | drag and double-click to maximize, Snap Layouts flyout on Windows 11, Aero Snap, resize from every edge, Alt+Space menu, no flicker at 100–200 % DPI and across two monitors, dark / light |
| 2 | **Memory with several drives** | step 3's engine: C: + D: + a USB drive scanned together, peak and steady memory with `diskdome-cli` | the total of the open models stays within the limit we set (proposal: 2.5 GB), or the release policy of § 2.1 (Drive tabs › Memory) is needed |
| 3 | **Live updates on several drives** | USN journal readers on 2–3 volumes, idle for 10 min, then a burst of 100 000 file changes (`npm install`) | idle CPU ≈ 0 %, the burst applied within 1 s, no missed change |
| 4 | **Map styles in the CPU renderer** (done 2026-11-24: redraw 0.4–1.9 ms, Cushion the slowest) | each style at 1920 × 1080 with 50 000 rectangles, release build | redraw ≤ 16 ms per style (gradients per rectangle are the costliest) |
| 5 | **Free space values** | `GetDiskFreeSpaceExW` on NTFS, exFAT, a network share with quotas | used + free = capacity within 1 %, the quota case explained in the tooltip |
| 6 | **People test** | the mockup's «Map» and «Both» views, then Overview, Rings and «Colours: Age», shown to 3 people who never used a disk analyzer: «what takes the most space? where is it? what haven't you touched in years?» | they answer in < 30 s without help; the view and style they find clearest becomes the default |
| 7 | **Text and digits** (done: software renderer 2026-11-25, Segoe UI 400 / 700 2026-11-26, `docs/slint.md` › Typography) | the Kit's «Text and digits» section at 12–13 px with Segoe UI and Segoe UI Variable, femtovg, Skia and software | digits tabular, text crisp (owner's eye) |
| 8 | **Slint menus and tooltips** (done 2026-11-26: the menu cannot take the tokens; the tooltip can, with our content, but not its keyboard behaviour; both ours, decision 11) | `ContextMenuArea`, `Menu`, `Tooltip` with our tokens, off screen (a throwaway spike, removed) | they take our colours, radii and sizes; otherwise ours (`crates/dome-ui/ui/components/menu/menu.slint`, `crates/dome-ui/ui/components/tooltip/tooltip.slint`) |
| 9 | **Contrast of every theme and palette** | the automatic test of `docs/slint.md` › Automatic checks, extended to the Soft / Vivid palettes and the age ramp | every pair of `docs/slint.md` › Accessibility and languages passes |
| 10 | **Map names** (placement done 2026-11-24: ≤ 0.05 ms; Slint's drawing of 700 names still to check) | placement in Rust on 50 000 rectangles at 1920 × 1080 with «All»; Slint draws 700 names over the image while the window is resized | placement ≤ 2 ms (release); resizing stays smooth (≥ 60 fps); otherwise «All» is dropped and «Many» capped lower |
| 11 | **Windows' own tools** | each button of «Windows' space» (§ 4.5) on Windows 10 and 11, as a standard user | the right tool opens; DiskDome never elevates (a tool that needs it shows its own UAC prompt) |
| 12 | **Dates and allocated sizes from the MFT** | step 3's reader: last-modified date, allocated size, compressed and sparse flags, link count for 1 000 sample files | equal to what Explorer's Properties shows; the age buckets and the «lost space» tiles add up to the drive's numbers |
| 13 | **The new per-entry fields** (done 2026-11-24: 61.5 bytes per entry, peak 0.89 GB) | allocated size, modified time, attributes, owner and flags added to the model, `diskdome-cli` on the reference drive | the targets of `docs/architecture.md` § Performance targets still met; the numbers in the PR |
| 14 | **Saved summaries** | write and read a summary of the reference drive; compare two (`diskdome-cli summary`, `summary-compare`) | ≤ 3 MB, written in < 200 ms after the scan, read in < 100 ms at launch |
| 15 | **Narrator** | the Kit's components and the table, map and charts with Narrator on Windows 11; announcements of a finished scan and of an error | every element of `docs/slint.md` › Accessibility and languages read as written; announcements without moving the focus, or a fallback (a hidden live text) |
| 16 | **Drive removed** | unplug a USB drive during an MFT scan, a folder walk and a move | the scan stops cleanly with the info bar of § 6.14, the model stays readable, no file action half-done without a report |
| 17 | **Long paths** | open, rename, move and delete files with paths over 260 characters | every action works through long-path APIs; File Explorer's limit is reported as in § 6.14 |
