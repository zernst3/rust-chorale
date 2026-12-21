# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.1] - 2026-12-21

Fixes the table moving its own scroll offset after the user scrolls, in virtualized tables with variable row heights (#83), and a grouped table with selection that hung on large data. Both adapters now require `chorale-core` 0.3.1. No signature changed; `chorale-core` gains two functions and two types, and both adapter handles gain `group_selection_states()`.

### Fixed

- **Scroll anchoring moved the scroller after a scroll or jump (#83, both adapters).** About a frame after the user scrolled, the row measurement loop wrote `scrollTop` itself and the row the user was looking at slid out of view. With `row_height` 40 and rows that render 62 px tall, a scroll to offset 443 was followed by a write that moved the content by hundreds of pixels. The loop summed `measured - estimate` for every measured row above the viewport. Only drawn rows are measured and a drawn row already sits in the DOM at its real height, so the browser's `scrollTop` already accounts for it: the loop counted it twice. Setting `row_height` to the real height only shrank the error. The rule is now: the row at the top edge of the viewport (below a sticky header) keeps its offset from the viewport top. The scroller moves only for a drawn row above that row whose height changed since the previous measurement (a detail panel that grew) and for rows that entered the drawn window above the previous one (they replaced estimate spacer with their real height). A first measurement, or one after a jump to rows the previous window did not touch, moves nothing.
- **A measurement is repeated after new heights are recorded.** Recording heights can move the drawn window, and the rows that enter above it are drawn before they are measured. The measurement trigger now includes the number of cached heights, so those rows are measured and corrected in the next pass. It ends once heights are stable (the 0.5 px threshold is unchanged).
- **Grouped virtualized tables use measured row heights (#82, both adapters).** The grouped window and both spacers came from the fixed `row_height`, so with wrapped rows (62 px against a 40 px estimate) the content ran about 55 percent faster than the scroll and stepped each time a row crossed the top of the window. They now come from the same prefix sum over measured heights as a flat table. In Dioxus group header rows are measured too and keyboard reveal estimates grouped rows from measured heights. In Leptos the grouped window is measured when `variable_row_height` is on; without it nothing is measured and the window stays uniform.
- **A jump never moves the scroller.** A first measurement or a jump to rows the previous window did not touch leaves `scrollTop` alone even when the cached heights of those rows are stale (a detail panel was toggled, rows were rewrapped).
- **A grouped table with selection hung on large data.** Each group header's "Select group" checkbox asked `group_selection_state` for its own state, and every call re-ran the full filter and sort over all rows and then scanned them again. The work was the row count times the number of headers on every render, so a project with about 8,500 rows in a few hundred groups never finished its first render. Both adapters now compute every header's state in one pass per view or selection change and look each header up. A first render of 10,000 rows in 500 collapsed groups dropped from 502 pipeline passes worth of column accessor calls to 2 (the two view memos the table already had).
- `group_selection_state` and `toggle_select_group` no longer sort: membership does not depend on the sort order, so each call is one pass over the rows instead of a sort plus a pass.

### Added

- **New public API in `chorale-core`: `anchored_scroll_top`, `AnchorInput` and `MeasuredRow`.** A pure function (no DOM, no clock) that takes one `AnchorInput` (scroller offset, cached heights, measured rows and the estimate, plus optionally the sticky header height and the previous window) and returns the new offset. `AnchorInput` and `MeasuredRow` are `#[non_exhaustive]` and built with `AnchorInput::new(..).with_top_inset(..).with_previous_window(..)` and `MeasuredRow::new(height, top)`, so inputs can be added in a 0.3.x release without breaking callers. Both adapters call it. The rustdoc has a doctest example. Unit tests cover the 40 versus 62 px case, rows shorter than the estimate, a jump and a growing detail panel.
- **`group_selection_states(state)` in `chorale-core`** returns the `GroupSelectionState` of every group at every grouping depth, from one pass over the rows. A key with no entry is `GroupSelectionState::None`. Each entry equals what `group_selection_state` returns for that key.
- **`group_selection_states()` on the Dioxus and Leptos handles.** A host that shows a selection state in many group headers (for example from `group_header_renderer`) should call it once per render and look each header up, instead of calling `group_selection_state` per header.

### Known limits (not changed here)

- **Rows that enter above the window before they are measured still move the content once, and the scroller follows.** After a jump into rows never measured, or while scrolling up through them, the rows that enter above the viewport change the content height by (real height minus estimate) each. The correction is written after the next measurement. In Dioxus that is a frame or two. In Leptos the measurement is debounced by 60 ms, so after scrolling up through unmeasured rows and stopping, the view can still move by itself by up to the buffer rows times (real minus estimate), about 66 px in the 40 versus 62 px case. That is no worse than before this release, but it is not gone in Leptos. Measuring rows before they are drawn would remove it and is not part of this fix.
- In Leptos, group header rows carry no index and are not measured. In a grouped Leptos table whose header rows are not exactly `row_height` tall, the content still steps by that difference each time a header crosses the top of the window. Dioxus measures them.
- `row_heights` is keyed by view index and is not re-keyed when a detail panel opens above the drawn rows, so the rows below it keep the heights of their old indexes until they are measured again. The scroller no longer moves because of that, but spacer heights (and so the scrollbar length) can be slightly off until those rows are drawn.

## [0.3.0] - 2026-12-08

Group header content, group header rows as keyboard stops and group header fixes, from hand-testing the new group header hook. Most of it is in the Dioxus adapter; `chorale-core` gains `set_grouped_pagination` and a `collapse_all_groups` fix, and both adapters now require `chorale-core` 0.3.0.

This is 0.3.0 rather than 0.2.4 because grouped Dioxus tables change behavior: the row indexes in the copy, paste and Tab callbacks now count group header rows. A `"0.2"` requirement does not pick this release up; upgrading is a choice. No public signature changed. **Upgrading from 0.2:** read "What a host app must do" in the #51 entry under Changed.

### Added

- **`group_header_renderer` prop on the Dioxus `<Table>` (dioxus only).** An optional `Callback<GroupHeaderContext, Element>` that renders the content of each group header. Default `None` renders what 0.2.3 did, plus the treegrid attributes listed in the #51 entry under Changed.
  - The host element replaces the label, row count and aggregates inside `span.chorale-group-header-content`. Chorale keeps the `<tr>`, its key and class, the selection checkbox and the indentation. The host renders its own aggregates.
  - The chevron becomes a `<button class="chorale-group-toggle" aria-expanded>` of at least 24 by 24 px. It focuses itself on click and works with Enter and Space. Its accessible name is "Toggle group {label}" ("Toggle group" when the label is empty). The group checkbox is named "Select group {label}" the same way.
  - The row-level click toggle is not attached. A host calls `handle.toggle_group(ctx.key)`.
  - The content span stops `keydown` propagation, so host selects and inputs never reach the grid's key handler. The checkbox and the chevron keep Enter, Space, Tab and F2, and pass arrow keys, Ctrl+C and Ctrl+A to the grid after moving focus to the grid's keyboard container (see the #51 entry under Changed).
  - The header controls are reached by click, by Tab while the keyboard cursor is on the header row (see the #51 entry under Changed) or by Shift+Tab from below, then Tab moves among the checkbox, chevron and host controls. Each header adds tab stops, and Tab from a data cell does not enter it.
  - In `Virtualized` grouped mode the header row is pinned to `row_height` and the content clips, so host content must fit one row height.
  - The prop docs say the renderer must not call hooks (put stateful UI in a `#[component]` it returns) and must read signals inside the callback, because values captured by copy go stale.
  - New `#[non_exhaustive]` `GroupHeaderContext { key, label, depth, row_count, is_collapsed }`, re-exported from `chorale-dioxus`. `chorale-group-toggle` and `chorale-group-header-content` are a styling contract.
- **`set_grouped_pagination(state, mode)` in `chorale-core`, and `set_grouped_pagination(mode)` on the Dioxus and Leptos handles.** Sets `GroupedPaginationMode` through the handle, so a host no longer writes the state signal directly. It resets `page` and `scroll_top` to 0 and clears the `row_heights` cache (keyed by visible-row index, which the mode changes). `collapsed_groups` and the grouping columns are left alone. `set_grouping` is different: it clears `collapsed_groups` only, and its doc comment now says so.

### Changed

- **`chorale-dioxus` and `chorale-leptos` require `chorale-core` 0.3.0** (was 0.2.2), because both handles now call `chorale_core::set_grouped_pagination`.
- Branded the project "by Cantus Works": the authors field in `Cargo.toml` and the copyright lines in `LICENSE-MIT` and `LICENSE-APACHE` now read `Cantus Works (Zachary Ernst)`, and the README carries a "by Cantus Works" line. Metadata and wording only; no code changes.
- **Dioxus: grouped keyboard navigation and scroll-follow (#51).** Keyboard behavior and markup change in ways a host app can notice. Grouped tables are affected with or without `group_header_renderer`; ungrouped `Paged` and virtualized tables are affected by the scroll-follow and Tab changes.
  - **Header rows are arrow-key stops (ARIA treegrid).** `↑` / `↓` stop on every group header row. With the cursor on a header, `←` collapses the group, `→` expands it, `Enter` and `Space` toggle it (`F2` does nothing there) and `Tab` moves DOM focus into the header's first control (the group checkbox, else the chevron with a host renderer).
  - **Tab where the cursor cannot move.** In four cases the browser default runs, and focus moves to the next focusable element in document order (for `Shift` + `Tab`, the previous one). That element can still be inside the table, such as a header control, a row checkbox, a filter input or a pagination button, or it can be the next element on the page. The four cases:
    - `Tab` on a header without controls (built-in header, selection off);
    - `Shift` + `Tab` on any header;
    - `Tab` in the last column;
    - `Shift` + `Tab` in the first column.
    This also applies to ungrouped tables, where `Tab` used to stop at the row's last cell.
  - **Controls inside the table keep their keys.** On the table's own controls (a filter input, the select-all or a row checkbox, a toolbar control, the footer's pagination, page input and export buttons) and on a control a custom cell renderer puts in a data cell, `Space`, `Enter` and `Tab` do what the control does natively. They type a space, tick the box, press the button or move focus on, and never reach the grid: no cell edit, no group toggle, no cursor move.
  - **`Ctrl`/`Cmd` + `A` in a grouped table** spans every grouped row; copy and paste skip the header rows inside it.
  - **Header controls.** On the group checkbox (hook on or off) and the chevron, `Space`, `Enter` and `Tab` stay with the control (`Space` ticks the checkbox). Arrow keys put the cursor on that header, return focus to the grid and act there: `←` / `→` collapse and expand, `↑` / `↓` move from the header. With the hook and selection on, `Tab` from a header row lands on the checkbox.
  - **One row model.** In a grouped table every cursor read resolves rows through `visible_grouped_view`. That covers clicks, `Shift` + arrows, `Ctrl`/`Cmd` + `C`, `Ctrl`/`Cmd` + `V`, the fill path and `Enter` on the detail expander. A header row is never a copy, paste or fill target: a range copies its data rows, and a paste starting on a data row fills consecutive data rows, skipping headers. The `range` in `on_copy` and `on_paste` events is in grouped row indexes, as clicks already stored. When a group is collapsed or expanded by mouse or by the host, the cursor stays on its row, or moves to its group's header when that group collapsed. `Space` on a grouped data row no longer scrolls the page.
  - **Scroll-follow.** After an arrow, `Page Up` / `Page Down`, `Home` / `End` or `Tab` move, the active row is measured in the DOM and scrolled fully into view below the sticky header, then revealed vertically in every scrolling ancestor and the window. In ungrouped and grouped `Paged` and virtualized tables, arrow keys can therefore scroll the page or a host scroller. A fixed host app bar that overlays the page can still cover the revealed row. Scroll-follow is keyboard driven only: mouse, trackpad and scrollbar scrolling never reveal the row, and a reveal stops if the user scrolled the table, an ancestor or the window since its own write. Scroll positions the table writes itself, such as the variable-row-height anchor, are not taken for a user scroll. Reveal writes are instant, so they also work under `scroll-behavior: smooth`. A browser that ignores `behavior: 'instant'` and animates them is not supported. Inline mode still leaves scrolling to the host.
  - **Markup.**
    - The grouped `<table>` gets `role="treegrid"` and `aria-rowcount`.
    - Its `<thead>` rows get `aria-rowindex`.
    - Header rows, built-in and host-renderer alike, get `aria-level`, `aria-expanded`, `aria-rowindex`, `data-chorale-group-index`, `data-chorale-active-row` and an `id`.
    - Grouped data rows get `aria-level`, `aria-rowindex` and an `id`; the cell under the cursor gets an `id`.
    - Virtualization spacer rows get `aria-hidden="true"`.
    - The keyboard container of a grouped table gets `role="group"` and `aria-activedescendant` naming the active header row or data cell.
    - Host snapshot tests of grouped tables will change.
  - **CSS.** `theme_stylesheet()` outlines `.chorale-root tr[data-chorale-active-row="true"]` with `--chorale-active-cell-outline`. To restyle it, use a more specific selector: the stylesheet is injected on mount, so an override of equal specificity can lose. An outline a host sets through `group_header_class` now competes with this rule on specificity.
  - **What a host app must do:**
    - map the `range` rows of `on_copy` and `on_paste` (and `ActiveCell::row_idx`, for example from `on_tab_to_editable`) through `visible_grouped_view` in grouped tables;
    - update snapshot tests of grouped tables.
  - **Adapters.** Dioxus only. `chorale-leptos` keeps the 0.2.3 keyboard behavior: its cursor can land on a group header row with nothing drawn, and its grouped rows have no treegrid attributes.

### Fixed

- **Dioxus: grouped keyboard navigation and scroll-follow (#51).** The behavior is described in the #51 entry under Changed. Symptoms fixed:
  - In 0.2.3, `↑` from a group's first data row landed on a header with nothing drawn, and `Enter` there did nothing.
  - `←` / `→` and `Tab` could jump the cursor to another row.
  - In `Virtualized` grouped mode the cursor could not pass the page size (50 rows), and a click on a row past it put the cursor on row 49.
  - `Enter` on a grouped data row edited a different row.
  - `Shift` + arrows, `Ctrl`/`Cmd` + `A`, copy, paste, fill and `Enter` on the detail expander resolved grouped rows through the ungrouped view, so they acted on other rows.
  - With a cell active, `Enter` in a filter input, on a checkbox or on a pagination or export button started a cell edit.
  - `Enter` on a control a custom cell renderer puts in an editable cell also opened that cell's editor, in grouped and ungrouped tables.
  - Arrowing down let the active row leave the screen for several presses before anything scrolled.
  - In `Virtualized` mode with the built-in header, `Ctrl` + `End` could leave the last row partly below the table's edge: the browser clamped the far jump's scroll write and scroll-follow took the clamp for a user scroll. Each write now reads back the `scrollTop` the browser applied.
- **Dioxus: a group header with a host renderer keeps its background after a grouped pagination switch (issue 63).** A header that stayed mounted across a switch to `Virtualized` was drawn white (the table surface) instead of `--chorale-group-header-bg`, most visibly when it was the active row. The switch rewrites the header row's inline `style`, and the Dioxus 0.7 web interpreter's style setter drops a `background: var(..)` shorthand on a rewrite. After switching back to `Paged`, such a header also kept the fixed `Virtualized` height and content clip. The host header's `<tr>`, cell and content span now set colors through longhands (`background-color`, `border-bottom-color`) and declare the same properties in both modes (`Paged` with `height: auto`, `overflow: visible` and the like). Host snapshot tests of hook headers will change. The built-in header (hook off) was not affected and its markup is unchanged.
- **Switching grouped pagination on page 0 now redraws the table (dioxus and leptos).** `grouped_pagination` was missing from the memo key behind the grouped view, so a switch made while `page` was already 0 kept showing the other mode's rows: Virtualized rendered only the first page's groups, and DataRowsOnly rendered the whole unsliced tree. The mode is now part of the key in both adapters (PERF-1), and the DOM `scrollTop` is synced to 0 on the switch.
- **`collapse_all_groups` collapses every group in the default `DataRowsOnly` paging (core).** It used to collect group keys from the current page only, so groups past that page stayed open. It now walks the full grouped tree. `expand_all_groups` was not affected.
- **A remounted `Table` restores its saved scroll offset, and a page change always lands at the top.** On mount the page effect forced the DOM `scrollTop` to 0 while `state.scroll_top` kept the saved offset, so a table remounted with saved state showed blank spacers. It now writes the state's `scroll_top` on mount only (via the pure `sync_scroll_js` helper) and a literal 0 on every later page change. Caveat: before this release the effect always wrote 0 on mount, so a host that seeds a nonzero `scroll_top` into the state it mounts with now gets that offset on first paint. A host that writes `page` through `handle.signal()` no longer depends on `scroll_top` being 0 at that moment, as long as the DOM offset differs from 0 (a write that leaves both at 0 fires no scroll event, so a stale state offset can remain). The `set_rows` docs now say it drops selection and scroll, and that hosts patch single rows with `update_row`.

## [0.2.3] — 2026-06-17

Dogfooding fixes + a small feature surface, surfaced while using chorale in a real consumer.

### Fixed

- **Nested-grouping expand/collapse no longer drops the parent header (#36).** With two-level grouping in the default `DataRowsOnly` pagination mode, expanding a depth-0 group whose children stayed collapsed made the parent header vanish — its (collapsed) child headers took its slot — and it only reappeared once a grandchild was expanded. Root cause is in `chorale-core`: `paginate_grouped` kept an *expanded* header only when its subtree contained a data row on the current page. An expanded parent with all children collapsed has no visible data rows in its subtree, so it was dropped, while its collapsed child headers (which always render) stayed. An expanded header is now also kept when its subtree contains a collapsed descendant header — i.e. whenever any descendant will render — so ancestors of any visible row always render. Because the bug was in shared core, **both adapters were affected and both are fixed** (an earlier diagnosis that pinned it on Dioxus keying and called Leptos unaffected was wrong). Group headers still key on their `GroupKey` and data rows on their `RowId` for stable identity. Verified in both the Dioxus and Leptos QA harnesses plus a core regression test; the combined `examples/nested-collapse-qa` harness exercises it.

### Added

- **Expand-all / collapse-all group toggle.** New opt-in `group_expand_toggle` prop on `<Table>` (both adapters). When the table is grouped, a chevron control (`▶` collapsed / `▼` expanded, a step larger than the per-row group arrows and aligned directly above them) appears at the left of the first column header: clicking it expands every group at all depths, and clicking again collapses them all. The icon and its `title` / `aria-label` reflect the current state, and the click stops propagation so it never triggers that column's sort. Off by default and a no-op when the table is not grouped; backed by the existing `expand_all_groups` / `collapse_all_groups` transitions. Dioxus + Leptos.
- **Badge palette: `blue`, `purple`, `orange` + a custom-color escape hatch (#33).** The built-in palette was green/yellow/red/gray only; other colors silently rendered as gray. Added three first-class CSS-variable-backed colors (`--chorale-badge-<color>-bg/-text`) and an escape hatch — any other key resolves to `--chorale-badge-<key>-bg/-text` with the neutral default as the nested fallback, so consumers extend the palette via CSS without forking. Dioxus + Leptos.
- **Per-row conditional styling hook `row_class` (#32).** New `Table` prop taking a `Fn(&TRow) -> Option<String>` whose class is appended to each data row's `<tr>`; composes with selection, grouping, and virtualization. The predicate is consumer code; the core stays I/O-free. Dioxus + Leptos.
- **Set-filter with OR-contains for list-valued cells (#35).** New `FilterKind::MultiSelectContains { options, separator }` (+ matching `FilterValue`). The cell text is split on `separator` and a row matches when ANY token is among the picked options (per-value OR / set-intersection), so a list column like "Applies to: a, b, c" gets a real per-value picker — distinct from `Text`'s raw substring. Same checkbox UI as `MultiSelect`. Dioxus + Leptos.
- **Per-group "select all" (#31).** New filter-aware `chorale-core` transitions `toggle_select_group` and `group_selection_state` (None/Partial/All), driving a tri-state checkbox in the group header when selection is enabled (Dioxus sets the native `indeterminate` property; Leptos uses `prop:indeterminate`). Selecting a group never touches filtered-out rows or other groups.

### Docs

- **`CellRenderer` `Send + Sync` + interactive cells (#34).** Documented why a cell renderer cannot capture a Dioxus signal (signals are `!Sync`) and the working pattern: return a small component that reads the signal from context instead of capturing it.

## [0.2.2] — 2026-06-14

### Added

- **Row-set mutation API.** New pure transitions in `chorale-core` (re-exported from the crate root): `set_rows`, `insert_row`, `append_rows`, `remove_row`, and `remove_rows`. Until now `chorale-core` had only `update_row` (replace one row's *content*); these mutate the row *set* itself, which is what a consumer with live or streaming data needs. Each transition reconciles all derived state so `TableState` stays coherent: `RowId`-based state (selection, `expanded_rows`, editing) drops removed ids; index-based state (`active_cell`, `range_selection`, `row_heights`) clears; `page` and `loaded_row_count` reset or clamp so the view never sits past the new end; and `data_generation` bumps. `append_rows` is the gentle case (no `RowId` is removed, so selection/expanded/editing survive) and an empty input is a no-op. Both adapters' `UseTableHandle` gain matching wrappers: `set_rows`, `insert_row(position, id, row)` (0 = prepend, past the end = append), `append_rows`, `remove_row(id)`, and `remove_rows(&[RowId])`. Both QA harnesses gain a "Row mutation" control group (Append row, Insert at top, Remove selected, Reset dataset) plus a live row count, so each transition is exercisable by hand. Fully additive.
- **Full keyboard navigation for master/detail (child) tables.** The detail-expander chevron is now a real, keyboard-navigable column rather than a mouse-only control. A reserved `DETAIL_EXPANDER_COLUMN` id and a new `detail_column_enabled` flag on `TableState` (set by the adapter when a `detail_renderer` is configured) prepend the chevron to the keyboard column order. New transitions back the behavior: `toggle_active_row_expansion`, `set_detail_column_enabled`, `ensure_active_cell` (selects the first navigable cell on focus-in), and `is_active_cell_editable`. The interaction model: `ArrowLeft` from the first data column lands the active cell on the chevron, `Enter` there expands or collapses the row, `Tab` (while the chevron is highlighted) descends into an open sub-table, and `Esc` returns to the parent. Tabbing from a data cell does not enter the sub-table, so the chevron is the single, predictable doorway. Arrow navigation skips over full-width detail-panel rows rather than landing on them. Both adapters' `UseTableHandle` gain `set_detail_column_enabled` and `ensure_active_cell`. Additive; tables without a `detail_renderer` are unaffected.

### Fixed

- **Detail-expander (chevron) column header now carries the header underline (both adapters).** The 0.2.1 fix for #21 over-corrected: removing the chevron header's `border-bottom` left a visible *gap* in the header underline directly above the chevron column, which read worse than the stray segment it was avoiding. The chevron header now carries the same `border-bottom` as every other header cell, so the underline is continuous across all columns.
- **Leptos: row-selection checkbox is now centered in its column.** The selection cell was missing `text-align: center` (the Dioxus adapter already had it), so checkboxes sat left-aligned and misaligned with the centered header checkbox.
- **Dioxus: header underline no longer disappears when Sort is toggled.** Enabling sort added `cursor: pointer` to the header cell's inline style; because the `<th>` key did not include sort state, Dioxus 0.7 diffed the style in place and unreliably dropped the `border-bottom` declaration, erasing the underline under every data column. The `<th>` key now includes `is_sortable`, so it is recreated (not in-place diffed) when sort toggles and the underline holds.

### Documentation

- New `docs/keyboard-navigation.md` with the complete key reference, and a "Keyboard navigation" section added to the README.

## [0.2.1] — 2026-06-12

### Fixed

- **Group-header aggregates were computed but never rendered (both adapters).** Core computed each group's per-column aggregates (`GroupedRow::Header.aggregates`) and the README/CHANGELOG advertised "aggregators appear in group header rows," but `chorale-leptos` never received the values and `chorale-dioxus` took them as an unused `_aggregates` parameter — so grouping showed no totals. Both adapters now render a per-column aggregate summary in the group-header row (e.g. `Σ Salary: $147,520,249`), formatting each value through the same renderer / `RenderKind` the data cells use so currency and number formatting match. A short prefix (`Σ`, `avg`, `min`, `max`, `count`) hints at the aggregator.
- **`AggregatorKind::Sum` of an all-integer column now returns `CellValue::Integer` instead of `CellValue::Float`.** A `Float` sum bypassed thousands-separator formatting (rendering `147520249.00` instead of `147,520,249`) and broke integer-only cell renderers. Sums fall back to `Float` only when a `Float` value actually contributed (or the total exceeds the exact-integer range of `f64`).
- **Dioxus: selected rows were not visually highlighted (#20).** The selected-row background was set as an inline `background` declaration on the `<tr>`, but Dioxus 0.7's inline-style diff reliably updates CSS custom properties while dropping standard-property changes on `<tr>` — confirmed by reading the live DOM (a selected row kept the updated selected divider custom property but a stale/absent `background`). The highlight now rides a `data-chorale-row-selected` attribute plus a stylesheet rule in `theme_stylesheet()`; data attributes diff reliably, so selected rows paint correctly (matches the Leptos adapter).
- **Detail-expander (chevron) column header drew a stray underline (#21).** The empty 24px expander column header carried a `border-bottom`, drawing a line under an empty utility column. Removed it in both adapters (header and filter rows) so the header underline begins at the first data column.

### Changed

- QA harness grouping toggle renamed **"Group by Role" → "Grouping & Aggregation"** to reflect that aggregates now render.

## [0.2.0] — 2026-06-12

### Added

- **Select cell-editor (`EditorKind::Select { options }`).** A native `<select>`
  dropdown editor constrained to a fixed set of options; the committed value is the
  chosen option string, so a closed category/status set cannot be mistyped —
  membership is enforced by construction, no free-text entry. Wired in both
  adapters' editor paths: `chorale-dioxus` renders the `<select>` and commits on
  change through `on_commit_edit` (validate → commit, Esc cancels);
  `chorale-leptos` renders the `<select>` mirroring its text-editor path. Demoed on
  the **Role** column of both QA harnesses (`qa-harness`, `leptos-qa-harness`) when
  the editing toggle is on. Columns without `.editor(...)`, and the other
  `EditorKind` variants, are unaffected. (`EditorKind` is `#[non_exhaustive]`, so
  the new variant is a non-breaking addition.)
- **Row-aware cell renderers.** New `RowCellRenderer<TRow>` type (`Fn(&TRow, &CellValue) -> Element` in Dioxus / `-> AnyView` in Leptos), `RowCellRenderers<TRow>` per-column map, and `row_cell_renderers` prop on `Table`. Per-column precedence: `row_cell_renderers` > `cell_renderers` > the column's `RenderKind`. Enables composite cells (avatar + name), action columns, and link cells that need sibling fields on the row. Fully additive: the value-only `CellRenderer` / `CellRenderers` / `cell_renderers` API is unchanged.
- **`on_row_click` prop on `Table`** (`Option<Callback<RowId>>`, default `None`). Fires with the row's `RowId` on a plain left-click on any data cell of a data row. Ctrl/Cmd/Shift-clicks remain range-selection operations; clicks on the selection checkbox, the detail-expander chevron, and cells in edit mode do not fire it. `None` preserves prior behavior exactly.
- **Light / dark theming out of the box.** New `Theme` enum in `chorale-core` (`Light` default / `Dark` / `Custom`) and a `theme` prop on `<Table>` in both adapters. `Theme::Light` and `Theme::Dark` are built in: the table injects a shipped CSS-variable stylesheet (`theme_stylesheet()`, ~39 `--chorale-*` tokens with light + dark blocks) on mount and sets `data-chorale-theme` on its root, so `theme=Theme::Dark` themes the entire table — header, body rows, toolbars, frozen cells, selection toolbar, and master/detail sub-tables — with no configuration. `Theme::Light` uses the historical hardcoded colors verbatim, so it is a pixel-identical no-op upgrade. `Theme::Custom` suppresses the injected stylesheet, leaving the `--chorale-*` tokens for the consumer to define (brand palette, additional themes, system-preference switching); nested tables inherit the parent's tokens via the CSS cascade. Both QA harnesses gain a runtime dark-mode toggle. Fully additive — the prop defaults to `Theme::Light`.

### Fixed

- **Leptos: fixed-row-height rows rendered taller than `row_height`, causing a scroll "bounce" at the bottom.** The fixed-mode cell set `height:{row_height}px` without `box-sizing:border-box`, so cell padding + border leaked past `row_height` (rows rendered ~57px against a 40px `row_height`). The virtualization spacer math reserves exactly `row_height` per row, so as the rendered:spacer row ratio shifted during scroll the container `scrollHeight` wobbled and collapsed toward the bottom, clamping `scrollTop` upward — felt as a bounce on a trackpad. Added `box-sizing:border-box` to the fixed-mode data and editor cell branches so each row is exactly `row_height` and `scrollHeight` stays constant top-to-bottom. Matches the `chorale-dioxus` cell branches, which already set border-box. Variable-row-height mode is unaffected (it measures each row's natural height).
- **CHANGELOG: `detail_renderer` prop type corrected.** The 0.2.0 master/detail
  entry described the prop as `EventHandler<TRow, Element>`; the actual
  `chorale-dioxus` `<Table>` prop is `Callback<TRow, Element>`
  (`chorale-dioxus/src/components.rs`). Corrected in the 0.2.0 entry below.

### ⚠ Breaking changes

**`toggle_sort` requires a `SortAction` parameter.** Multi-column sort (Item 11.0a) added a `SortAction` enum (`Replace` / `Append`) to distinguish "click a header" (replace the sort list) from "Shift-click a header" (append to it). Every call to `toggle_sort` must now pass an action.

```rust
// v0.1.0
state.toggle_sort(ColumnId("name"));
handle.toggle_sort(ColumnId("name"));

// v0.2.0 — pass SortAction::Replace for prior single-column behavior
use chorale_core::SortAction;
state.toggle_sort(ColumnId("name"), SortAction::Replace);
handle.toggle_sort(ColumnId("name"), SortAction::Replace);
```

Affects both the `chorale_core::toggle_sort` free function and the `UseTableHandle::toggle_sort` method in `chorale-dioxus` and `chorale-leptos`. No silent migration is possible — the compiler will flag every site.

### Added

**`chorale-core`**
- `#![warn(missing_docs)]` on the crate root; all public items carry doc-comments.
- Unit-test coverage: 182 tests across `state`, `types`, `transitions`, `views`, `labels`.
- **Multi-column sort (Item 11.0a).** `SortAction` enum (`Replace` / `Append`); `toggle_sort` accepts an action parameter. `SortState` carries priority index for badge rendering.
- **Infinite scroll (Item 11.0b).** `PaginationMode` enum (`Pages` / `InfiniteScroll`); `loaded_row_count` field on `TableState`; `set_pagination_mode`, `load_more_rows` transitions; `visible_view` branches on mode.
- **User-overridable labels (Item 11.0c).** `Labels` struct (`#[non_exhaustive]`) with all user-visible strings and a `page_count` closure for token-reordering languages.
- **Variable-row-height virtualization (Item 6).** `row_heights: HashMap<RowId, f64>` on `TableState`; `visible_window_variable` in `views`.
- **In-cell editing (Item 7).** `EditorKind` enum on `ColumnDef`; `EditTarget`, `CommittedEdit` types; `start_edit`, `commit_edit`, `cancel_edit`, `next_editable_cell`, `prev_editable_cell` transitions.
- **Grouping and aggregation (Item 8).** `grouping: Vec<ColumnId>`, `collapsed_groups: HashSet<GroupKey>` on `TableState`; `GroupKey`, `GroupedRow`, `GroupedPaginationMode`; `AggregatorKind` on `ColumnDef`; `set_grouping`, `toggle_group`, `expand_all_groups`, `collapse_all_groups` transitions; `visible_grouped_view`.
- **Column reorder (Item 9).** `column_order: Vec<ColumnId>` on `TableState`; `move_column` transition.
- **Frozen columns (Item 10).** `FrozenSide` on `ColumnDef`; `frozen_left_columns`, `frozen_right_columns`, `scrollable_columns` view helpers.
- **Master/detail (sub-tables, Item 12).** Expandable rows reveal a per-row
  detail panel. `expanded_rows: HashSet<RowId>` on `TableState`;
  `toggle_row_expansion`, `collapse_all_rows` transitions; `RenderRow<TRow>`
  view-stream enum with `DetailPanel { parent_row_id }` injection from
  `visible_view`. Optional `detail_renderer: Callback<TRow, Element>`
  prop on `<Table>` — when set, a 24px chevron column appears at index 0 and
  detail panels render as a full-width `<tr><td colspan>` directly under
  their parent. Consumer mounts a child `<Table>` (or any `Element`) inside
  the renderer for the nested-grid use case. Variable-height virtualization
  handles panel height via the v0.2.0 path.

  Originally routed to v0.3.0 Tier 2 (gap-analysis line 209); pulled into
  v0.2.0 on 2026-06-06 for a consumer-app dependency.
- **XLSX export (Item 18).** `to_xlsx` serializes the full post-filter / post-sort
  dataset to an Excel-compatible `.xlsx` workbook. Behind a `xlsx` Cargo feature
  (`chorale-core/xlsx` + `chorale-dioxus/xlsx`) so consumers who don't need it
  don't pull in the `rust_xlsxwriter` dependency. Mirror prop `xlsx_export: bool`
  on `<Table>` shows an "Export Excel" button in the pagination footer with the
  same styling as `csv_export`; a standalone `ExportXlsxButton` component is
  also re-exported for layouts that want the button elsewhere. Per-column
  `Currency`, `Date`, and `Number` render kinds map to native Excel cell formats.
- `StateError::InvalidModeForTransition`, `StateError::UnknownColumnId` variants.
- `NaiveDate` re-export so adapter crates do not need a direct `chrono` dependency.

**`chorale-dioxus`**
- `UseTableHandle::selected_ids() -> Vec<RowId>` and `selection_count() -> usize`.
- `UseTableHandle::move_column`, `set_pagination_mode`, `load_more_rows`, `set_grouping`, `toggle_group`, `expand_all_groups`, `collapse_all_groups`, `start_edit`, `commit_edit`, `cancel_edit` methods.
- `Table` props: `column_reorder_enabled`, `frozen_column_z_index`, `group_header_class`, `infinite_scroll_threshold_px`, `labels`, `selection_toolbar`, `validate_edit`, `on_commit_edit`.
- PERF-1 two-level memo: `view_key` tracks cheap fields; scroll/selection no longer retrigger the filter/sort/paginate pipeline.
- `#![warn(missing_docs)]` on the crate root.
- Unit-test coverage: 50 tests.

**`chorale-leptos` (new crate, Item 11.5)**
- `use_chorale_table(rows: Vec<TRow>, columns: Vec<ColumnDef<TRow>>) -> UseTableHandle<TRow>` — hook that wraps `TableState` in a Leptos `RwSignal`. Takes `Vec<TRow>` (assigns `RowId`s internally).
- `UseTableHandle<TRow>: Copy` — thin `RwSignal` wrapper with one typed method per core transition.
- `Table` component — same feature set as `chorale-dioxus`: sort headers, filter row, PERF-1 two-level memo virtualization, pagination, infinite scroll, selection, `selection_toolbar` slot, column visibility toolbar, CSV export, column resize, column reorder, grouping, frozen columns, in-cell editing, i18n labels.
- `CellRenderers`, `CellRenderer` (`Arc<dyn Fn(&CellValue) -> AnyView + Send + Sync>`), `ValidateEditFn`, `EditValidation` public types.
- WASM-only `trigger_csv_download` behind `#[cfg(target_arch = "wasm32")]`.
- Leptos examples (Item 11.7): `leptos-basic`, `leptos-with-selection`, `leptos-with-custom-cells`, `leptos-with-column-resize`, `leptos-virtualized-10k-rows`, `leptos-virtualized-1m-rows`, `leptos-qa-harness`.

**`chorale-derive` (new crate, Item 11.0d)**
- `#[derive(TableRow)]` proc-macro generates `fn chorale_columns() -> Vec<ColumnDef<Self>>` from struct fields.
- Supported attributes: `#[chorale(header = "…")]`, `#[chorale(sortable)]`, `#[chorale(filter = "text|multi_select|numeric_range|date_range|boolean")]`, `#[chorale(initial_width = N.0)]`, `#[chorale(alignment = "left|center|right")]`, `#[chorale(render_kind = "number|currency")]`, `#[chorale(skip)]`.

**Examples**
- All 7 Dioxus examples updated for v0.2.0 features.
- 7 new Leptos examples (`leptos-*`) mirroring every Dioxus example.

### Documentation
- `CHANGELOG.md` — this file.
- `docs/QA.md` — extended with v0.2.0 feature verification recipes and a Leptos vs Dioxus behavioral parity checklist.
- README updated: v0.2.0 features, Leptos quickstart, framework comparison table, updated architecture section.

### Documentation
- `CHANGELOG.md` created with full v0.1.0 backfill.
- `docs/QA.md` — manual verification guide with 10 sections covering all v0.1 features.
- `docs/perf-2026-06-04-fine-grained-reactivity.md` — decision record for the PERF-1 two-level memo strategy.

---

## [0.1.0] — 2026-06-03

### Added

**`chorale-core`**
- `TableState<TRow>` — unified, serializable table state struct with immutable-return transitions (CHORALE-CORE-2).
- Sort: single-column ASC/DESC/none cycle via `toggle_sort`. Comparison routes through the column's `CellValue` accessor.
- Filter: per-column typed `FilterKind` on `ColumnDef`. Five kinds: `Text` (case-insensitive substring), `MultiSelect` (set membership with static options), `NumericRange` (dual bound), `DateRange` (dual bound), `Boolean` (tri-state).
- Pagination: `set_page`, `set_page_size`, `total_pages()`, `filtered_row_count()`. Page change resets `scroll_top` to 0.
- Selection: `set_selection`, `toggle_select_all`. Selection persists by stable `RowId` across sort/filter/page changes.
- Column visibility: `set_column_visibility`, `is_column_visible`.
- Column resize: `set_column_width`.
- Fixed-row-height virtualization: `visible_window` computes start/end row indices and top/bottom spacer heights from `scroll_top`, `viewport_height`, and `row_height`.
- CSV export: `to_csv` serializes the full post-filter/post-sort dataset to RFC 4180 format.
- `CellValue` enum: `Text`, `Integer`, `Float`, `Boolean`, `Date`, `DateTime`, `Empty`. Implements `cmp_for_sort` and `matches_filter`.
- `RowId(Uuid)` and `ColumnId(&'static str)` newtypes (ROBUSTNESS-1).

**`chorale-dioxus`**
- `use_table` hook: initializes a `Signal<TableState<TRow>>` and returns a `UseTableHandle<TRow>`.
- `UseTableHandle<TRow>`: `Copy` typed handle with methods for every core transition (`toggle_sort`, `set_filter`, `set_page`, `set_page_size`, `set_selection`, `toggle_select_all`, `set_column_visibility`, `set_column_width`, `set_scroll`, `update_row`).
- `Table<TRow>` component with props: `handle`, `sort_enabled`, `filter_enabled`, `selection_enabled`, `cell_renderers`, `column_toolbar`, `csv_export`, `resize_enabled`.
- `CellRenderers`: per-column `Arc<dyn Fn(&CellValue) -> Element>` custom render map.
- `RenderKind::Badge`: declarative pill rendering with per-value color variants via `BadgeVariantMap`.
- Sticky column headers, fixed-row-height virtualization, `overflow-anchor: none` scroll container, synchronous `scroll_top` reads.
- Row separators via `inset box-shadow` so each row consumes exactly `row_height` pixels.
- DOM `scrollTop` reset on page change (prevents blank spacer view after pagination).

**Examples (7 crates)**
- `examples/basic` — sort + text filter on a 50-row dataset.
- `examples/with-selection` — per-row checkboxes and select-all with live count display.
- `examples/with-custom-cells` — `Badge` vs `CellRenderers` side by side.
- `examples/with-column-resize` — drag-to-resize column borders.
- `examples/virtualized-10k-rows` — 10,010 rows (covers partial last-page edge case).
- `examples/virtualized-1m-rows` — 1M-row stress test.
- `examples/qa-harness` — all features behind runtime toggles for manual QA.

### Notes
- 79 unit tests at release: `chorale-core` 43, `chorale-dioxus` 33, `qa-harness` 3.
- v0.1 does not support variable-row-height virtualization (deferred to v0.2.0, VIRT-1).
- Published to crates.io: `chorale-core 0.1.0`, `chorale-dioxus 0.1.0`.

---

## [0.1.0-patch] — 2026-06-03

### Fixed
- **chorale-dioxus:** Deselected rows retained blue highlight after checkbox toggled off. The deselected branch of `data_tr` emitted `style=""` which Dioxus 0.7's attribute diff did not reliably propagate as "unset". Fixed by emitting `background: transparent` explicitly so the deselected state always overrides the prior inline style. (`0dea27f`)

[Unreleased]: https://github.com/zernst3/rust-chorale/compare/v0.3.1...HEAD
[0.3.1]: https://github.com/zernst3/rust-chorale/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/zernst3/rust-chorale/compare/v0.2.3...v0.3.0
[0.2.0]: https://github.com/zernst3/rust-chorale/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/zernst3/rust-chorale/releases/tag/v0.1.0
