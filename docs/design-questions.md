# Design questions

Open design questions for the designer: the app does today (or, for a screen not built yet, the spec plans) what each entry says under «Now», so answer only where you disagree; sizes are logical pixels, «a / b» is normal / compact density (dark / light theme for colours), and an entry with no other option is a value to confirm or change.

## Checkbox, Radio, Switch

- **Q1. Checkbox: what fills an empty box at rest?** Now: nothing, it is transparent. Other option: the text field's fill (`field`).
- **Q2. Switch: does the track need a border when off?** Now: `control` fill without a border, under 3:1 contrast on the background. Other option: a `line-strong` border.
- **Q3. Checkbox, Radio, Switch: where does the focus ring go?** Now: around the mark only (as Radix). Other option: around the whole row (as Windows).
- **Q4. Switch: which side is the label on by default?** Now: right. Other option: left, with the switch at the row's end, in settings.
- **Q5. Checkbox, Radio, Switch: what happens to a long label?** Now: one line, cut with «…», the full text in a tooltip. Other option: wrap onto more lines (already possible where a screen asks).
- **Q6. Checkbox: how large is the check inside the box?** Now: `checkbox-check` 12 (the box is 14).
- **Q7. Checkbox: how long is the «partly checked» bar?** Now: `checkbox-bar-w` 8.
- **Q8. Radio: how large is the dot of the chosen button?** Now: `radio-dot` 6, the menu's radio item's dot too.
- **Q9. Checkbox, Radio, Switch: how tall is a row, so it is easy to hit?** Now: `choice-h` 24 / 20 (a small control).
- **Q10. Radio: what gap between the buttons of a horizontal group?** Now: `choice-gap-x` 16.

## TextField

- **Q11. TextField: does hovering change it?** Now: no. Other option: a lighter fill.
- **Q12. TextField: with an error, is the help text still shown?** Now: yes, help first and the error under it. Other option: the error replaces the help.
- **Q13. TextField: is room kept for the error line?** Now: no, the line appears and moves what is below. Other option: reserve the space.
- **Q14. TextField: should it have a required mark and a built-in clear «x»?** Now: neither. Other option: add them.
- **Q15. TextField: how wide is a field when the layout sets no width, and how narrow can it get?** Now: `field-w` 240, `field-w-min` 80; in a dialog it fills its column.
- **Q16. TextField: what gap between label, box and help or error message?** Now: `field-gap` 4.

## Select

- **Q17. Select: what colour is the placeholder?** Now: the same as a chosen value. Other option: muted.
- **Q18. Select: how wide is it by default?** Now: as wide as its longest item, so it never moves. Other option: as wide as the chosen item.
- **Q19. Select: do the arrow keys stop at the ends of the list?** Now: yes (as Radix). Other option: wrap around, as menus.
- **Q20. Select: how wide is the open list?** Now: never narrower than the Select, and at least 200 (`menu-min`). Other option: exactly as wide as the Select.
- **Q21. Select: do up and down on a closed Select change the value?** Now: yes, as Windows (Alt+↓, Alt+↑, F4, Enter and Space open the list). Other option: open the list, as Radix.

## Tabs

- **Q22. Tabs: what happens to tabs that do not fit?** Now: they shrink down to `tab-min-w` 40 and their labels are cut with «…». Other option: keep labels whole and scroll, with a «⋯» menu of every tab (already possible where a screen asks).
- **Q23. Tabs: how wide is the underline of the current tab?** Now: as wide as the text, `tab-indicator` 2 thick, in `accent`, inside the bar's bottom. Other option: as wide as the whole tab.
- **Q24. Tabs: what shows on hover?** Now: a `hover` fill. Other option: only darker text.
- **Q25. Tabs: where is the focus ring?** Now: outside the tab, reaching 3 past its edge. Other option: inside.
- **Q26. Tabs: how much room on each side of a label?** Now: `tab-pad-x` 10.

## Badge, Chip, Breadcrumb, Key caps, Segmented control

- **Q27. Badge: which text style?** Now: `caption`. Other option: `caption-strong`.
- **Q28. Badge: what gap between icon and text?** Now: `badge-gap` 2.
- **Q29. Filter chip: what colour is its text?** Now: `ink`. Other option: `ink-muted`.
- **Q30. Chip: how much room on each side?** Now: `chip-pad-x` 8.
- **Q31. Chip: how narrow before the label is cut with «…»?** Now: `chip-min-w` 48.
- **Q32. Breadcrumb: can the last level be clicked?** Now: no, it is where you are. Other option: clickable.
- **Q33. Breadcrumb: which levels fold into «…» when the path does not fit?** Now: the middle ones; in the map header, those from the start. Other option: always fold from the start.
- **Q34. Breadcrumb: how much room on each side of a segment?** Now: `breadcrumb-pad-x` 4.
- **Q35. Breadcrumb: how narrow can the last segment get before it is cut?** Now: `breadcrumb-min-w` 48.
- **Q36. Key caps: how tall is a key?** Now: `kbd-h` 18, at least as wide as tall.
- **Q37. Key caps: what gap between the keys of a shortcut?** Now: `kbd-gap` 4.
- **Q38. Segmented control: what gap between its frame and the chosen segment?** Now: `segment-inset` 2.
- **Q39. Segmented control: how narrow can a text segment get before it is cut with «…»?** Now: `segment-min-w` 40.

## Dialog

- **Q40. Dialog: is there a close «x» in the corner?** Now: no (as Windows). Other option: yes (as Radix).
- **Q41. Dialog: what has the focus when it opens?** Now: the default button (as Windows). Other option: the first control.
- **Q42. Dialog: what colour is the description?** Now: `ink`. Other option: muted.
- **Q43. Dialog: is the title bar locked while a dialog is open?** Now: no, it stays active. Other option: locked.
- **Q44. Dialog: how far does it stay inside the window?** Now: `dialog-margin` 16; a taller body scrolls.
- **Q45. Dialog: what gap between the footer buttons?** Now: `dialog-button-gap` 8.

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

## Option cards, Empty state, Card

- **Q58. Option card: where does the badge go?** Now: right after the title. Other option: bottom right.
- **Q59. Option card: does it show the radio circle?** Now: yes. Other option: no, the edge and fill alone say the choice.
- **Q60. Option card: what fills on hover and press?** Now: `hover` and `control-pressed`; a chosen card keeps `accent-soft`.
- **Q61. Option card: what gap between cards?** Now: `option-card-gap` 8.
- **Q62. Option card: what gap between title and description?** Now: `option-card-text-gap` 2.
- **Q63. Option card: how wide does a card ask to be?** Now: `option-card-w` 240; side by side the cards share the row equally.
- **Q64. Empty state: which button style for its action?** Now: a large secondary button; a screen's main action uses the 40-tall primary one.
  PM pick: keep: a large secondary action fits an empty area without competing with a screen's primary.
- **Q65. Empty state: what gap between icon, title, description and content?** Now: `empty-gap` 8.
  PM pick: keep: the toolbar groups' gap, one rhythm.
- **Q66. Empty state: where does its text wrap?** Now: `empty-w` 400 (a small dialog's width).
  PM pick: keep: a small dialog's width keeps lines short.
- **Q104. Empty state: how does the icon on a filled square look (`media: icon`, shadcn's `EmptyMedia`)?** Now: the 32 icon in `ink-muted` on a `control` square, `empty-media-pad` 8 around it (48 in all, as shadcn's 8 around its icon), `radius-card` 4; the plain icon in `ink-faint` stays the default. Other option: the icon in `ink` (shadcn's foreground).
  PM pick: keep: `ink` would compete with the title.
- **Q67. Card: what gap between header and content, and between blocks?** Now: `card-gap` 8.
  PM pick: keep: the toolbar groups' gap, one rhythm.

## Splitter, ToolBar, StatusBar, Side panel

- **Q68. Splitter: what does Enter do?** Now: puts it back at its starting position. Other option: close a panel (the web accessibility pattern).
  PM pick: keep: Explorer's splitters have no key at all, and restoring is safer than hiding a pane by surprise.
- **Q69. Splitter: how far does an arrow key move it?** Now: `splitter-step` 16.
  PM pick: keep: two table rows' worth of a step is fine on a desktop.
- **Q70. ToolBar: where is the app menu?** Now: in the same «⋯» as the items that do not fit. Other option: two separate buttons.
- **Q71. ToolBar, StatusBar, panel header: do the bars draw their own border?** Now: no, the screen does. Other option: yes.
- **Q72. StatusBar: how much room on each side of a separator?** Now: `statusbar-gap` 4.
- **Q73. StatusBar: how much room on each side of an item, for its hover fill?** Now: `statusbar-pad-x` 4.
- **Q74. StatusBar: how narrow can a text get before it is cut with «…»?** Now: `statusbar-item-min-w` 48.
- **Q75. Side panel: how wide are the «%» and «Files» columns?** Now: `side-panel-figure-w` 56.

## Menus and popups

- **Q76. Menus and popups: what gap between a popup and the button that opened it?** Now: `popup-gap` 4.
- **Q77. Menu: what are the corners of the highlighted item?** Now: `radius-item` 2.
- **Q78. Menu: how large is the dot of a radio item?** Now: `radio-dot` 6.

## Table

- **Q79. Table: what gap between a sorted column's label and its arrow?** Now: `table-sort-gap` 4.
  PM pick: keep: one 4 px step keeps every part of a row on the same rhythm, as Explorer's details view.
- **Q80. Table: how far must the pointer move before a press on a header (or a drive tab) becomes a drag?** Now: `drag-start` 4.
  PM pick: keep: Windows' own `SM_CXDRAG`.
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
- **Q88. Waiting ring: how much of the circle is its arc when progress is unknown?** Now: `ring-busy-sweep` 0.25 (a quarter).
- **Q89. Title bar: how wide are the window buttons and their glyphs?** Now: `caption-button-w` 46 (as Windows), `caption-glyph` 10.

## Motion

- **Q90. Waiting ring: how long is one turn?** Now: `spin` 1000 ms; with reduced motion it stays still.
- **Q91. Scroll bar: how long does it stay after scrolling stops?** Now: `scrollbar-linger` 1000 ms.
  PM pick: keep: Windows 11's overlay bar.
- **Q92. Scroll bar: when does a held arrow or track start repeating, and how fast?** Now: `repeat-delay` 400 ms, `repeat-interval` 50 ms.
  PM pick: keep: Windows' key-repeat feel.
- **Q93. Tooltip: within what time after one closes does the next open without waiting?** Now: `tooltip-skip` 300 ms.
- **Q94. Menu: how long does the pointer rest on an item before its submenu opens?** Now: `submenu-delay` 400 ms (Windows' default).
- **Q95. Menu, Select: after what pause does typing start a new search?** Now: `typeahead-reset` 1000 ms.

## Theme

- **Q96. Title bar: what colour is its ground?** Now: `frame` `#0a0b0d` / `#d3d5d8`, a step deeper than the background.
- **Q97. Title bar: what colour is the close button on hover?** Now: `caption-close` `#c42b1c` (Windows' red) with a white glyph.
- **Q98. Danger button: what are the hover and pressed fills?** Now: `danger-hover` `#f8837e` / `#9f1f1e`, `danger-pressed` `#e85a54` / `#8c1b1a`.
- **Q99. Scroll bar: does a track appear when it widens?** Now: yes, a faint `scroll-track` (`ink` at 8 %, as the `hover` fill) while the bar is widened; none at rest.
  PM pick: change: Windows 11's expanded overlay bar shows its track, and with `track-click: page` the user sees the area a press pages through.

## Data colours

- **Q100. Soft and Vivid palettes: are these the right strengths?** Now: every palette shows the standard colours; the plan is Soft = each colour 42% toward its own grey and Vivid = 30% away from it, with the same brightness.

## Map and screens

- **Q101. Map names, «Few»: how large must a rectangle be to get a name?** Now: 72 × 30 (name and size), at most 64 names; a dense map shows about 6 to 12. Other option: names alone from 36 × 15, still at most 64, or another threshold.
  PM pick: keep: «Few» stays quiet, and «Many» is the default anyway.
- **Q102. Activity: what does it show right after opening, before anything has changed?** Now: the plan has an empty state only for paused live updates. Other option: an empty state that explains the view.

## Chosen, tell us if you disagree

- **Q103. Drive tabs: how does the current tab stand out?** Its fill and the hover fill barely differ (1.04:1 dark, 1.11:1 light). Chosen: a 2 px `accent` line under the current tab only (9.00:1 dark, 3.43:1 light), over its `bg` fill. Other options: a lighter fill for the current tab; a `line` border on three sides.
