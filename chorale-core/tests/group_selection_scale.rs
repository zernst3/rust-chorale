//! Group selection work is bounded by the row count, not by the number of
//! groups times the row count.
//!
//! A grouped, selectable table draws a tri-state checkbox in every group
//! header. Until this test was added, each header's state re-ran the full
//! filter and sort pipeline and then scanned every row, so a table with a few
//! thousand rows in a few hundred groups never finished its first render.
//!
//! The tests count calls to the column accessors (the unit of per-row work in
//! chorale-core) instead of measuring wall time, so they are deterministic on
//! any machine.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicUsize, Ordering};

use chorale_core::{
    group_selection_state, group_selection_states, toggle_select_group, visible_grouped_view,
    CellValue, ColumnDef, ColumnId, GroupKey, GroupSelectionState, GroupedPaginationMode,
    GroupedRow, RowId, SortDirection, SortState, TableState,
};

const ROWS: usize = 10_000;
const GROUPS: usize = 500;

#[derive(Clone, Debug, PartialEq)]
struct Finding {
    rule: String,
    bucket: i64,
    score: i64,
}

/// `rows` rows in `groups` groups, grouped by `rule`, sorted by `score` so the
/// old per-header path paid for a full sort on every header. `bucket` (0 to 2)
/// is there for nested grouping.
fn scale_state_sized(
    counter: &'static AtomicUsize,
    rows: usize,
    groups: usize,
) -> TableState<Finding> {
    let rows: Vec<(RowId, Finding)> = (0..rows)
        .map(|i| {
            (
                RowId::new(),
                Finding {
                    rule: format!("rule-{:03}", i % groups),
                    #[allow(clippy::cast_possible_wrap)]
                    bucket: (i % 3) as i64,
                    #[allow(clippy::cast_possible_wrap)]
                    score: ((i * 7919) % rows) as i64,
                },
            )
        })
        .collect();
    let columns = vec![
        ColumnDef::new(ColumnId("rule"), "Rule", move |r: &Finding| {
            counter.fetch_add(1, Ordering::Relaxed);
            CellValue::Text(r.rule.clone())
        }),
        ColumnDef::new(ColumnId("bucket"), "Bucket", move |r: &Finding| {
            counter.fetch_add(1, Ordering::Relaxed);
            CellValue::Integer(r.bucket)
        }),
        ColumnDef::new(ColumnId("score"), "Score", move |r: &Finding| {
            counter.fetch_add(1, Ordering::Relaxed);
            CellValue::Integer(r.score)
        })
        .sortable(),
    ];
    let mut s = TableState::new(rows, columns);
    s.grouping = vec![ColumnId("rule")];
    s.sort = vec![SortState::new(ColumnId("score"), SortDirection::Desc)];
    s.grouped_pagination = GroupedPaginationMode::Virtualized;
    s
}

/// 10,000 rows in 500 groups.
fn scale_state(counter: &'static AtomicUsize) -> TableState<Finding> {
    scale_state_sized(counter, ROWS, GROUPS)
}

fn header_keys(state: &TableState<Finding>) -> Vec<GroupKey> {
    visible_grouped_view(state)
        .into_iter()
        .filter_map(|r| match r {
            GroupedRow::Header { key, .. } => Some(key),
            _ => None,
        })
        .collect()
}

fn key(rule: &str) -> GroupKey {
    GroupKey::from_values(&[rule])
}

/// One header's state is one unsorted pass over the rows: membership does not
/// depend on the sort order, so no sort is run.
#[test]
fn one_group_selection_state_is_one_unsorted_pass() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let state = scale_state(&CALLS);

    CALLS.store(0, Ordering::Relaxed);
    let st = group_selection_state(&state, &key("rule-007"));
    let calls = CALLS.load(Ordering::Relaxed);

    assert_eq!(st, GroupSelectionState::None);
    println!("group_selection_state, one header: {calls} accessor calls for {ROWS} rows");
    assert!(
        calls <= 2 * ROWS,
        "one group_selection_state call made {calls} accessor calls for {ROWS} rows \
         (bound {}): it is re-running the sort",
        2 * ROWS
    );
}

/// The state of EVERY header comes from one pass, not one pass per header.
#[test]
fn every_header_state_is_one_pass_not_one_per_group() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    let state = scale_state(&CALLS);
    let keys = header_keys(&state);
    assert_eq!(keys.len(), GROUPS);

    CALLS.store(0, Ordering::Relaxed);
    let states = group_selection_states(&state);
    let calls = CALLS.load(Ordering::Relaxed);

    println!(
        "group_selection_states, {} headers: {calls} accessor calls for {ROWS} rows",
        keys.len()
    );
    assert!(
        calls <= 2 * ROWS,
        "group_selection_states made {calls} accessor calls for {ROWS} rows in {GROUPS} groups \
         (bound {}): the work grows with the group count",
        2 * ROWS
    );
    assert_eq!(states.len(), GROUPS);
}

/// The batch answer agrees with the one-group answer for every header, with
/// full, partial and empty selections, nested grouping and a filter.
#[test]
fn batch_states_match_single_group_states() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    // Smaller than the scale fixture: the comparison below runs the
    // one-group path once per header.
    let mut state = scale_state_sized(&CALLS, 600, 50);
    // Nested (rule, then bucket) so depth-1 keys are covered too.
    state.grouping = vec![ColumnId("rule"), ColumnId("bucket")];

    // rule-000 fully selected, rule-001 partly, the rest not.
    let s = toggle_select_group(&state, &key("rule-000"));
    let one_of_001 = s
        .rows
        .iter()
        .find(|(_, r)| r.rule == "rule-001")
        .map(|(id, _)| *id)
        .unwrap();
    let mut s = s;
    s.selection.push(one_of_001);

    let states = group_selection_states(&s);
    assert_eq!(
        states.get(&key("rule-000")),
        Some(&GroupSelectionState::All)
    );
    assert_eq!(
        states.get(&key("rule-001")),
        Some(&GroupSelectionState::Partial)
    );
    assert_eq!(
        states.get(&key("rule-002")),
        Some(&GroupSelectionState::None)
    );
    for k in header_keys(&s) {
        let batch = states.get(&k).copied().unwrap_or(GroupSelectionState::None);
        assert_eq!(batch, group_selection_state(&s, &k), "key {k}");
    }

    // A filter keeps only rule-000 to rule-009: hidden groups have no state.
    let mut filtered = s.clone();
    filtered.filters.insert(
        ColumnId("rule"),
        chorale_core::FilterValue::Text("rule-00".into()),
    );
    let fstates = group_selection_states(&filtered);
    assert!(fstates.keys().all(|k| k.to_string().starts_with("rule-00")));
    assert_eq!(
        fstates.get(&key("rule-001")),
        Some(&GroupSelectionState::Partial)
    );
    for k in header_keys(&filtered) {
        let batch = fstates
            .get(&k)
            .copied()
            .unwrap_or(GroupSelectionState::None);
        assert_eq!(batch, group_selection_state(&filtered, &k), "key {k}");
    }
}
