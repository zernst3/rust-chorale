use std::collections::HashMap;
use std::sync::Arc;

use crate::column::ColumnDef;
use crate::types::{
    ActiveCell, ColumnId, EditTarget, FilterValue, GroupKey, GroupedPaginationMode, PaginationMode,
    RowId, SortState,
};

/// The result of `visible_window()`: which rows to render and how large the
/// top/bottom spacer divs should be so the scrollbar reflects the full list.
///
/// Defined in recon-2 § 2.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VirtualWindow {
    /// First row index to render (inclusive), within the post-sort/post-filter
    /// / post-pagination visible rows slice.
    pub start_index: usize,
    /// Last row index to render (inclusive).
    pub end_index: usize,
    /// Height of the top spacer div in pixels.
    pub top_pad_px: f64,
    /// Height of the bottom spacer div in pixels.
    pub bottom_pad_px: f64,
}

/// Complete, serializable state for one table instance.
///
/// All state transitions take `&TableState<TRow>` and return a fresh
/// `TableState<TRow>` (CHORALE-CORE-2).  No `&mut self` methods here.
///
/// Per the work-queue spec (v0.1-core § 1).
#[non_exhaustive]
pub struct TableState<TRow: Clone> {
    /// The full dataset as `(RowId, row)` pairs. `RowId` is stable across
    /// sort, filter, and pagination so selection + edits survive reordering.
    ///
    /// Wrapped in `Arc` so `state.clone()` is O(1) on this field — most
    /// transitions never touch rows, so they pay only a refcount bump.
    /// The one mutating path is `update_row`, which uses `Arc::make_mut`
    /// for copy-on-write. Read access works unchanged via `Deref` to
    /// `Vec<(RowId, TRow)>`.
    pub rows: Arc<Vec<(RowId, TRow)>>,
    /// Column definitions in display order. Accessor closures are stored here.
    pub columns: Vec<ColumnDef<TRow>>,
    /// Active sort states. Empty vec = natural (insertion) order. In v0.1.0
    /// at most one element is used; future multi-column sort will populate
    /// more than one element without a type-breaking change.
    pub sort: Vec<SortState>,
    /// Active filters keyed by `ColumnId`. Missing entry = no filter.
    pub filters: HashMap<ColumnId, FilterValue>,
    /// Row IDs that are currently selected.
    pub selection: Vec<RowId>,
    /// Zero-based current page index.
    pub page: usize,
    /// Rows per page. Must be > 0.
    pub page_size: usize,
    /// Column visibility overrides. Missing entry = visible.
    pub column_visibility: HashMap<ColumnId, bool>,
    /// Column width overrides in px. Missing entry = `initial_width` or auto.
    pub column_widths: HashMap<ColumnId, f64>,
    /// Explicit column render order.
    ///
    /// Empty (default) = definition order. When non-empty, columns render in
    /// this order; IDs not listed are appended at the end in definition order
    /// so newly-added columns always appear.
    pub column_order: Vec<ColumnId>,
    /// Which cell (if any) is currently open for in-cell editing.
    ///
    /// `start_edit` sets this; `commit_edit` and `cancel_edit` clear it.
    /// Only one cell can be in edit mode at a time; opening a second cell
    /// implicitly cancels the first (no orphaned lock).
    pub editing: Option<EditTarget>,
    /// Per-row height cache for variable-row-height virtualization (VIRT-2).
    ///
    /// Keyed by row index within the current post-filter/sort/paginated page view.
    /// Empty map → all rows use the fixed `row_height` fallback.
    /// Invalidated automatically by `toggle_sort`, `set_filter`, and `set_page`
    /// (indices shift on any of those transitions).
    pub row_heights: HashMap<usize, f64>,
    // --- Virtualization fields (VIRT-1) ---
    /// Current scroll offset of the scroll container in px.
    pub scroll_top: f64,
    /// Visible height of the scroll container in px.
    pub viewport_height: f64,
    /// Fixed row height in px. v0.1 only supports fixed-height rows.
    pub row_height: f64,
    /// Number of rows to render beyond the visible window on each side
    /// (overscan). Defaults to 3 per recon-2 § 2.
    pub buffer_rows: usize,
    /// Whether rows are shown in fixed-size pages or accumulated via scroll.
    ///
    /// Defaults to `PaginationMode::Pages` (v0.1.0 behavior). Set to
    /// `PaginationMode::InfiniteScroll` to enable the accumulating-rows mode.
    pub pagination_mode: PaginationMode,
    /// In `PaginationMode::InfiniteScroll`, how many post-filter-sort rows are
    /// currently "loaded" (visible to the user). Grows by `page_size` each
    /// time `load_more_rows` is called. In `Pages` mode, always 0.
    pub loaded_row_count: usize,
    /// Ordered list of columns to group by. Empty = no grouping.
    ///
    /// The first element is the outermost group; subsequent elements create
    /// nested subgroups. Set via [`crate::transitions::set_grouping`].
    pub grouping: Vec<ColumnId>,
    /// Group keys that are currently collapsed. Empty = all expanded.
    ///
    /// When a key is present, `visible_grouped_view` omits that group's data
    /// rows. Toggle via [`crate::transitions::toggle_group`].
    pub collapsed_groups: std::collections::HashSet<GroupKey>,
    /// Row IDs that are currently expanded (showing a detail panel below them).
    /// Mirrors `collapsed_groups` but opt-IN: rows default to collapsed.
    /// Empty default. Toggled by `toggle_row_expansion`.
    pub expanded_rows: std::collections::HashSet<RowId>,
    /// Whether the leading detail-expander column participates in keyboard
    /// navigation as a focusable column (issue #17). The adapter sets this when
    /// a `detail_renderer` is configured. When `true`, [`DETAIL_EXPANDER_COLUMN`]
    /// is prepended to the keyboard column order: `ArrowLeft` from the first
    /// data column lands the active cell on the chevron, where Enter toggles
    /// the row's panel and Tab descends into an open sub-table.
    ///
    /// [`DETAIL_EXPANDER_COLUMN`]: crate::DETAIL_EXPANDER_COLUMN
    pub detail_column_enabled: bool,
    /// How pagination interacts with grouped rows. Defaults to `DataRowsOnly`.
    ///
    /// `DataRowsOnly`: page controls count data rows only; headers repeat on
    /// each page that contains their rows. `Virtualized`: pagination disabled
    /// while grouping is active; the full grouped tree is rendered.
    pub grouped_pagination: GroupedPaginationMode,
    /// The cell that currently holds keyboard focus, if any.
    ///
    /// `None` on mount; becomes `Some` on first arrow key press or cell click.
    /// Set via `set_active_cell` / `move_active_cell` transitions. The adapter
    /// renders a focus ring (CSS `--chorale-active-cell-outline`) on the cell
    /// whose `(row_idx, column_id)` matches this field.
    pub active_cell: Option<ActiveCell>,
    /// Currently selected cell ranges (multi-rect).
    ///
    /// Empty vec = no range active. Each `RangeSelection` is an anchor/focus
    /// pair of `(row_idx, ColumnId)`. Set via `start_range_selection` /
    /// `extend_range_to` / `add_disjoint_range` / `select_all` /
    /// `clear_range_selection`.
    pub range_selection: Vec<crate::range::RangeSelection>,
    /// Monotonic counter bumped whenever the underlying row data mutates
    /// (currently: `update_row`). Adapters cache derived views (visible
    /// slices, etc.) keyed on cheap signals like `rows.len()` and miss row
    /// CONTENT changes — including in-cell edits where the row count
    /// stays constant. Tracking this counter in such cache keys forces a
    /// recompute on every row mutation without paying the O(n) cost of
    /// re-hashing the full dataset per render.
    pub data_generation: u64,
}

impl<TRow: Clone + std::fmt::Debug> std::fmt::Debug for TableState<TRow> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TableState")
            .field("rows", &self.rows)
            .field("sort", &self.sort)
            .field("filters", &self.filters)
            .field("selection", &self.selection)
            .field("page", &self.page)
            .field("page_size", &self.page_size)
            .field("column_visibility", &self.column_visibility)
            .field("column_widths", &self.column_widths)
            .field("column_order", &self.column_order)
            .field("editing", &self.editing)
            .field("row_heights", &self.row_heights)
            .field("scroll_top", &self.scroll_top)
            .field("viewport_height", &self.viewport_height)
            .field("row_height", &self.row_height)
            .field("buffer_rows", &self.buffer_rows)
            .field("pagination_mode", &self.pagination_mode)
            .field("loaded_row_count", &self.loaded_row_count)
            .field("grouping", &self.grouping)
            .field("collapsed_groups", &self.collapsed_groups)
            .field("expanded_rows", &self.expanded_rows)
            .field("detail_column_enabled", &self.detail_column_enabled)
            .field("grouped_pagination", &self.grouped_pagination)
            .field("active_cell", &self.active_cell)
            .field("range_selection", &self.range_selection)
            .field("data_generation", &self.data_generation)
            .finish_non_exhaustive()
    }
}

impl<TRow: Clone> Clone for TableState<TRow> {
    fn clone(&self) -> Self {
        Self {
            rows: self.rows.clone(),
            columns: self.columns.clone(),
            sort: self.sort.clone(),
            filters: self.filters.clone(),
            selection: self.selection.clone(),
            page: self.page,
            page_size: self.page_size,
            column_visibility: self.column_visibility.clone(),
            column_widths: self.column_widths.clone(),
            column_order: self.column_order.clone(),
            editing: self.editing,
            row_heights: self.row_heights.clone(),
            scroll_top: self.scroll_top,
            viewport_height: self.viewport_height,
            row_height: self.row_height,
            buffer_rows: self.buffer_rows,
            pagination_mode: self.pagination_mode,
            loaded_row_count: self.loaded_row_count,
            grouping: self.grouping.clone(),
            collapsed_groups: self.collapsed_groups.clone(),
            expanded_rows: self.expanded_rows.clone(),
            detail_column_enabled: self.detail_column_enabled,
            grouped_pagination: self.grouped_pagination,
            active_cell: self.active_cell,
            range_selection: self.range_selection.clone(),
            data_generation: self.data_generation,
        }
    }
}

impl<TRow: Clone> TableState<TRow> {
    /// Create a `TableState` with sensible defaults.
    ///
    /// - `page_size = 50`, `page = 0`
    /// - `row_height = 40.0` px, `viewport_height = 500.0` px
    /// - `buffer_rows = 3` (overscan rows rendered beyond the visible window)
    /// - No active sort, filters, selection, or column overrides.
    /// - `active_cell = None`, `range_selection = []`.
    ///
    /// # Example
    ///
    /// ```rust
    /// use chorale_core::{TableState, RowId};
    ///
    /// // An empty table; rows and columns are typically provided by the host app.
    /// let state: TableState<String> = TableState::new(vec![], vec![]);
    /// assert_eq!(state.page, 0);
    /// assert_eq!(state.page_size, 50);
    /// assert_eq!(state.row_height, 40.0);
    /// ```
    #[must_use]
    pub fn new(rows: Vec<(RowId, TRow)>, columns: Vec<ColumnDef<TRow>>) -> Self {
        Self {
            rows: Arc::new(rows),
            columns,
            sort: vec![],
            filters: HashMap::new(),
            selection: Vec::new(),
            page: 0,
            page_size: 50,
            column_visibility: HashMap::new(),
            column_widths: HashMap::new(),
            column_order: vec![],
            editing: None,
            row_heights: HashMap::new(),
            scroll_top: 0.0,
            viewport_height: 500.0,
            row_height: 40.0,
            buffer_rows: 3,
            pagination_mode: PaginationMode::Pages,
            loaded_row_count: 0,
            grouping: vec![],
            collapsed_groups: std::collections::HashSet::new(),
            expanded_rows: std::collections::HashSet::new(),
            detail_column_enabled: false,
            grouped_pagination: GroupedPaginationMode::DataRowsOnly,
            data_generation: 0,
            active_cell: None,
            range_selection: vec![],
        }
    }

    /// Returns `true` if the given column is currently visible.
    ///
    /// Defaults to `true` when no explicit visibility override is set.
    #[must_use]
    pub fn is_column_visible(&self, col: ColumnId) -> bool {
        *self.column_visibility.get(&col).unwrap_or(&true)
    }

    /// Total number of pages given the current filter and page size.
    #[must_use]
    pub fn total_pages(&self) -> usize {
        let filtered = self.filtered_row_count();
        if filtered == 0 {
            return 1;
        }
        filtered.div_ceil(self.page_size)
    }

    /// Number of rows after filters are applied (before pagination).
    #[must_use]
    pub fn filtered_row_count(&self) -> usize {
        if self.filters.is_empty() {
            return self.rows.len();
        }
        self.rows
            .iter()
            .filter(|(_, row)| self.row_passes_filters(row))
            .count()
    }

    /// Whether `row` passes all active filters.
    #[must_use]
    pub(crate) fn row_passes_filters(&self, row: &TRow) -> bool {
        for (col_id, filter) in &self.filters {
            if let Some(col) = self.columns.iter().find(|c| &c.id == col_id) {
                let cell = (col.accessor)(row);
                if !cell.matches_filter(filter) {
                    return false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp, clippy::unwrap_used, clippy::cast_precision_loss)]
mod tests {
    use std::sync::Arc;

    use super::TableState;
    use crate::column::{ColumnDef, FilterKind, RenderKind};
    use crate::types::{Alignment, CellValue, ColumnId, FilterValue, RowId};

    #[derive(Clone, Debug, PartialEq)]
    struct R {
        name: String,
        score: f64,
    }

    fn col_name() -> ColumnId {
        ColumnId("name")
    }
    fn col_score() -> ColumnId {
        ColumnId("score")
    }

    fn make_state_n(n: usize) -> TableState<R> {
        let rows: Vec<_> = (0..n)
            .map(|i| {
                (
                    RowId::new(),
                    R {
                        name: format!("row-{i}"),
                        score: i as f64,
                    },
                )
            })
            .collect();
        let columns = vec![
            ColumnDef::new(col_name(), "Name", |r: &R| CellValue::Text(r.name.clone()))
                .sortable()
                .filter(FilterKind::Text),
            ColumnDef::new(col_score(), "Score", |r: &R| CellValue::Float(r.score))
                .sortable()
                .filter(FilterKind::NumericRange {
                    min: 0.0,
                    max: 100.0,
                    step: 1.0,
                })
                .alignment(Alignment::Right)
                .render_kind(RenderKind::Number),
        ];
        TableState {
            rows: Arc::new(rows),
            columns,
            ..TableState::new(vec![], vec![])
        }
    }

    // ---- TableState::new defaults -----------------------------------------

    #[test]
    fn new_has_correct_defaults() {
        let s: TableState<String> = TableState::new(vec![], vec![]);
        assert_eq!(s.page, 0);
        assert_eq!(s.page_size, 50);
        assert_eq!(s.row_height, 40.0);
        assert_eq!(s.viewport_height, 500.0);
        assert_eq!(s.buffer_rows, 3);
        assert_eq!(s.sort, [] as [crate::types::SortState; 0]);
        assert!(s.filters.is_empty());
        assert_eq!(s.selection, [] as [crate::types::RowId; 0]);
    }

    // ---- total_pages -------------------------------------------------------

    #[test]
    fn total_pages_empty_is_one() {
        let s = make_state_n(0);
        assert_eq!(s.total_pages(), 1);
    }

    #[test]
    fn total_pages_exact_multiple() {
        let mut s = make_state_n(100);
        s.page_size = 10;
        assert_eq!(s.total_pages(), 10);
    }

    #[test]
    fn total_pages_with_remainder() {
        let mut s = make_state_n(101);
        s.page_size = 10;
        assert_eq!(s.total_pages(), 11);
    }

    #[test]
    fn total_pages_single_row() {
        let s = make_state_n(1);
        assert_eq!(s.total_pages(), 1);
    }

    #[test]
    fn total_pages_respects_active_filter() {
        let mut s = make_state_n(10);
        s.page_size = 3;
        // Filter to only "row-0": should give 1 page of 1 row
        s.filters
            .insert(col_name(), FilterValue::Text("row-0".into()));
        assert_eq!(s.total_pages(), 1);
    }

    // ---- filtered_row_count -----------------------------------------------

    #[test]
    fn filtered_row_count_no_filter_returns_all() {
        let s = make_state_n(7);
        assert_eq!(s.filtered_row_count(), 7);
    }

    #[test]
    fn filtered_row_count_with_text_filter() {
        let mut s = make_state_n(5);
        // Rows are "row-0" through "row-4"; filter "row-1" matches only "row-1"
        s.filters
            .insert(col_name(), FilterValue::Text("row-1".into()));
        assert_eq!(s.filtered_row_count(), 1);
    }

    #[test]
    fn filtered_row_count_with_numeric_range() {
        let mut s = make_state_n(10);
        // scores 0..9; keep score >= 5
        s.filters.insert(
            col_score(),
            FilterValue::NumericRange {
                min: Some(5.0),
                max: None,
            },
        );
        assert_eq!(s.filtered_row_count(), 5); // 5,6,7,8,9
    }

    // ---- is_column_visible ------------------------------------------------

    #[test]
    fn is_column_visible_default_is_true() {
        let s = make_state_n(1);
        assert!(s.is_column_visible(col_name()));
    }

    #[test]
    fn is_column_visible_hidden_returns_false() {
        let mut s = make_state_n(1);
        s.column_visibility.insert(col_name(), false);
        assert!(!s.is_column_visible(col_name()));
    }

    #[test]
    fn is_column_visible_explicit_true_returns_true() {
        let mut s = make_state_n(1);
        s.column_visibility.insert(col_name(), true);
        assert!(s.is_column_visible(col_name()));
    }

    // ---- row_passes_filters -----------------------------------------------

    #[test]
    fn row_passes_filters_unknown_column_always_passes() {
        let mut s = make_state_n(1);
        // Filter on a column that doesn't exist in columns → no matching col →
        // filter is skipped → row passes.
        s.filters.insert(
            ColumnId("nonexistent"),
            FilterValue::Text("anything".into()),
        );
        let row = &s.rows[0].1;
        assert!(s.row_passes_filters(row));
    }

    #[test]
    fn row_passes_filters_multiple_filters_all_must_pass() {
        let mut s = make_state_n(5);
        // Both conditions must hold: name contains "row-2" AND score >= 2
        s.filters
            .insert(col_name(), FilterValue::Text("row-2".into()));
        s.filters.insert(
            col_score(),
            FilterValue::NumericRange {
                min: Some(2.0),
                max: None,
            },
        );
        // row-2 (score=2.0) should pass both; row-1 fails name filter.
        let passing: Vec<_> = s
            .rows
            .iter()
            .filter(|(_, r)| s.row_passes_filters(r))
            .collect();
        assert_eq!(passing.len(), 1);
        assert_eq!(passing[0].1.name, "row-2");
    }
}
