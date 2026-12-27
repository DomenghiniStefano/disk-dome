# Design questions

Open design questions for the designer: the app does today (or, for a screen not built yet, the spec plans) what each entry says under «Now», so answer only where you disagree; sizes are logical pixels, «a / b» is normal / compact density (dark / light theme for colours), and an entry with no other option is a value to confirm or change.

## Checkbox, Radio, Switch

- **Q1. Checkbox: what fills an empty box at rest?** Now: nothing, it is transparent. Other option: the text field's fill (`field`). PM pick: keep; Windows 11's empty box is nearly clear, a box on a selected row takes the row's fill, and the `line-strong` edge already passes 3:1.
- **Q2. Switch: does the track need a border when off?** Now: `control` fill with a `line-strong` border when off; on, the border is the `accent` fill. Other option: no border. PM pick: change; the fill alone is under 3:1 on the background (`docs/slint.md` › Accessibility and languages, WCAG 1.4.11), and Windows 11 draws a strong outline when off.
- **Q3. Checkbox, Radio, Switch: where does the focus ring go?** Now: around the mark only (as Radix). Other option: around the whole row (as Windows). PM pick: keep; radio rows sit 0 apart, so a ring around the row would overlap the next label.
- **Q4. Switch: which side is the label on by default?** Now: right. Other option: left, with the switch at the row's end, in settings. PM pick: keep; settings rows put their label on the left themselves (`left` exists).
- **Q5. Checkbox, Radio, Switch: what happens to a long label?** Now: all three wrap onto more lines beside the mark (`wrap: word` by default); a screen that wants one line sets `wrap: none`, cut with «…», the full text in a tooltip. Other option: one line everywhere, cut. PM pick: change; a wrap only happens when the layout is narrower than the label, and a cut sentence in a dialog or Settings hides its meaning behind a tooltip; Windows' CheckBox and RadioButton wrap.
- **Q6. Checkbox: how large is the check inside the box?** Now: `checkbox-check` 12 (the box is 14). PM pick: keep, in proportion with Windows 11's glyph.
- **Q7. Checkbox: how long is the «partly checked» bar?** Now: `checkbox-bar-w` 8. PM pick: keep, in proportion with Windows 11's glyph.
- **Q8. Radio: how large is the dot of the chosen button?** Now: `radio-dot` 6, the menu's radio item's dot too. PM pick: keep, in proportion with Windows 11's glyph.
- **Q9. Checkbox, Radio, Switch: how tall is a row, so it is easy to hit?** Now: `choice-h` 24 / 20 (a small control). PM pick: keep; a small control's height, easy to hit.
- **Q10. Radio: what gap between the buttons of a horizontal group?** Now: `choice-gap-x` 16. PM pick: keep; each label stays visibly with its own circle.

## TextField

- **Q11. TextField: does hovering change it?** Now: the edge turns `line-strong`, the fill stays. Other option: a lighter fill.
  PM pick: Windows' text box answers hover, and on a dense dark screen it says the box is editable; the edge alone keeps it subtle and moves nothing. The SearchField does the same.
- **Q12. TextField: with an error, is the help text still shown?** Now: yes, help first and the error under it. Other option: the error replaces the help.
  PM pick: keep; the help still says what to type while the error says what is wrong (shadcn's order).
- **Q13. TextField: is room kept for the error line?** Now: no, the line appears and moves what is below. Other option: reserve the space.
  PM pick: keep; a reserved line leaves an empty band under every valid field, and errors come from the user's own action.
- **Q14. TextField: should it have a required mark and a built-in clear «x»?** Now: neither. Other option: add them.
  PM pick: keep; DiskDome's forms have one or two fields, all needed, and clearing is the SearchField's job.
- **Q15. TextField: how wide is a field when the layout sets no width, and how narrow can it get?** Now: `field-w` 240, `field-w-min` 80; in a dialog it fills its column.
  PM pick: keep; 240 holds the start of a Windows path or a 30 % longer Italian name, 80 still shows «2048 MB».
- **Q16. TextField: what gap between label, box and help or error message?** Now: `field-gap` 4.
  PM pick: keep; the label is `body` and the help `caption`, so the three read as one group.
- **Q107. TextField: how tall is a `small` field, for a rename in a table row?** Now: `control-sm` 24 / 20, 2 px taller than a row (22 / 18), which it overlaps by 1 px above and below. Other option: a fourth `ControlSize` step as tall as the row.
  PM pick: keep the one `ControlSize` ladder; Explorer's rename box also stands out of its row.
- **Q120. Settings row (FormRow): where does the label sit beside its control, and where does its description go?** Now: the label in a `form-label-w` 150 column, `label-gap` 6 before the control, level with the control's first line (`anchor-height`, a `control` tall by default) even beside a tall control; a description wraps under the label in `caption`, inside the column. Other option: the description under the control, as macOS' settings.
  PM pick: keep; Windows 11's settings rows keep the title and its description together on the left, and the controls line up in one column.
- **Q122. TextField: where does an error go when there is no room for its line (a rename in a table row)?** Now: in a bubble under the box, lined up with its start, as the SearchField's error: at once while the field has the focus, after the tooltip delay on hover. Other option: an `InfoBar` under the row.
  PM pick: keep; Explorer shows a rename's error the same way, the row keeps its height, and one bubble serves both fields.

## Select

- **Q17. Select: what colour is the placeholder?** Now: `ink-muted`, its chevron (and icon) with it; a chosen value is `ink`. Other option: the same as a chosen value.
  PM pick: Windows and shadcn draw it secondary: a placeholder like a value reads as a choice made.
- **Q18. Select: how wide is it by default?** Now: as wide as its longest item, so it never moves. Other option: as wide as the chosen item.
  PM pick: keep; nothing jumps when the value changes, as Windows. The Combobox fills its column instead.
- **Q19. Select: do the arrow keys stop at the ends of the list?** Now: yes (as Radix). Other option: wrap around, as menus.
  PM pick: keep; Windows' combo box and Radix both stop.
- **Q20. Select: how wide is the open list?** Now: never narrower than the Select, then as wide as its rows need, with no floor. Other option: exactly as wide as the Select.
  PM pick: Windows and Radix take the trigger's width as the minimum; a narrow «GB / GiB» select gets a list its own size, not a 200 px slab. Menus keep `menu-min`.
- **Q21. Select: do up and down on a closed Select change the value?** Now: yes, as Windows (Alt+↓, Alt+↑, F4, Enter and Space open the list; F4, Alt+↓ and Alt+↑ in the open list close it on the highlighted item). Other option: open the list, as Radix.
  PM pick: keep; it is Windows' combo box.

## Tabs

- **Q22. Tabs: what happens to tabs that do not fit?** Now: labels stay whole; the strip slides to keep the current tab in view, a fade marks the hidden side, and a «⋯» menu lists every tab (`TabOverflow.menu`). Other option: shrink down to `tab-min-w` 40 and cut the labels with «…» (`shrink`, still available where a screen asks).
  PM pick: a label cut to one letter and «…» says nothing (the Italian sections); Windows keeps tab labels whole and sends the rest to a menu.
- **Q23. Tabs: how wide is the underline of the current tab?** Now: as wide as the text, `tab-indicator` 2 thick, in `accent`, inside the bar's bottom. Other option: as wide as the whole tab.
  PM pick: as WinUI top navigation, and it matches the text it marks.
- **Q24. Tabs: what shows on hover?** Now: a `hover` fill. Other option: only darker text.
  PM pick: a fill is easier to see under the pointer than darker text alone.
- **Q25. Tabs: where is the focus ring?** Now: inside the tab, `focus-gap` + `border-focus` in from its edges, its bottom edge ending above the current tab's mark, which stays in view under it. Other option: outside, reaching 3 past its edge.
  PM pick: a tab is as tall as its bar, so a ring outside reaches into the content below, which covers it; the drive tabs draw it inside too. Above the mark, as WinUI's pill under its focus rectangle: with automatic activation the focused tab is the current one, and a ring over the mark hid «where you are» from keyboard users.
- **Q26. Tabs: how much room on each side of a label?** Now: `tab-pad-x` 10.
  PM pick: a button's padding, so a tab and a button beside it line up their words.

## Badge, Chip, Breadcrumb, Key caps, Segmented control

- **Q27. Badge: which text style?** Now: `caption`. Other option: `caption-strong`. PM pick: keep; badges sit beside body text, and 700 at 12 px would shout.
- **Q28. Badge: what gap between icon and text?** Now: `badge-gap` 2. PM pick: keep; Lucide's own margin at 12 px adds about 2, so the visible gap is already about 4.
- **Q29. Filter chip: what colour is its text?** Now: `ink`. Other option: `ink-muted`. PM pick: keep; a filter chip states an active filter, which has to read at a glance.
- **Q30. Chip: how much room on each side?** Now: `chip-pad-x` 8. PM pick: keep; the same as a list item at the same density.
- **Q31. Chip: how narrow before the label is cut with «…»?** Now: `chip-min-w` 48. PM pick: keep; about four characters and «…».
- **Q109. Saved filter chip: where do its rename and remove actions go?** Now: at rest the chip hugs its name; under the pointer or the keyboard focus the `pencil` and the `x` come over the end of the name, cut under them with «…» as a browser tab's title, so the chip keeps its width and the filter bar never shifts. Other options: room kept for the hidden actions (an empty band at rest); the actions always shown.
  PM pick: no empty band (the owner's rule), nothing moves under the pointer, and the full name is still in the tooltip.
- **Q135. Chip: does it stay hovered while the pointer is on its `x` or `pencil`?** Now: yes, the chip keeps `control-hover` (or its veil) and the action shows its own hover inside it; the chip's tooltip keeps quiet so the action's speaks. Other option: the chip back at rest under its actions, as before.
  PM pick: the pointer is still on the chip, as a Windows tab under its close button, MUI's deletable chip and our fields' end controls (`FieldFrame`); one pointer area gives one hover.
- **Q108. Filter bar: how does the keyboard go through the chips?** Now: the chips are one Tab stop (a `ChipGroup`): ← → between them, Del removes the focused one and the keys go to the chip in its place, or the one before after the last. Other option: each chip its own Tab stop, as the bar was.
  PM pick: one stop, as Radix's toggle group and Windows' toolbars: with seven filters Tab no longer walks seven chips to reach «Clear filters», and after a Delete the keys stay in the bar.
- **Q32. Breadcrumb: can the last level be clicked?** Now: no, it is where you are. Other option: clickable.
  PM pick: where you are is not a link, as shadcn's BreadcrumbPage and Explorer.
- **Q33. Breadcrumb: which levels fold into «…» when the path does not fit?** Now: the middle ones; in the map header, those from the start. Other option: always fold from the start.
  PM pick: the middle keeps both ends readable; the map header folds from the start to keep the deepest levels; too narrow for the first segment, the middle fold gives it up too.
- **Q34. Breadcrumb: how much room on each side of a segment?** Now: `breadcrumb-pad-x` 4.
  PM pick: compact and data-dense, room enough for the hover fill.
- **Q35. Breadcrumb: how narrow can the last segment get before it is cut?** Now: `breadcrumb-min-w` 48.
  PM pick: 48 still shows a short name; the breadcrumb asks at least «…», a separator and 48, so it never draws past its box.
- **Q36. Key caps: how tall is a key?** Now: `kbd-h` 18, at least as wide as tall. PM pick: keep; it fits a 22 row and a menu line.
- **Q37. Key caps: what gap between the keys of a shortcut?** Now: `kbd-gap` 4. PM pick: keep, as shadcn.
- **Q38. Segmented control: what gap between its frame and the chosen segment?** Now: `segment-inset` 2. PM pick: keep; the even gap of the nested corners reads well at 24 and 28.
- **Q39. Segmented control: how narrow can a text segment get before it is cut with «…»?** Now: `segment-min-w` 40. PM pick: keep; the cut label is still recognisable, and the tooltip says it whole.

## Dialog

- **Q40. Dialog: is there a close «x» in the corner?** Now: no (as Windows). Other option: yes (as Radix).
  PM pick: keep; Windows' dialogs and message boxes have none, and Esc and «Cancel» are always there.
- **Q41. Dialog: what has the focus when it opens?** Now: the default button (as Windows). Other option: the first control.
  PM pick: keep for confirmations («Cancel» is the default of every irreversible one, so Enter is safe); forms use `DialogFocus.first`.
- **Q42. Dialog: what colour is the description?** Now: `ink`. Other option: muted.
  PM pick: keep; it carries the consequence («You won't be able to recover them»), which must not look secondary.
- **Q43. Dialog: is the title bar locked while a dialog is open?** Now: locked: the drive tabs, «+» and the title bar's menus take no pointer and no key while a dialog is open (the `Modal` global counts them); the caption buttons stay, and Close answers the dialog opened last as its Esc would, so the window closes only from a screen with no question open. Other option: the title bar stays active.
  PM pick: as now; Windows disables the owner of a modal, and a click on another drive would change the screen behind a delete question. Close cancelling the dialog keeps a pending answer from being lost by surprise; Alt+F4 and the taskbar still close the window.
- **Q44. Dialog: how far does it stay inside the window?** Now: `dialog-margin` 16; a taller body scrolls.
  PM pick: keep; at 960 × 600 a large dialog keeps clear room on both sides.
- **Q45. Dialog: what gap between the footer buttons?** Now: `dialog-button-gap` 8.
  PM pick: keep; Windows' dialogs use 8.
- **Q114. Dialog: how does a screen give a dialog the size the spec fixes (Settings 780 × 560, the shortcuts 780 wide, About 560 wide)?** Now: `fixed-width` and `fixed-height` on the Dialog, from the tokens `dialog-settings-w` 780, `dialog-settings-h` 560, `dialog-about-w` 560 and `dialog-about-h` 480; still `dialog-margin` inside a smaller window. Other option: more `DialogSize` steps.
  PM pick: as now; three sizes cover the confirmations, and a step used by one dialog only would be a size in name only. About's height 480 is a pick (the spec gives none): its three tabs keep one height, so switching tab moves no button, and it fits the smallest window. Confidence: lean.
- **Q115. Dialog: how does a body reach the panel's edges (Settings' side column, About's tabs)?** Now: `body-layout: DialogBodyLayout.flush`: the body fills the panel inside its edge, with no padding and no scroll of its own, and its content scrolls its own parts; the default `padded` keeps `dialog-pad` and scrolls a tall body. Other option: a negative margin in the screen.
  PM pick: as now; one switch, and the screen never restyles the dialog (rule of `docs/slint.md` › Components). Confidence: sure.
- **Q116. Dialog: can a dialog hide its title row?** Now: `title-shown: false` (Settings, whose side column says where you are); the title still names the dialog for screen readers. Other option: always a title row.
  PM pick: as now; § 6.10 draws Settings without a title row, and a row repeating «Settings» above the column would be an empty band. Confidence: lean.
- **Q117. Dialog: how does a field sit in the title row (the shortcuts' search)?** Now: `search-placeholder` puts a SearchField at the row's end, `search-w` 320 wide, its text in `search-text`; with `DialogFocus.first` it takes the focus on opening. Other option: a free slot in the title row.
  PM pick: as now; Slint gives a component one place for children (the body), and the only title-row control the spec has is a search. A second kind of control would add its own switch. Confidence: lean.
- **Q118. Dialog: what goes at the start of the footer (Settings' «Restore the defaults…», a note)?** Now: `start-actions` at the left, a muted `footer-note` that wraps in the room between them and the actions; stacked under the note, in Tab order, when they do not fit side by side. A start action with `keep-open` leaves the dialog open (it asks again in place). Other option: a free slot.
  PM pick: as now; Windows and shadcn put a secondary action at the footer's start, and data keeps the footer's order, focus and stacking in one place. Confidence: lean.
- **Q119. Dialog: how does a flush dialog's footer look?** Now: a bar `dialog-bar` 48 tall over a `line`, the buttons in its middle (`space-8` above and below) and `dialog-pad` in from the sides. Other option: the padded footer, without the line.
  PM pick: as now; a flush body runs to the edge, so the line separates it from the buttons as Windows 11's dialog command bar does, and 48 is a 32 button with 8 around it. Confidence: lean.

## InfoBar and Toast

- **Q46. InfoBar, Toast: which icon means «done»?** Now: `circle-check`.
  PM pick: change: the other kinds are framed glyphs (`info`, `circle-alert`, `triangle-alert`), Windows' InfoBar success is a check in a circle, and a bare `check` reads as a ticked checkbox.
- **Q47. InfoBar, Toast: are these the right words for the screen reader to say for each kind?** Now: «Information», «Warning», «Error», «Done» (in the app's language).
  PM pick: keep: the four words name the kind the icon and colour show, in both languages.
- **Q48. InfoBar: can it be closed by default?** Now: no. Other option: yes.
  PM pick: keep: most bars state a lasting condition, not a passing message.
- **Q49. InfoBar: should it keep its optional title?** Now: yes, in bold before the text. Other option: remove it.
  PM pick: keep: the title is optional and costs nothing when absent.
- **Q50. InfoBar: how much room on each side?** Now: `info-bar-pad-x` 8 / 6 (the panels' padding).
  PM pick: keep: the panels' padding, so a bar lines up with what is under it.
- **Q51. Toast: is it fine that its shadow reaches 4 into the status bar?** Now: yes. Other option: raise the toast.
  PM pick: keep: the shadow is the toast's own elevation, and raising it would leave a band.
- **Q52. Toast: how much inner padding?** Now: `toast-pad-x` 10, `toast-pad-y` 6.
  PM pick: keep: compact and on the 2 px grid.
- **Q53. Toast: what gap between the text and the row of actions under it?** Now: `toast-gap` 2.
  PM pick: keep: the actions belong to the text above them.
- **Q54. Toast: how much room on each side of those actions?** Now: `link` buttons with `button-pad-x-link` 4, tighter than a button so their words line up with the text.
  PM pick: keep: link buttons line up with the text.

## ProgressBar and UsageBar

- **Q55. ProgressBar, UsageBar: what is the default maximum?** Now: 100. Other option: 1.
  PM pick: keep: Radix's default, and the percentage a screen reader says reads directly.
- **Q56. ProgressBar, UsageBar: what does the screen reader say?** Now: the percentage of the maximum, rounded («62 %»), or the text a screen gives.
  PM pick: change: WCAG and Narrator expect «62 percent», not a raw float or a twelve-digit byte count.
- **Q57. UsageBar: how is a drive above 90% full shown?** Now: the colour (`warning`) and the words «almost full» after what the screen reader says; the numbers stay beside the bar.
  PM pick: change: never colour alone (`docs/slint.md` › Colour); the numbers beside the bar do not say «too full». DriveCard's own «Almost full» text line is the frame stream's.
- **Q110. ProgressBar: how does a paused or failed bar look?** Now: the fill turns `warning` (paused) or `danger` (failed), and a screen reader hears «Paused» or «Error»; a bar of unknown length stops its sweep and fills its whole track in that colour. Other option: the unknown-length bar keeps its segment, standing still at the start.

## Option cards, Empty state, Card

- **Q58. Option card: where does the badge go?** Now: right after the title. Other option: bottom right. PM pick: keep; it is read with the name.
- **Q59. Option card: does it show the radio circle?** Now: yes. Other option: no, the edge and fill alone say the choice. PM pick: keep; Windows users read «one of these» from the circle at once (a `tile` card has none, its picture is the card).
- **Q60. Option card: what fills on hover and press?** Now: `hover` and `control-pressed`; a chosen card keeps `accent-soft`. PM pick: keep; a click on a chosen card does nothing.
- **Q61. Option card: what gap between cards?** Now: `option-card-gap` 8. PM pick: keep.
- **Q62. Option card: what gap between title and description?** Now: `option-card-text-gap` 2. PM pick: keep; the title and its description stay one block.
- **Q63. Option card: how wide does a card ask to be?** Now: `option-card-w` 240; side by side the cards share the row equally. PM pick: keep; three cards fit a 720 row.
- **Q64. Empty state: which button style for its action?** Now: a large secondary button; a screen's main action uses the 40-tall primary one.
  PM pick: keep: a large secondary action fits an empty area without competing with a screen's primary.
- **Q65. Empty state: what gap between icon, title, description and content?** Now: `empty-gap` 8.
  PM pick: keep: the toolbar groups' gap, one rhythm.
- **Q66. Empty state: where does its text wrap?** Now: `empty-w` 400 (a small dialog's width).
  PM pick: keep: a small dialog's width keeps lines short.
- **Q104. Empty state: how does the icon on a filled square look (`media: icon`, shadcn's `EmptyMedia`)?** Now: the 32 icon in `ink-muted` on a `control` square, `empty-media-pad` 8 around it (48 in all, as shadcn's 8 around its icon), `radius-card` 4; the plain icon in `ink-faint` stays the default. Other option: the icon in `ink` (shadcn's foreground).
  PM pick: keep: `ink` would compete with the title.
- **Q113. Empty state: how do two actions stand in an area narrower than both side by side (the side panel)?** Now: one under the other, `group-gap` 8 apart, each centred and as wide as its own label. Other option: both as wide as the wider one.
- **Q67. Card: what gap between header and content, and between blocks?** Now: `card-gap` 8.
  PM pick: keep: the toolbar groups' gap, one rhythm.

## Splitter, ToolBar, StatusBar, Side panel

- **Q68. Splitter: what does Enter do?** Now: puts it back at its starting position. Other option: close a panel (the web accessibility pattern).
  PM pick: keep: Explorer's splitters have no key at all, and restoring is safer than hiding a pane by surprise.
- **Q69. Splitter: how far does an arrow key move it?** Now: `splitter-step` 16.
  PM pick: keep: two table rows' worth of a step is fine on a desktop.
- **Q111. Splitter: what does Esc do during a drag?** Now: puts the line back where the drag started (a side panel the drag closed opens again), and the rest of that drag does nothing, as Windows' own drags. Other option: Esc does nothing and the drag goes on.
- **Q70. ToolBar: where is the app menu?** Now: in the same «⋯» as the items that do not fit. Other option: two separate buttons.
  PM pick: one «⋯» as WinUI CommandBar's «More», now the bar's last button.
- **Q106. Main toolbar: does Back show its word?** Now: icon only (`arrow-left`), its name and «Alt+←» in its tooltip and for screen readers. Other option: the arrow and «Back».
  PM pick: § 2.1's anatomy draws it as an icon button, like Settings, and at 960 the word takes room the search field needs.
- **Q71. ToolBar, StatusBar, panel header: do the bars draw their own border?** Now: no, the screen does. Other option: yes.
  PM pick: the screen draws the line, so stacked bars never draw a double one.
- **Q72. StatusBar: how much room on each side of a separator?** Now: `statusbar-gap` 4.
  PM pick: compact and data-dense, as the toolbar's half group gap.
- **Q73. StatusBar: how much room on each side of an item, for its hover fill?** Now: `statusbar-pad-x` 4.
  PM pick: room for the hover fill and no more.
- **Q74. StatusBar: how narrow can a text get before it is cut with «…»?** Now: `statusbar-item-min-w` 48.
  PM pick: 48 still shows a word.
- **Q75. Side panel: how wide are the «%» and «Files» columns?** Now: `side-panel-figure-w` 56.

## Menus and popups

- **Q76. Menus and popups: what gap between a popup and the button that opened it?** Now: `popup-gap` 4.
  PM pick: keep; Windows' flyouts sit a few pixels off, and 4 separates without detaching.
- **Q77. Menu: what are the corners of the highlighted item?** Now: `radius-item` 2.
  PM pick: keep; square radii are the system's, and 2 inside the frame's 4 reads concentric.
- **Q78. Menu: how large is the dot of a radio item?** Now: `radio-dot` 6.
  PM pick: keep; Windows 11 menus draw a bullet about 6 across, and it matches the Radio's.
- **Q136. Popup: where does the scroll bar of a tall content go?** Now: in the middle of the panel's `card-pad`, as a dialog's bar in its padding. Other option: over the content's right edge, as a menu's (whose rows keep a padding there).
  PM pick: a popup's free content (a button, a field) runs to its right edge; a bar over it would cover the controls.
- **Q137. Running operations popup: what is its padding, and what scrolls?** Now: the `Popup`'s own `card-pad` (10) around «Running», the rows and the closing sentence, which scroll together when taller than the room. Other option: the earlier look, the menu's padding plus the rows' own (12), with only the rows scrolling between a fixed title and sentence.
  PM pick: one popup look for every status-bar popup, as Radix's Popover; the popup only scrolls with a dozen operations running, where the title scrolling away costs nothing.

## Table

- **Q121. Table: does a click elsewhere confirm or cancel a rename?** Now: it cancels, as Esc and any scroll do; only Enter renames. Other option: it confirms, as Explorer.
  PM pick: cancel: a file is never renamed by surprise (`CLAUDE.md`, rule 3), and a click elsewhere is often a slip. Explorer confirms; DiskDome acts on whole drives, where a wrong name costs more.
- **Q79. Table: what gap between a sorted column's label and its arrow?** Now: `table-sort-gap` 4.
  PM pick: keep: one 4 px step keeps every part of a row on the same rhythm, as Explorer's details view.
- **Q80. Table: how far must the pointer move before a press on a header (or a drive tab) becomes a drag?** Now: `drag-start` 4.
  PM pick: Windows' own drag threshold (`SM_CXDRAG`).
- **Q81. Table: what gap between a size's number and its unit?** Now: `table-unit-gap` 4.
  PM pick: keep: one 4 px step, the row's rhythm.
- **Q82. Table: what gap between chevron, icon, name and badges?** Now: `table-name-gap` 4.
  PM pick: keep: one 4 px step, the row's rhythm.
- **Q83. Table: what gap between a percent bar and its number?** Now: `table-bar-gap` 4.
  PM pick: keep: one 4 px step, the row's rhythm.

## Scroll bar

- **Q84. Scroll bar: how short can the thumb get on very long content?** Now: `scroll-thumb-min` 24.
  PM pick: keep: still easy to hit on 14 million rows.
- **Q85. Scroll bar: how large is the arrow triangle?** Now: `scroll-arrow` 6.
  PM pick: keep: readable at 2 px stroke on the software renderer.
- **Q86. Scroll bar: how far does an arrow move the content?** Now: `scroll-step`, one table row (22 / 18).
  PM pick: keep: one row per arrow, as Windows.

## Size

- **Q87. Controls inside a tab bar: how tall in compact density?** Now: `bar-control` 22 / 20.
  PM pick: the tab bar's controls fit its height in both densities.
- **Q88. Waiting ring: how much of the circle is its arc when progress is unknown?** Now: `ring-busy-sweep` 0.25 (a quarter).
- **Q89. Title bar: how wide are the window buttons and their glyphs?** Now: `caption-button-w` 46 (as Windows), `caption-glyph` 10.
  PM pick: Windows 11's own caption buttons (`CaptionButtons`).

## Motion

- **Q90. Waiting ring: how long is one turn?** Now: `spin` 1000 ms; with reduced motion it stays still.
- **Q91. Scroll bar: how long does it stay after scrolling stops?** Now: `scrollbar-linger` 1000 ms.
  PM pick: keep: Windows 11's overlay bar.
- **Q92. Scroll bar: when does a held arrow or track start repeating, and how fast?** Now: `repeat-delay` 400 ms, `repeat-interval` 50 ms.
  PM pick: keep: Windows' key-repeat feel.
- **Q93. Tooltip: within what time after one closes does the next open without waiting?** Now: `tooltip-skip` 300 ms.
  PM pick: keep; Radix's value, and it keeps tooltips from flickering across a toolbar.
- **Q94. Menu: how long does the pointer rest on an item before its submenu opens?** Now: `submenu-delay` 400 ms (Windows' default).
  PM pick: keep; Windows' own menu delay.
- **Q95. Menu, Select: after what pause does typing start a new search?** Now: `typeahead-reset` 1000 ms.
  PM pick: keep; Windows' and Radix's value.

## Theme

- **Q96. Title bar: what colour is its ground?** Now: `frame` `#0a0b0d` / `#d3d5d8`, a step deeper than the background.
  PM pick: a step deeper than the background, so the bar reads as the window's frame around the tabs.
- **Q97. Title bar: what colour is the close button on hover?** Now: `caption-close` `#c42b1c` (Windows' red) with a white glyph.
  PM pick: Windows' own red; users read it as Close.
- **Q105. Title bar: what colour is the close button pressed?** Now: `caption-close-pressed`, Windows' red at 90 % over the title bar flattened to an opaque colour (about `#b1281a` / `#c53c2f`), the glyph still white. Other option: the hover red, no pressed look.
  PM pick: Windows 11's own pressed close; the other caption buttons step from hover to pressed, so Close answers a press too.
- **Q98. Danger button: what are the hover and pressed fills?** Now: `danger-hover` `#f8837e` / `#9f1f1e`, `danger-pressed` `#e85a54` / `#8c1b1a`.
- **Q99. Scroll bar: does a track appear when it widens?** Now: yes, a faint `scroll-track` (`ink` at 8 %, as the `hover` fill) while the bar is widened; none at rest.
  PM pick: change: Windows 11's expanded overlay bar shows its track, and with `track-click: page` the user sees the area a press pages through.

## Data colours

- **Q100. Soft and Vivid palettes: are these the right strengths?** Now: every palette shows the standard colours; the plan is Soft = each colour 42% toward its own grey and Vivid = 30% away from it, with the same brightness.

## Map and screens

- **Q101. Map names, «Few»: how large must a rectangle be to get a name?** Now: 72 × 30 (name and size), at most 64 names; a dense map shows about 6 to 12. Other option: names alone from 36 × 15, still at most 64, or another threshold.
  PM pick: keep: «Few» stays quiet, and «Many» is the default anyway.
- **Q112. Map: how does the keyboard cursor look when Ctrl+arrow moves it off the selection?** Now: the focus ring (`border-focus` 2 in `focus`) `focus-gap` 1 outside the cursor's rectangle, shown while the keys are in use; the map's own focus frame hides while there is a cursor. Space selects the cursor's rectangle, Ctrl+Space adds or removes it. Other option: a dashed outline, as Explorer's focus rectangle.
- **Q130. Map names at 125 % or 150 %: are the sizes of § 4.4 «Names» logical or physical pixels?** Now: logical: at 150 % a name and size needs a 108 × 45 rectangle (72 × 30 at 100 %) and the text is 1.5 times larger, so a map of the same physical size shows fewer names; the caps (64 / 260 / 700) do not change. Other option: keep the thresholds in physical pixels, which gives as many names as at 100 % but cuts their text.
  PM pick: logical (sure): a name must read whole at every scale, and Windows scales text and its room together.
- **Q131. Map: how does a name on a rectangle the highlight dims look?** Now: it fades with its rectangle by the same `Opacity.dimmed` (0.30), text and folder icon as one piece, so it still reads where it is but does not compete with the highlighted files. Other options: hide those names, which frees nothing (the rectangles stay) and loses where things are; keep them at full strength, which makes dimmed rectangles look highlighted.
  PM pick: fade with the map (sure): one signal for «not part of the highlight», the one the rectangles already carry.
- **Q102. Activity: what does it show right after opening, before anything has changed?** Now: the plan has an empty state only for paused live updates. Other option: an empty state that explains the view.

## Chosen, tell us if you disagree

- **Q103. Drive tabs: how does the current tab stand out?** Its fill and the hover fill barely differ (1.04:1 dark, 1.11:1 light). Chosen: a 2 px `accent` line under the current tab only (9.00:1 dark, 3.43:1 light), over its `bg` fill. Other options: a lighter fill for the current tab; a `line` border on three sides.
  PM pick: the mark reads clearly in both themes, the fills alone do not.
