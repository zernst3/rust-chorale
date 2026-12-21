# chorale QA Verification Guide

Manual test recipes for chorale features. Each section describes setup, the
canonical happy path, edge cases, and known-regression guards. Run before
merging any release branch.

**General setup:** Dioxus examples require the Dioxus CLI:
`cargo install dioxus-cli`, then `dx serve --package <example-name>`.

Leptos examples require Trunk:
`cargo install trunk`, then `trunk serve --open` inside the example directory,
or `trunk serve --open --package leptos-<example-name>` from the workspace root.

---

## v0.1 Feature Coverage

### 1. Sort (single-column)

**Setup:** `dx serve --package basic` or `dx serve --package qa-harness`

**Happy path:**
1. Click a sortable column header. Arrow appears; rows reorder (ASC).
2. Click the same header again. Arrow reverses; rows reorder (DESC).
3. Click the same header a third time. Arrow disappears; rows return to insertion order.
4. Click a different column header while one sort is active. Previous sort is replaced; new column sorts ASC.

**Edge cases:**
- Column with `sortable: false` has no sort arrow and no click response.
- Single-row dataset: sort produces the same row order regardless of direction.
- All rows with equal values for the sorted column: order is stable (insertion order preserved).

**Regressions to guard:**
- Sort does not scroll the table; `scroll_top` resets to 0 after sort (first row should be visible after sort).
- Selecting rows, then sorting: selected rows are tracked by `RowId`, so their checkboxes remain checked even after their visual position changes.

---

### 2. Typed filters (all 5 kinds)

**Setup:** `dx serve --package qa-harness` (all filter kinds are togglable in the harness)

#### 2a. Text filter
1. Enable filter row. Click into the text filter input on a text column.
2. Type a substring. Rows that don't match disappear; pagination resets to page 1.
3. Clear the input or click "Clear". All rows return.
4. Case-insensitivity: type `"ALICE"` — should match rows with `"alice"`, `"Alice"`, etc.

#### 2b. Numeric range filter
1. Set the min slider or input to a value. Rows below the min disappear.
2. Set the max slider. Rows above the max disappear. Rows between min and max remain.
3. Set min = max. Exactly the matching row(s) remain.
4. Clear filter. All rows return.

#### 2c. Date range filter
1. Set the "from" date. Rows before this date disappear.
2. Set the "to" date. Rows after this date disappear.
3. Leave one endpoint blank. Only the set endpoint filters.

#### 2d. Multi-select filter
1. Open the dropdown (click the `<details>` affordance).
2. Check one option. Only rows with that value remain.
3. Check multiple options. Rows matching ANY checked option remain.
4. Uncheck all options. All rows return (empty selection = no filter).
5. Click outside the dropdown. It closes.

**Outside-click regression guard:** clicking anywhere outside the multi-select
`<details>` element should close it without triggering a filter change.

#### 2e. Boolean filter
1. Select "Yes". Only rows with `true` cells remain.
2. Select "No". Only rows with `false` cells remain.
3. Select "All". All rows return.

**Edge case:** filter on a column that has no rows matching the filter. Table shows an empty body with the correct "no results" empty state.

---

### 3. Pagination and Go-to-page

**Setup:** `dx serve --package virtualized-10k-rows` (10,010 rows, page size 50 → 201 pages)

**Happy path:**
1. Load the table. Page 1 of 201 displays rows 1–50.
2. Click "›" (next). Page 2 shows rows 51–100. Scroll resets to top.
3. Click "‹" (prev). Page 1 returns.
4. Click a numbered page button in the window. That page appears.
5. Enter `150` in the "Go to" input and press Enter. Page 150 appears.
6. Click last page. Shows the final 10 rows (partial last page).

**Edge cases:**
- Page size = 1: every row is its own page. Prev/Next work correctly.
- Dataset filtered to 0 rows: pagination shows "1 of 1" and the table body is empty.
- `Go to` input: entering `0` or negative values should clamp to page 1.
- `Go to` input: entering non-numeric text should snap back without crashing.

**Regression to guard (blank-page-after-pagination):** after clicking "Next",
the table should immediately render the new page's rows at `scroll_top = 0`.
If `scroll_top` is not reset, the scroll container shows empty spacer space
("blank page") until the user manually scrolls.

---

### 4. Selection (per-row checkboxes + select-all)

**Setup:** `dx serve --package with-selection`

**Happy path:**
1. Click a row checkbox. Row highlights blue. Counter increments.
2. Click it again. Highlight clears. Counter decrements.
3. Click the header checkbox. All visible rows on the current page are selected.
4. Click it again. All visible rows are deselected.
5. Select some rows, navigate to page 2. Page 2 rows start unselected. Navigate back. Page 1 selection is retained.
6. Select rows, then sort the table. Checkboxes follow the row's new visual position (stable `RowId` tracking).

**Regression to guard (row stays highlighted after deselect):** clicking a
checked checkbox must clear the row's blue background immediately.
Fix: deselected rows emit `background: transparent` explicitly. Verify this
by checking and unchecking the same row three times — color must clear each time.

---

### 5. Custom cells: Badge and CellRenderers

**Setup:** `dx serve --package with-custom-cells`

**Happy path:**
1. Columns using `RenderKind::Badge` show colored pill chips. Verify each variant
   renders with the correct color (per `BadgeVariantMap`).
2. Columns using `CellRenderers` show the custom markup instead of the
   default text/number render.

**Edge cases:**
- `CellValue::Empty` on a Badge column: fallback variant renders if a fallback is set; otherwise blank cell.

---

### 6. Column visibility toolbar

**Setup:** `dx serve --package qa-harness` with `column_toolbar = true`

**Happy path:**
1. Click the "Columns" button. A dropdown or panel appears listing all column names.
2. Uncheck a column. It disappears from the table header and data rows.
3. Re-check it. It reappears in the same position.
4. Uncheck all columns except one. Table renders with a single column.

**Edge cases:**
- Toggling visibility does not reset sort or filters.
- CSV export with some columns hidden: hidden columns are excluded from the CSV.

---

### 7. Column resize

**Setup:** `dx serve --package with-column-resize`

**Happy path:**
1. Hover over the right edge of a column header. A resize cursor appears.
2. Click and drag right. Column widens. Adjacent columns stay the same width.
3. Drag left. Column narrows.
4. Release. Width is locked in.

**Edge cases:**
- Column narrowed below the minimum (40 px): should clamp to 40 px and not go negative.

---

### 8. CSV export

**Setup:** `dx serve --package qa-harness` with `csv_export = true`

**Happy path:**
1. Apply a filter (e.g. text filter to match half the rows).
2. Navigate to page 2.
3. Click "Export CSV".
4. Open the downloaded file. Verify:
   - Header row contains visible column names.
   - ALL post-filter rows are present (not just the current page).
   - Rows match the active sort order.

**Edge cases:**
- Cell value containing a comma: the CSV field is quoted per RFC 4180.
- Cell value containing a double-quote: escaped as `""`.
- Zero rows after filter: CSV contains only the header row.

---

### 9. Fixed-row-height virtualization (10k and 1M rows)

**Setup (10k):** `dx serve --package virtualized-10k-rows`
**Setup (1M):** `dx serve --package virtualized-1m-rows`

**Happy path (10k):**
1. Table loads with rows 1–N visible (within the viewport).
2. Scroll down steadily. New rows appear; rows above the viewport disappear.
3. Scroll back to the top. First rows reappear.
4. Scroll to the bottom. The last page renders correctly (partial page OK).
5. Apply a text filter. The scroll container shrinks to the filtered row count.

**Happy path (1M):**
1. Table loads (brief "Initializing…" notice, then ~1-2 s).
2. Scroll from top to bottom quickly. Table keeps up.
3. No browser freeze or memory spiral.

**Scroll runaway regression guard:** the scroll container must have
`overflow-anchor: none`. Verify: scroll to the middle of a 1M-row table
and drag the scrollbar continuously. The scroll position should track user
input, not drift independently.

---

### 10. Example: `qa-harness`

**Setup:** `dx serve --package qa-harness`

The harness exposes runtime toggles for every v0.1 feature. Use it for
regression testing combinations:

- Sort + filter simultaneously.
- Selection + pagination: selected rows persist across page changes.
- Column visibility + CSV export: hidden columns absent from CSV.
- Resize + virtualization: scroll math holds after a column is resized.
- All features on simultaneously: no console errors, no visual glitches.

---

## v0.2.0 Feature Coverage

### 11. Multi-column sort (v0.2.0, Item 11.0a)

**Setup:** `dx serve --package qa-harness`. Enable the **Sort** toggle. Enable
**Sort** in the Leptos harness (`trunk serve --open --package leptos-qa-harness`)
for parity testing.

**Happy path (2-column):**
1. Click "Name" header. Arrow appears (ASC). No numbered badge — single-column
   sort does not show a badge.
2. Hold Shift and click "Salary" header. Two-sort stack: Name ASC primary,
   Salary ASC secondary. Both headers now show a numbered badge: Name `1`,
   Salary `2`.
3. Hold Shift and click "Salary" again. Salary flips to DESC; badges remain
   (Name `1`, Salary `2`).
4. Hold Shift and click "Salary" once more. Salary is removed; only Name ASC
   remains (no badge, single-column sort).
5. Click "Name" without Shift. All sort replaced by Name ASC.

**Happy path (3-column — exercises the `Vec<SortState>` growth path):**
1. Enable Sort. Click "Name" (ASC, no badge).
2. Shift+click "Salary". Stack grows to 2: Name `1`, Salary `2`. Badges appear.
3. Shift+click "Role". Stack grows to 3: Name `1`, Salary `2`, Role `3`.
   Three distinct numbered badges are visible simultaneously.
4. Shift+click "Salary" again. Salary flips to DESC; badge positions unchanged.
5. Shift+click "Salary" once more. Salary removed; Name `1`, Role `2`.
   (The remaining two badges renumber to reflect the new stack order.)

**Edge cases:**
- Click same column twice (no Shift): cycles ASC → DESC → unsorted.
- Sort priority badge appears only when 2 or more columns are active; a
  single-column sort shows an arrow but no numbered badge.
- Shift+click a third distinct column must grow the stack to 3 (regression
  guard: the sort `Vec` must not be capped at 2).

---

### 12. Infinite scroll (v0.2.0, Item 11.0b)

**Setup:** `dx serve --package qa-harness`, then enable the **Infinite Scroll** toggle
(v0.2.0 features panel). For Leptos: `trunk serve --open --package leptos-qa-harness`
and enable the same toggle.

**Happy path:**
1. Enable **Infinite Scroll**. The pagination bar disappears; the first 50 rows
   are visible.
2. Scroll to near the bottom (within the 200 px threshold). More rows appear.
3. Repeat until all rows are loaded. The "Loading more rows…" indicator
   disappears when all rows are visible.
4. Enable the **Filter** toggle and type in the Name column. The loaded count
   resets to the first batch.

**Edge cases:**
- Disable **Infinite Scroll** (toggle off). Pagination bar reappears; page
  navigation works.
- Infinite scroll + filter: loaded count resets on filter change.

---

### 13. User-overridable labels / i18n (v0.2.0, Item 11.0c)

**Setup:** `dx serve --package qa-harness`, then enable the **French Labels** toggle
(v0.2.0 features panel). Also enable **Filter** and **CSV Export** to expose
labeled UI elements. For Leptos: same toggle in `leptos-qa-harness`.

**Verification:**
1. Enable **French Labels**. The filter placeholder changes to `"Filtrer…"`.
2. Enable **CSV Export**. The export button label changes to `"Exporter CSV"`.
3. Enable **Infinite Scroll**. The load-more indicator shows `"Charger plus…"`.
4. Apply a filter that returns no rows. The empty-state message shows
   `"Aucune ligne ne correspond au filtre."`.
5. Disable **French Labels**. All strings revert to English defaults.
6. All adapter components that render user-visible text read from `labels`,
   never from hardcoded string literals.

---

### 14. Variable-row-height virtualization (v0.2.0, Item 6)

**Setup (Dioxus):** `dx serve --package qa-harness`, then enable the
**Variable Row Height** toggle (v0.2.0 features panel).

**Note (Leptos):** the Leptos adapter does not yet implement
`variable_row_height`. The `leptos-qa-harness` shows a stub note in place of
the toggle.

**Verification (Dioxus):**
1. Enable **Variable Row Height**. The adapter begins measuring each rendered
   row's DOM height after mount and caches the result.
2. Rows that wrap content (long names, multi-line cells) render taller than
   the default row height.
3. The scrollbar height reflects the sum of all measured row heights.
4. Scroll the table. The virtualization window adjusts: only the rows whose
   accumulated height falls within the viewport are mounted as DOM nodes.

---

### 15. In-cell editing (v0.2.0, Item 7)

**Setup:** `dx serve --package qa-harness`, then enable the
**In-cell Editing (Name)** toggle (v0.2.0 features panel). For Leptos: same
toggle in `leptos-qa-harness`.

**Happy path:**
1. Enable **In-cell Editing (Name)**. The Name column gains the `editor` property.
2. Double-click a Name cell. A text input appears pre-filled with the current name.
3. Type a new value and press Enter. The edit commits; the cell shows the new
   name immediately (optimistic update via `update_row`).
4. Press Escape instead of Enter. The edit cancels; the cell reverts to its
   original name.
5. Tab from an active editor to move to the next editable cell.

**Edge cases:**
- Validation rejection: if `validate_edit` returns `Err`, the input shows
  an error message and Enter does not commit.
- Click outside the input: edit cancels.
- Sort or filter while an edit is in flight: the edit cancels.

---

### 16. Grouping and aggregation (v0.2.0, Item 8)

**Setup:** `dx serve --package qa-harness`, then enable the **Group by Role** toggle
(v0.2.0 features panel). For Leptos: same toggle in `leptos-qa-harness`.

**Happy path:**
1. Enable **Group by Role**. Rows collapse into group headers labeled by role
   (Engineer, Designer, Manager, …).
2. Salary group headers show a `Σ` sum aggregate (the Salary column always has
   `AggregatorKind::Sum` in the harness).
3. Click a group header. The group collapses, hiding its data rows.
4. Click again. The group expands.

**Grouped pagination mode select:**
- Switch the **Grouped pagination** dropdown from `DataRowsOnly` to
  `Virtualized`. Verify that virtualization still works correctly inside
  expanded groups.

**Edge cases:**
- Enable **Filter** while grouped. A filter that removes all rows from a group
  causes that group's header to disappear.
- Disable **Group by Role** (toggle off). All group headers disappear; rows
  return to flat list order.

---

### 16a. Group headers, header-row navigation and header colors (0.3.0)

This is the whole hand test for 0.3.0. Part A covers the group header hook
and grouped pagination (PR 62), part B header rows as keyboard stops and
scroll-follow (issue #51, PR 52), part C the header colors (issue 63). Each
step tests one behavior and says what to expect. Use a fresh browser tab for
each part.

**Dioxus test page.** Install the Dioxus CLI once with `cargo install
dioxus-cli`, then from the repository root run `dx serve --package
group-header-hook` and open the address `dx` prints. The page has 300 groups
("Group 000" to "Group 299") of 10 rows each, 3,000 rows in all. The pale
blue panel above the table shows the focused element, the active cell row
index, the active row (header or data row, and whether it is fully visible in
the table and in the window) and `scroll_top`. The row index counts header
rows: in Paged mode on page 1, Group 000's header is row 0, Item 0 is row 1
and Group 001's header is row 11.

**Leptos harness.** Install trunk once with `cargo install trunk`, then run
`cd examples/leptos-qa-harness && trunk serve --open`.

#### A. Group header content and grouped pagination (Dioxus test page, then Leptos)

Start with "group_header_renderer on" checked, Selection off and "Grouped
pagination" at "Paged (DataRowsOnly)".

1. Open the page. Expected: page 1 shows Group 000 to Group 004 with 10 rows
   each, the page controls are under the table, "group_header_renderer on" is
   checked and "Grouped pagination" reads "Paged (DataRowsOnly)".
2. Look at any header. Expected: the group name, the row count, a select and
   a Close or Open button, in place of the built-in label, count and
   aggregates.
3. Click the pale blue background of a header, then its group name.
   Expected: the group does not collapse.
4. Click the chevron of Group 000, then click it again. Expected: the group
   collapses and the arrow turns from down to right, then it expands again.
5. In the browser console run
   `document.querySelector('button.chorale-group-toggle').getAttribute('aria-label')`.
   Expected: `Toggle group Group 000`.
6. Click the host Close or Open button of a group. Expected: the group
   toggles.
7. Click the chevron of Group 001, then press Tab twice. Expected: focus
   moves to that header's select, then to its host button. The panel names
   each one.
8. Turn Selection on, click the chevron of Group 001 (it toggles the group;
   click again to expand), then press Shift+Tab. Expected: focus is on the
   group checkbox. Turn Selection off.
9. Focus the chevron of Group 001 and press Enter, then Space, then F2.
   Expected: Enter and Space each toggle the group; F2 does nothing and the
   active cell row index does not change.
10. Click a data cell, click the chevron of Group 002 (row 22), then press
    Down. Expected: the cursor moves from Group 002's header to Item 20
    (row 23), so arrow keys reach the grid. Focus is back on the grid.
    Then press Ctrl+A. Expected: every cell on the page is highlighted.
11. Focus a header select and press the arrow keys, letters and Enter.
    Expected: the select reacts, the active cell row index does not change
    and no cell edit starts.
12. Stay on page 1 and switch "Grouped pagination" to Virtualized.
    Expected at once, with no scrolling first: the page controls are gone and
    the table scrolls. In the console run
    `document.querySelector('[id^="chorale-scroll-"]:not([id$="-kb"])').scrollHeight`.
    Expected: about 132,040 (3,300 rows of 40 px plus the column header row).
    Then run
    `const el = document.querySelector('[id^="chorale-scroll-"]:not([id$="-kb"])'); el.scrollTop = el.scrollHeight;`.
    Expected: the last header reads "Group 299", every header has the same
    height and long host content is clipped (narrow the window to see it).
13. Scroll to the top and switch back to "Paged (DataRowsOnly)". Expected:
    the page controls return, page 1 shows 5 groups of 10 rows and the
    `scroll_top` readout is 0.
14. On page 1 press "Collapse all". Expected: all 300 groups collapse. In the
    console, `document.querySelectorAll('tr.chorale-group-header').length`
    reads 300.
15. Press "Expand all", go to page 3, then press "Collapse all". Expected:
    the console count is 300 again. Press "Expand all". Expected: page 3
    shows its own 5 groups with their rows.
16. Switch to Virtualized and press "Collapse all". Expected: the scroll
    height is about 12,040 (300 headers of 40 px plus the column header row)
    and the last header is "Group 299", collapsed. Press "Expand all".
17. Still in Virtualized, scroll down, note `scroll_top`, then press "Unmount
    and remount table". Expected: the table comes back at the same position,
    the DOM `scrollTop` before and after (printed beside the button) is
    equal and there is no blank space.
18. Switch to Paged, stay on page 1, scroll the table down about 800 px, then
    switch to Virtualized. Expected: Group 000 sits at the top with no blank
    band, and the DOM `scrollTop` (the scroll height command above, with
    `scrollTop` in place of `scrollHeight`) reads 0. Switch back to Paged.
19. Uncheck "group_header_renderer on". Expected: the headers show the
    built-in label, count and a plain chevron, and a click anywhere on a
    header row toggles its group.
20. Leptos harness: turn on "Grouping & Aggregation" and leave "Grouped
    pagination" at DataRowsOnly. Expected: page 1 shows one role header with
    50 rows and the page controls.
21. Leptos harness: switch "Grouped pagination" to Virtualized without
    changing the page, then back. Expected: on the switch the page controls
    disappear at once and the table scrolls through all 8 role headers with
    about 10,010 rows between them; on the switch back the page controls
    return and page 1 shows one role header and 50 rows.

#### B. Header rows as keyboard stops and scroll-follow (Dioxus test page)

Reload the page. Run each step with "group_header_renderer on" checked and
again unchecked, unless the step says otherwise. Selection is off unless the
step turns it on.

22. Click Item 1 in Group 000 (row 2), then press Up twice. Expected: the
    cursor is on the Group 000 header row (row 0): the whole row has the blue
    cursor outline and the panel says "Active row: header". Press Down.
    Expected: the cursor is on Item 0 (row 1), in the column you started in.
23. Click Item 9 (row 10) and press Down. Expected: the cursor stops on the
    Group 001 header (row 11) with the outline; the next Down goes to Item 10
    (row 12).
24. With the cursor on a header row, press Left, then Right. Expected: Left
    collapses the group and Right expands it; the cursor stays on the header.
25. With the cursor on a header row, press Enter, then Space, then F2.
    Expected: Enter and Space each toggle the group; F2 does nothing.
26. Collapse a group with Left, then press Down. Expected: the cursor goes
    straight to the next header.
27. With the cursor on a header row, press Tab. Expected: with the hook on
    and Selection off, focus moves to the chevron, and further Tabs reach the
    select and the host button; with Selection on (hook on or off), focus
    moves to the group checkbox first; with the hook off and Selection off,
    the header has no controls and focus moves to the next focusable element
    (the panel names it). In Chrome that can be the table's own scroll area,
    `div #chorale-scroll-...`, which Chrome makes focusable when it holds no
    focusable element; Tab again goes on.
28. Hook on, Selection on: put the cursor on a header row, press Tab (focus
    is on the group checkbox), then press Left. Expected: the group
    collapses, the cursor is on that header and focus is back on the grid.
    Press Right to expand, Tab, then Space. Expected: the checkbox ticks and
    the group stays open. Repeat from the chevron. Expected: the same.
29. Hook on only: with the cursor on a header row, focus that header's select
    and press the arrow keys, letters, Enter and Space. Expected: the cursor
    does not move and the group does not toggle.
30. Click a cell in the Qty column (the last column) and press Tab, click a
    cell in the Group column (the first column) and press Shift+Tab, then put
    the cursor on a header and press Shift+Tab. Expected: each time focus
    leaves the grid for the next (or previous) focusable element in the
    page, which the panel names (it can be a control inside the table, or
    the scroll area as in step 27), and the cursor does not move.
31. Turn Selection on, put the cursor on a header row and press Tab several
    times. Expected: focus goes to the group checkbox (with the hook on, then
    the chevron, the select and the host button), then down the row
    checkboxes one by one, and never jumps back to the header.
32. Selection on, Filter row on, a data cell active. Press Space on a row
    checkbox, Space on the select-all checkbox, Enter on the next page
    button (›) and Enter in the "Go to" input after typing 4, then type
    `Item 1` (with its space) in the Name filter. Expected: Space ticks each
    checkbox, Enter on › changes the page, Enter in the input goes to page
    4 and the filter receives the space. No cell edit starts and no group
    toggles. Clear the filter and turn Selection and Filter row off.
33. Click a data cell on page 1 and press Ctrl+A, then Ctrl+C and paste into
    a text editor. Expected: every cell on the page is highlighted, headers
    included in the span, and the paste has 50 lines, Item 0 to Item 49,
    with no header text. In Virtualized mode Ctrl+A spans every row to
    Item 2999.
34. Click Item 8 (row 9) and press Shift+Down three times. Expected: the
    highlighted range runs from Item 8 across the Group 001 header to Item
    10.
35. Switch to Virtualized, scroll well past Group 005 with the mouse and
    click a data cell there. Expected: the active cell row index is that
    row's own index (above 49), not 49.
36. Collapse the cursor's group with its chevron (hook on) or by clicking
    its header row (hook off). Expected: the cursor moves to that group's
    header.
37. Scroll-follow, Paged: make the browser window short enough that the
    bottom of the table is below the window edge. Click Item 0, press Down
    20 times or more across several headers, then Up back to the top, Page
    Down, Ctrl+End and Ctrl+Home. Expected: after every key the panel says
    "fully visible in table: yes, in window: yes". The window reveal is
    checked by automated tests only through script text, so this step is
    its real check.
38. Scroll-follow, Virtualized: switch to Virtualized and repeat step 37.
    Expected: the same after every key; Ctrl+End reaches Item 2999 in Group
    299 and each Page Down moves 50 rows, headers included. Do it with the
    hook off too: there Ctrl+End must also leave Item 2999 fully visible
    (it used to stop about 10 px short of the table's bottom edge).
39. In the console run
    `document.documentElement.style.scrollBehavior = 'smooth'; document.querySelector('[id^="chorale-scroll-"]:not([id$="-kb"])').style.scrollBehavior = 'smooth';`
    and repeat step 37. Expected: the same; reveal writes are instant.
    Reload the page afterwards.
40. Press Down, then at once scroll the table with the mouse wheel.
    Expected: the view stays where the wheel left it; scroll-follow never
    pulls a mouse scroll back.
41. Open Chrome DevTools, Elements panel, Accessibility pane (or use a screen
    reader). Arrow onto a header row, then onto a data row. Expected: the
    focused keyboard container's `aria-activedescendant` names the header
    row (a row with `aria-expanded`), then the active cell (a gridcell with
    the item's text). A screen reader reads each new row or cell.

The variable-row-height case of scroll-follow (review round 2, M2) needs rows
of different heights, which this page does not have. It is covered by the
automated test `variable_height_page_down_reveal_survives_the_anchor_write`.

#### C. Header colors (Dioxus test page)

Reload the page. Hook on, Selection off, Paged. In the console,
`[...document.querySelectorAll('tr[data-chorale-group-index]')].map(t => getComputedStyle(t).backgroundColor)`
lists the color of every rendered header; pale blue is `rgb(240, 244, 255)`.

42. Click the chevron of Group 000 twice, click Item 0 and press Up so the
    cursor is on the Group 000 header. Expected: every header, Group 000
    included, is pale blue, and Group 000 also has the blue cursor outline.
43. Switch "Grouped pagination" to Virtualized. Expected: every header is
    still pale blue, Group 000 included (before 0.3.0 the headers that stayed
    on screen, Group 000 among them, turned white). The console list has
    only `rgb(240, 244, 255)`.
44. Switch back to Paged. Expected: every header is pale blue, and
    `document.querySelector('tr[data-chorale-group-index="0"]').style.height`
    reads `auto`, not `40px`.
45. Press "Collapse all", expand Group 007 with its chevron, click the
    chevron of Group 000, then switch to Virtualized (the sequence the bug
    was found with). Expected: every header on screen is pale blue, Group
    000 included; scroll down past Group 007 and every header stays pale
    blue.
46. Uncheck "group_header_renderer on" and repeat steps 42 to 44 (click the
    header row instead of the chevron). Expected: the same pale blue
    headers; the built-in header was never affected.

**Edge cases:**
- A screen reader reads the grouped `<table>` as a treegrid
  (`aria-rowcount`), its rows with `aria-rowindex` and `aria-level`, and
  header rows with `aria-expanded`. While virtualization has the active row
  unmounted, `aria-activedescendant` names nothing.
- Ungrouped tables: arrow keys keep the active row on screen too, which can
  scroll the page, and Tab in the last column moves focus on.
- If you have one, put the table in a narrow scrolling host: after every
  arrow the active row is on screen in the host scroller and the window.
- The `qa-harness` example (`dx serve --package qa-harness`, "Grouping &
  Aggregation", then "Group header content") shows the same hook on 8 role
  groups.

---

### 16b. Scroll anchoring and grouped heights (0.3.1)

Hand test for issues #83 and #82. Use `dx serve --package qa-harness` (Dioxus)
and `trunk serve` in `examples/leptos-qa-harness` (Leptos). Turn on variable
row height and make some rows wrap so they are taller than the 40 px estimate.

1. Drag the scrollbar thumb to the middle of the list and let go. Wait a
   second. The row under the pointer must not slide away. In Leptos it may
   settle once by a few pixels about 60 ms after you stop (see the CHANGELOG).
2. Press a row's detail expander near the top of the view. The row you
   pressed stays put and the panel opens below it.
3. Open a detail panel, scroll until it is just above the top edge, then let
   the panel's content grow (for example a taller detail). The row at the top
   edge keeps its place.
4. Turn on grouping and Virtualized grouped pagination, with wrapped rows.
   Scroll slowly with the wheel. The content moves as far as the wheel does
   and does not step each time a row crosses the top.
5. Scroll back up through rows already seen. No step, no self-move.

---

### 17. Column reorder (v0.2.0, Item 9)

**Setup:** `dx serve --package qa-harness`, then enable the **Column Reorder** toggle
(v0.2.0 features panel). For Leptos: same toggle in `leptos-qa-harness`.

**Happy path:**
1. Enable **Column Reorder**. Drag handles appear on column headers.
2. Drag a column header to a new position. The column moves to that position.
3. Release. The new order persists.
4. Enable **Sort** or **Filter** after reorder. Both features still work
   correctly with the reordered column set.

---

### 18. Frozen columns (v0.2.0, Item 10)

**Setup:** `dx serve --package qa-harness`, then enable the
**Frozen Columns (Name=Left, Salary=Right)** toggle (v0.2.0 features panel).
For Leptos: same toggle in `leptos-qa-harness`.

**Happy path:**
1. Enable **Frozen Columns**. The Name column is pinned to the left edge and
   the Salary column is pinned to the right edge.
2. Scroll the table horizontally to the right. Name stays fixed on the left.
3. Scroll to the left. Salary stays fixed on the right.
4. Non-frozen columns (Email, Joined, Role, Status) scroll horizontally between
   the frozen columns.

**Edge cases:**
- Disable **Frozen Columns** (toggle off). All columns scroll freely.
- Combine with **Column Resize**: resizing a frozen column must not break the
  sticky positioning.

---

### 19. `selection_toolbar` slot (v0.2.0, Item 11)

**Setup:** `dx serve --package qa-harness`, then enable both **Selection** and
**Selection Toolbar** toggles (v0.1 and v0.2.0 panels respectively). For
Leptos: same toggles in `leptos-qa-harness`.

**Happy path:**
1. Enable **Selection** and **Selection Toolbar**.
2. Click a row checkbox. The blue toolbar above the table shows
   `"1 row(s) selected"`.
3. Check two more rows. The count updates to `"3 row(s) selected"`.
4. Uncheck all rows. The toolbar shows `"0 row(s) selected"` (Dioxus: toolbar
   element is removed; Leptos: slot renders an empty view when count is 0).

**Note (Leptos vs Dioxus):** In the Dioxus harness, `selection_toolbar` is
`Option<Element>` and is passed as `None` when the toggle is off (no DOM node
rendered). In the Leptos harness, `selection_toolbar` is always passed as a
`ChildrenFn` that renders empty content when the toggle is off.

---

### 20. `chorale-derive` proc-macro (v0.2.0, Item 11.0d)

**Setup:** `dx serve --package qa-harness`, then enable the
**Use #[derive(TableRow)] columns** toggle (v0.2.0 features panel). For Leptos:
same toggle in `leptos-qa-harness`.

**Verification (runtime toggle):**
1. Enable **Use #[derive(TableRow)] columns**. The table columns switch from the
   hand-crafted `build_columns()` set to `Employee::chorale_columns()`, which
   is generated at compile time by the macro. Columns visible: Name, Email,
   Joined, Role, Status, Salary (6 total — one per field).
2. Disable the toggle. The hand-crafted columns return (with badge rendering,
   currency formatting, numeric-range filter on Salary, etc.).

**Verification (compile time — `cargo check`):**
1. `Employee` in both harnesses is annotated with `#[derive(TableRow, Clone, PartialEq)]`.
   Running `cargo check --workspace` succeeds.
2. `Employee::chorale_columns()` is callable without any additional imports
   beyond `chorale_derive::TableRow` and `chorale_core`.
3. `#[chorale(header = "Custom Header")]` on a field overrides the column label.
4. `#[chorale(skip)]` omits the field from the generated column list.

**Verification (new in v0.2.0 feature series — field attributes and data-aware method):**
1. `#[chorale(render = "currency")]` on a numeric field emits `RenderKind::Currency(CurrencyCode("USD"))`.
2. `#[chorale(render = "currency:EUR")]` uses EUR; unknown currency codes trigger a compile error.
3. `#[chorale(render = "badge")]` triggers a compile error with a helpful message directing users to hand-written `ColumnDef` or custom renderers.
4. `#[chorale(filter = "MultiSelect")]` without `options` on the derived call via `chorale_columns()` emits empty options (static path, unchanged).
5. `Employee::chorale_columns_with_rows(&rows)` (the new method):
   - Numeric columns with no explicit `filter` directive: scans `rows` for real min/max and emits `FilterKind::NumericRange`.
   - `filter = "MultiSelect"` columns with no `options`: derives options as sorted distinct stringified values from `rows` (up to 50 items, excluding `None`).
   - Empty `rows` or all values `None`/non-finite: falls back to static defaults.
   - Explicit `options = [...]` always wins (data derivation is skipped).
6. Rebuild the table with `chorale_columns_with_rows(&new_rows)` when data changes; bounds and options reflect the new data on next render.

---

## v0.2.0 Leptos Adapter Coverage

The Leptos examples mirror the Dioxus examples. Build tool: `trunk` instead
of `dx`. From inside each example directory, run `trunk serve --open`.
Or from the workspace root: `cd examples/leptos-basic && trunk serve --open`.

### 21. Leptos adapter parity (Item 11.5)

For each Leptos example, verify the same feature checklist from the
corresponding Dioxus section passes without modification. Key things to
confirm:

1. **leptos-basic** — sort + filter work identically (§1, §2).
2. **leptos-with-selection** — selection + count display (§4). Reactive count
   updates as rows are checked/unchecked without a full re-render.
3. **leptos-with-custom-cells** — `RenderKind::Badge` and `CellRenderers` both
   render in the Leptos adapter (§5).
4. **leptos-with-column-resize** — drag resize works (§7).
5. **leptos-virtualized-10k-rows** — scroll through all 10k rows; virtualization
   behaves identically to the Dioxus version (§9).
6. **leptos-virtualized-1m-rows** — two-stage render shows "Initializing…"
   message, then the table appears ~1-2 s later (§9).
7. **leptos-qa-harness** — all v0.2.0 feature toggles work (§11–19); the
   **Variable Row Height** toggle is stubbed (Leptos adapter not yet
   implemented; a note is shown in place of the checkbox).

**PERF-1 regression guard (Leptos):** scroll a large table (10k+ rows) while
watching the browser's JavaScript profiler. Scroll events should NOT trigger
the filter/sort/paginate pipeline; only the virtualization window should
recompute on scroll. The two-level memo (`view_key` → `visible`) is the
mechanism; if `view_key` re-fires on scroll, PERF-1 is broken.

---

## Leptos vs Dioxus behavioral parity checklist

Run this after any change to either adapter to confirm behavioral equivalence:

| Feature | Dioxus | Leptos | Status |
|---|---|---|---|
| Sort (single-column) | `basic` | `leptos-basic` | parity expected |
| Multi-column sort | `qa-harness` | `leptos-qa-harness` | parity expected |
| Text filter | `basic` | `leptos-basic` | parity expected |
| All 5 filter kinds | `qa-harness` | `leptos-qa-harness` | parity expected |
| Pagination | `virtualized-10k-rows` | `leptos-virtualized-10k-rows` | parity expected |
| Infinite scroll | `qa-harness` | `leptos-qa-harness` | parity expected |
| Selection | `with-selection` | `leptos-with-selection` | parity expected |
| Custom cells | `with-custom-cells` | `leptos-with-custom-cells` | parity expected |
| Column visibility | `qa-harness` | `leptos-qa-harness` | parity expected |
| Column resize | `with-column-resize` | `leptos-with-column-resize` | parity expected |
| CSV export | `qa-harness` | `leptos-qa-harness` | parity expected |
| Virtualization (10k) | `virtualized-10k-rows` | `leptos-virtualized-10k-rows` | parity expected |
| Virtualization (1M) | `virtualized-1m-rows` | `leptos-virtualized-1m-rows` | parity expected |
| Grouping | `qa-harness` | `leptos-qa-harness` | parity expected |
| Group header content (`group_header_renderer`) | `qa-harness` | none | dioxus only |
| Column reorder | `qa-harness` | `leptos-qa-harness` | parity expected |
| Frozen columns | `qa-harness` | `leptos-qa-harness` | parity expected |
| `selection_toolbar` slot | `qa-harness` | `leptos-qa-harness` | parity expected |
| In-cell editing | `qa-harness` | `leptos-qa-harness` | parity expected |
| Labels / i18n | `qa-harness` | `leptos-qa-harness` | parity expected |
| Variable row height | `qa-harness` | — | Leptos adapter not yet implemented |
