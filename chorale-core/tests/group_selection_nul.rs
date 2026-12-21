//! `group_selection_states` agrees with `group_selection_state` for every header key,
//! including grouping values that contain a NUL character.
//!
//! `GroupKey` joins its values with NUL without escaping, so a value holding NUL can
//! never be matched by the one-group function. The batch function must not match it
//! either.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

use chorale_core::{
    group_selection_state, group_selection_states, CellValue, ColumnDef, ColumnId, GroupKey,
    GroupSelectionState, RowId, TableState,
};

type Row = (&'static str, &'static str);

fn state(rows: &[Row], grouping: &[&'static str], selected: &[usize]) -> TableState<Row> {
    let ids: Vec<RowId> = rows.iter().map(|_| RowId::new()).collect();
    let data: Vec<(RowId, Row)> = ids.iter().copied().zip(rows.iter().copied()).collect();
    let cols = vec![
        ColumnDef::new(ColumnId("a"), "A", |r: &Row| {
            CellValue::Text(r.0.to_owned())
        }),
        ColumnDef::new(ColumnId("b"), "B", |r: &Row| {
            CellValue::Text(r.1.to_owned())
        }),
    ];
    let mut s = TableState::new(data, cols);
    s.grouping = grouping.iter().map(|g| ColumnId(g)).collect();
    s.selection = selected.iter().map(|i| ids[*i]).collect();
    s
}

/// Every key a header could carry: each prefix of each row's grouping values, plus the
/// keys the batch map holds.
fn candidate_keys(s: &TableState<Row>, rows: &[Row]) -> Vec<GroupKey> {
    let mut keys: BTreeSet<String> = BTreeSet::new();
    let mut out: Vec<GroupKey> = Vec::new();
    for (a, b) in rows {
        let vals = [*a, *b];
        for depth in 1..=s.grouping.len().min(2) {
            let k = GroupKey::from_values(&vals[..depth]);
            if keys.insert(k.to_string()) {
                out.push(k);
            }
        }
    }
    for k in group_selection_states(s).into_keys() {
        if keys.insert(k.to_string()) {
            out.push(k);
        }
    }
    out
}

fn assert_batch_matches_single(s: &TableState<Row>, rows: &[Row]) {
    let states = group_selection_states(s);
    for k in candidate_keys(s, rows) {
        let batch = states.get(&k).copied().unwrap_or(GroupSelectionState::None);
        assert_eq!(batch, group_selection_state(s, &k), "key {k:?}");
    }
}

#[test]
fn one_level_nul_value_matches_single() {
    let rows = [("x\0y", "1")];
    let s = state(&rows, &["a"], &[0]);
    assert_batch_matches_single(&s, &rows);
}

#[test]
fn two_level_nul_values_match_single() {
    let rows = [("x\0y", "1"), ("x", "y")];
    // Select each row in turn, then both.
    for selected in [&[0usize][..], &[1], &[0, 1]] {
        let s = state(&rows, &["a", "b"], selected);
        assert_batch_matches_single(&s, &rows);
    }
}

#[test]
fn nul_value_never_gets_a_batch_entry() {
    let rows = [("x\0y", "1")];
    let s = state(&rows, &["a", "b"], &[0]);
    let states = group_selection_states(&s);
    assert!(states.is_empty(), "keys: {:?}", states.keys());
}

#[test]
fn missing_grouping_column_matches_single() {
    let rows = [("x", "1"), ("y", "2")];
    // The second grouping column does not exist.
    let s = state(&rows, &["a", "missing"], &[0]);
    assert_batch_matches_single(&s, &rows);
}
