//! Hand-test page for the `group_header_renderer` hook.
//!
//! Run with: `dx serve --package group-header-hook`. See README.md for the
//! numbered "what to try" list.

use chorale_core::{
    CellValue, ColumnDef, ColumnId, FilterKind, GroupedPaginationMode, RowId, TableState,
};
use chorale_dioxus::{use_table, GroupHeaderContext, Table};
use dioxus::prelude::*;

const GROUPS: usize = 300;
const ROWS_PER_GROUP: usize = 10;

#[derive(Clone, PartialEq)]
struct Item {
    group: String,
    name: String,
    qty: i64,
}

fn dataset() -> Vec<(RowId, Item)> {
    (0..GROUPS * ROWS_PER_GROUP)
        .map(|i| {
            (
                RowId::new(),
                Item {
                    group: format!("Group {:03}", i / ROWS_PER_GROUP),
                    name: format!("Item {i}"),
                    qty: i64::try_from(i % 97).unwrap_or(0),
                },
            )
        })
        .collect()
}

fn columns() -> Vec<ColumnDef<Item>> {
    vec![
        ColumnDef::new(ColumnId("group"), "Group", |r: &Item| {
            CellValue::Text(r.group.clone())
        }),
        ColumnDef::new(ColumnId("name"), "Name", |r: &Item| {
            CellValue::Text(r.name.clone())
        })
        .filter(FilterKind::Text),
        ColumnDef::new(ColumnId("qty"), "Qty", |r: &Item| CellValue::Integer(r.qty)),
    ]
}

/// Delay without a timer crate: the browser's `setTimeout` through eval.
async fn sleep_ms(ms: u32) {
    let _ = dioxus::document::eval(&format!(
        "await new Promise(r => setTimeout(r, {ms})); return 0;"
    ))
    .await;
}

/// Where the active row is, read from the DOM after layout: whether it is a
/// header, whether it is fully visible below the sticky header inside the
/// table's scroll container, and whether it is fully inside the browser
/// window. `None` when the row is not rendered.
async fn active_row_visibility(row_idx: usize) -> Option<String> {
    dioxus::document::eval(&format!(
        r#"await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
           await new Promise(r => setTimeout(r, 120));
           const el = document.querySelector('[id^="chorale-scroll-"]:not([id$="-kb"])');
           if (!el) return null;
           const tr = el.querySelector(':scope > table > tbody > tr[data-chorale-index="{row_idx}"], :scope > table > tbody > tr[data-chorale-group-index="{row_idx}"]');
           if (!tr) return null;
           const r = tr.getBoundingClientRect();
           const th = el.querySelector(':scope > table > thead th');
           const top = th ? th.getBoundingClientRect().bottom : el.getBoundingClientRect().top;
           const bottom = el.getBoundingClientRect().top + el.clientTop + el.clientHeight;
           const inTable = r.top >= top - 0.5 && r.bottom <= bottom + 0.5;
           const inWindow = r.top >= -0.5 && r.bottom <= window.innerHeight + 0.5;
           const kind = tr.hasAttribute('data-chorale-group-index') ? 'header' : 'data row';
           return kind + ', fully visible in table: ' + (inTable ? 'yes' : 'NO') + ', in window: ' + (inWindow ? 'yes' : 'NO');"#
    ))
    .await
    .ok()
    .and_then(|v| v.as_str().map(str::to_owned))
}

/// The table's scroll container `scrollTop` as the DOM reports it (not the
/// state value), or `None` when the container is not mounted.
async fn dom_scroll_top() -> Option<f64> {
    dioxus::document::eval(
        r#"const el = document.querySelector('[id^="chorale-scroll-"]:not([id$="-kb"])');
           return el ? el.scrollTop : null;"#,
    )
    .await
    .ok()
    .and_then(|v| v.as_f64())
}

#[component]
fn App() -> Element {
    let table = use_table(|| {
        let mut s = TableState::new(dataset(), columns());
        s.grouping = vec![ColumnId("group")];
        s.page_size = 50;
        s
    });
    let mut hook_on = use_signal(|| true);
    let mut selection_on = use_signal(|| false);
    let mut filter_on = use_signal(|| false);
    let mut mounted = use_signal(|| true);
    let mut focus_desc = use_signal(|| "(nothing focused)".to_string());
    let mut remount_log = use_signal(String::new);
    let mut visibility = use_signal(|| "(no active row)".to_string());

    // Show the focused element so a tester can see where Tab lands.
    use_future(move || async move {
        let mut ev = dioxus::document::eval(
            r"
            const d = e => {
              const el = document.activeElement;
              if (!el || el === document.body) return '(nothing focused)';
              let s = el.tagName.toLowerCase();
              if (el.className && typeof el.className === 'string') s += '.' + el.className.split(' ')[0];
              if (el.getAttribute('aria-label')) s += ' [' + el.getAttribute('aria-label') + ']';
              if (el.id) s += ' #' + el.id;
              return s;
            };
            document.addEventListener('focusin', e => dioxus.send(d(e)));
            document.addEventListener('focusout', e => setTimeout(() => dioxus.send(d(e)), 0));
            ",
        );
        while let Ok(v) = ev.recv::<String>().await {
            focus_desc.set(v);
        }
    });

    // Host renderer: text, a select, a button and a count. `use_callback` keeps
    // its identity stable across renders.
    let header_cb = use_callback(move |ctx: GroupHeaderContext| {
        let key = ctx.key.clone();
        rsx! {
            strong { "{ctx.label} " }
            span { style: "color: #6b7280;", "({ctx.row_count} rows) " }
            select {
                aria_label: "Group action",
                option { "Keep" }
                option { "Review" }
                option { "Drop" }
            }
            button {
                r#type: "button",
                aria_label: "Host toggle",
                onclick: move |_| table.toggle_group(key.clone()),
                if ctx.is_collapsed { "Open" } else { "Close" }
            }
        }
    });

    let state = table.signal();
    let scroll_top = state.read().scroll_top;
    let active = state.read().active_cell.map(|a| a.row_idx);

    // Re-check the active row's visibility after every cursor move and scroll.
    let active_memo = use_memo(move || {
        let s = table.signal();
        let s = s.read();
        (
            s.active_cell.map(|a| a.row_idx),
            s.scroll_top.round() as i64,
        )
    });
    use_effect(move || {
        let (row, _) = *active_memo.read();
        spawn(async move {
            let text = match row {
                Some(i) => active_row_visibility(i)
                    .await
                    .unwrap_or_else(|| "row not rendered".to_string()),
                None => "(no active row)".to_string(),
            };
            visibility.set(text);
        });
    });
    let virtualized = state.read().grouped_pagination == GroupedPaginationMode::Virtualized;

    rsx! {
        div { style: "font-family: sans-serif; padding: 1rem; max-width: 1000px; margin: 0 auto;",
            h1 { "Group header hook" }
            p { "{GROUPS} groups, {GROUPS * ROWS_PER_GROUP} rows. See the README for what to try." }

            fieldset {
                legend { "Hook and pagination" }
                label {
                    input {
                        r#type: "checkbox",
                        checked: *hook_on.read(),
                        onchange: move |_| { let v = *hook_on.read(); hook_on.set(!v); },
                    }
                    " group_header_renderer on (off renders the 0.2.3 default header) "
                }
                label {
                    input {
                        r#type: "checkbox",
                        checked: *selection_on.read(),
                        onchange: move |_| { let v = *selection_on.read(); selection_on.set(!v); },
                    }
                    " Selection "
                }
                label {
                    input {
                        r#type: "checkbox",
                        checked: *filter_on.read(),
                        onchange: move |_| { let v = *filter_on.read(); filter_on.set(!v); },
                    }
                    " Filter row "
                }
                label {
                    " Grouped pagination: "
                    select {
                        aria_label: "Grouped pagination",
                        value: if virtualized { "virtualized" } else { "paged" },
                        onchange: move |e| table.set_grouped_pagination(if e.value() == "virtualized" {
                            GroupedPaginationMode::Virtualized
                        } else {
                            GroupedPaginationMode::DataRowsOnly
                        }),
                        option { value: "paged", "Paged (DataRowsOnly)" }
                        option { value: "virtualized", "Virtualized" }
                    }
                }
            }

            fieldset {
                legend { "Expand and collapse" }
                button { r#type: "button", onclick: move |_| table.expand_all_groups(), "Expand all" }
                " "
                button { r#type: "button", onclick: move |_| table.collapse_all_groups(), "Collapse all" }
            }

            fieldset {
                legend { "Scroll restore on remount" }
                button {
                    r#type: "button",
                    onclick: move |_| {
                        spawn(async move {
                            let state_before = table.signal().read().scroll_top;
                            let dom_before = dom_scroll_top().await;
                            mounted.set(false);
                            sleep_ms(300).await;
                            mounted.set(true);
                            sleep_ms(500).await;
                            let state_after = table.signal().read().scroll_top;
                            let dom_after = dom_scroll_top().await;
                            remount_log.set(format!(
                                "DOM scrollTop before: {dom_before:?}, after remount: {dom_after:?}; \
                                 state scroll_top before: {state_before}, after: {state_after}"
                            ));
                        });
                    },
                    "Unmount and remount table"
                }
                " {remount_log}"
            }

            div {
                style: "margin: 0.5rem 0; padding: 0.5rem; background: #eef2ff; font-family: monospace; font-size: 0.85rem;",
                div { "Focused element: {focus_desc}" }
                div { "Active cell row index: {active:?}" }
                div { "Active row: {visibility}" }
                div { "scroll_top: {scroll_top}" }
            }

            if *mounted.read() {
                Table {
                    handle: table,
                    selection_enabled: *selection_on.read(),
                    filter_enabled: *filter_on.read(),
                    group_header_renderer: if *hook_on.read() { Some(header_cb) } else { None },
                }
            }
        }
    }
}

fn main() {
    dioxus::launch(App);
}
