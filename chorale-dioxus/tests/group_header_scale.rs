//! A grouped, selectable table with 10,000 rows in 500 groups renders with
//! work bounded by a few passes over the rows.
//!
//! Each group header draws a tri-state "Select group" checkbox. The header
//! used to ask `group_selection_state` for its own state, which re-ran the
//! filter and sort pipeline over every row once per header, so a project
//! with about 8,500 rows in a few hundred groups hung on its first render.
//!
//! The test counts column accessor calls (the unit of per-row work) during
//! the first render and compares them with one run of `visible_grouped_view`
//! (one full filter, sort and group pass). It does not measure time.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::cast_precision_loss)]

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use common::{Cfg, Harness};

use chorale_core::{
    visible_grouped_view, CellValue, ColumnDef, ColumnId, GroupKey, GroupedRow, RowId,
    SortDirection, SortState, TableState,
};
use chorale_dioxus::{use_table, Table};
use dioxus::prelude::*;

const ROWS: usize = 10_000;
const GROUPS: usize = 500;

static CALLS: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Debug, PartialEq)]
struct Finding {
    rule: String,
    score: i64,
}

/// Every group collapsed, so all 500 headers render on page 0 (collapsed
/// headers always render) and no data rows do. `rule-000` is fully selected
/// and `rule-001` has one selected row.
fn scale_state() -> TableState<Finding> {
    let rows: Vec<(RowId, Finding)> = (0..ROWS)
        .map(|i| {
            (
                RowId::new(),
                Finding {
                    rule: format!("rule-{:03}", i % GROUPS),
                    #[allow(clippy::cast_possible_wrap)]
                    score: ((i * 7919) % ROWS) as i64,
                },
            )
        })
        .collect();
    let columns = vec![
        ColumnDef::new(ColumnId("rule"), "Rule", |r: &Finding| {
            CALLS.fetch_add(1, Ordering::Relaxed);
            CellValue::Text(r.rule.clone())
        }),
        ColumnDef::new(ColumnId("score"), "Score", |r: &Finding| {
            CALLS.fetch_add(1, Ordering::Relaxed);
            CellValue::Integer(r.score)
        })
        .sortable(),
    ];
    let mut s = TableState::new(rows, columns);
    s.grouping = vec![ColumnId("rule")];
    s.sort = vec![SortState::new(ColumnId("score"), SortDirection::Desc)];
    for g in 0..GROUPS {
        s.collapsed_groups
            .insert(GroupKey::from_values(&[format!("rule-{g:03}")]));
    }
    let mut selection: Vec<RowId> = s
        .rows
        .iter()
        .filter(|(_, r)| r.rule == "rule-000")
        .map(|(id, _)| *id)
        .collect();
    selection.extend(
        s.rows
            .iter()
            .find(|(_, r)| r.rule == "rule-001")
            .map(|(id, _)| *id),
    );
    s.selection = selection;
    s
}

fn app() -> Element {
    let table = use_table(scale_state);
    rsx! { Table::<Finding> { handle: table, selection_enabled: true } }
}

/// The `<input>` tag of the "Select group" checkbox for `rule`.
fn group_checkbox<'a>(html: &'a str, rule: &str) -> &'a str {
    let id = format!(
        "id=\"chorale-grp-cb-{}\"",
        rule.replace(|c: char| !c.is_ascii_alphanumeric(), "_")
    );
    let at = html.find(&id).unwrap_or_else(|| panic!("no checkbox {id}"));
    let start = html[..at].rfind("<input").unwrap();
    let end = at + html[at..].find('>').unwrap();
    &html[start..=end]
}

#[test]
fn first_render_of_500_selectable_group_headers_is_a_few_passes() {
    // One full pipeline pass on the same data, for scale.
    let state = scale_state();
    CALLS.store(0, Ordering::Relaxed);
    let view = visible_grouped_view(&state);
    let one_pass = CALLS.load(Ordering::Relaxed);
    let headers = view
        .iter()
        .filter(|r| matches!(r, GroupedRow::Header { .. }))
        .count();
    assert_eq!(headers, GROUPS);
    drop(view);
    drop(state);

    CALLS.store(0, Ordering::Relaxed);
    let mut dom = VirtualDom::new(app);
    dom.rebuild_in_place();
    let render = CALLS.load(Ordering::Relaxed);
    let html = dioxus_ssr::render(&dom);

    println!(
        "first render: {render} accessor calls; one visible_grouped_view pass: {one_pass} \
         ({:.1} passes) for {ROWS} rows in {GROUPS} groups",
        render as f64 / one_pass as f64
    );
    assert_eq!(
        html.matches("id=\"chorale-grp-cb-rule_").count(),
        GROUPS,
        "every header should render its checkbox"
    );
    assert!(
        render <= 8 * one_pass,
        "first render made {render} accessor calls, more than 8 full passes ({one_pass} each): \
         the work grows with the number of group headers"
    );

    // The checkbox states are still right.
    let all = group_checkbox(&html, "rule-000");
    let partial = group_checkbox(&html, "rule-001");
    let none = group_checkbox(&html, "rule-002");
    assert!(all.contains("checked=true"), "{all}");
    assert!(!partial.contains("checked"), "{partial}");
    assert!(!none.contains("checked"), "{none}");
}

/// The header checkboxes come from a map computed once per view or selection
/// change. Selection changes made after the first render must still reach
/// every header.
#[test]
fn group_checkboxes_follow_selection_changes() {
    let mut h = Harness::new(Cfg {
        selection: true,
        ..Cfg::default()
    });
    let checkbox = |h: &Harness, group: usize| -> String {
        let html = h.html();
        group_checkbox(&html, &format!("Group {group}")).to_owned()
    };
    for g in 0..3 {
        assert!(!checkbox(&h, g).contains("checked"), "group {g} at start");
    }

    let group_1 = GroupKey::from_values(&["Group 1"]);
    h.handle().toggle_select_group(group_1.clone());
    h.settle();
    assert!(
        checkbox(&h, 1).contains("checked=true"),
        "{}",
        checkbox(&h, 1)
    );
    assert!(!checkbox(&h, 0).contains("checked"), "{}", checkbox(&h, 0));
    assert!(!checkbox(&h, 2).contains("checked"), "{}", checkbox(&h, 2));

    // Deselect one row of Group 1: the group is partial, so not checked.
    let one = h
        .state()
        .rows
        .iter()
        .find(|(_, r)| r.group == "Group 1")
        .map(|(id, _)| *id)
        .unwrap();
    h.handle().set_selection(one, false);
    h.settle();
    assert!(!checkbox(&h, 1).contains("checked"), "{}", checkbox(&h, 1));

    // Selecting the group again fills it; selecting once more clears it.
    h.handle().toggle_select_group(group_1.clone());
    h.settle();
    assert!(
        checkbox(&h, 1).contains("checked=true"),
        "{}",
        checkbox(&h, 1)
    );
    h.handle().toggle_select_group(group_1);
    h.settle();
    assert!(!checkbox(&h, 1).contains("checked"), "{}", checkbox(&h, 1));
}
