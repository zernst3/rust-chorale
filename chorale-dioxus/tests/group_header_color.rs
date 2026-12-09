//! Group header colors (issue 63): every header row keeps the header
//! background, including the one under the keyboard cursor.
//!
//! See `tests/common/mod.rs` for the harness. The harness has no browser, so
//! `Harness::painted_style` replays each row's `style` writes through a model
//! of the Dioxus web interpreter's `style` setter, the part that drew the
//! active header white.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::wildcard_imports)]

mod common;

use chorale_core::GroupedPaginationMode;
use common::*;
use dioxus::prelude::{Key, Modifiers};

const HEADER_BG: &str = "var(--chorale-group-header-bg, #f0f4ff)";

/// DOM id of the table's keyboard container.
fn kb_id(h: &Harness) -> String {
    Harness::attr(&format!(" {}", h.kb_tag()), "id").expect("keyboard container id")
}

/// DOM id prefix of the grouped rows of the table (`{kb}-row-{i}`).
fn row_prefix(h: &Harness) -> String {
    format!("{}-row-", kb_id(h))
}

/// Every rendered header row paints the header background, and the active
/// one also carries the cursor attribute. In Paged mode no header keeps the
/// fixed height of Virtualized mode.
fn assert_headers_painted(h: &Harness, when: &str) {
    let prefix = row_prefix(h);
    let s = h.state();
    let active = s.active_cell.map(|a| a.row_idx);
    let headers: Vec<usize> = h
        .rendered_rows()
        .into_iter()
        .filter(|i| is_header(&s, *i))
        .collect();
    assert!(!headers.is_empty(), "{when}: no header rendered");
    for i in headers {
        let decls = h
            .painted_style(&format!("{prefix}{i}"))
            .unwrap_or_else(|| panic!("{when}: header row {i} not found"));
        let role = if active == Some(i) {
            "active header"
        } else {
            "header"
        };
        assert_eq!(
            background_of(&decls).as_deref(),
            Some(HEADER_BG),
            "{when}: {role} row {i} lost the header background; inline style left: {decls:?}"
        );
        if s.grouped_pagination == GroupedPaginationMode::DataRowsOnly {
            let height = decls
                .iter()
                .find(|(p, _)| p == "height")
                .map(|(_, v)| v.as_str());
            assert!(
                matches!(height, None | Some("auto")),
                "{when}: {role} row {i} kept a Virtualized height in Paged mode: {decls:?}"
            );
        }
        if active == Some(i) {
            let tag = h.tr_tag(i).expect("active header tag");
            assert_eq!(
                Harness::attr(&tag, "data-chorale-active-row").as_deref(),
                Some("true"),
                "{when}: active header row {i} has no cursor attribute"
            );
        }
    }
}

/// The owner's case: the cursor on header row 0, a chevron click on that
/// group, then a grouped pagination switch, both ways, with the hook on and
/// off and starting in each mode.
#[test]
fn active_header_row_keeps_the_header_background() {
    for hook in [true, false] {
        for virtualized in [false, true] {
            let mut h = Harness::new(Cfg {
                hook,
                virtualized,
                ..Cfg::default()
            });
            let case = format!("hook={hook} virtualized={virtualized}");
            h.set_active(0, "group");
            assert_headers_painted(&h, &format!("{case}, cursor on header 0"));

            // Collapse and expand group 0 the way a user does: the chevron
            // with the hook on, the header row without it.
            for step in ["collapse", "expand"] {
                let target = if hook {
                    let tg = format!("{}-tg-", kb_id(&h));
                    let id = h
                        .dom_ids
                        .iter()
                        .filter(|(_, v)| v.starts_with(&tg))
                        .min_by_key(|(_, v)| v.as_str())
                        .map(|(el, _)| *el)
                        .expect("chevron");
                    id
                } else {
                    h.element_by_dom_id(&format!("{}0", row_prefix(&h)))
                        .expect("header row 0")
                };
                h.click(target, Modifiers::empty());
                h.set_active(0, "group");
                assert_headers_painted(&h, &format!("{case}, after the chevron {step}"));
            }

            let (other, back) = if virtualized {
                (
                    GroupedPaginationMode::DataRowsOnly,
                    GroupedPaginationMode::Virtualized,
                )
            } else {
                (
                    GroupedPaginationMode::Virtualized,
                    GroupedPaginationMode::DataRowsOnly,
                )
            };
            h.handle().set_grouped_pagination(other);
            h.settle();
            h.set_active(0, "group");
            assert_headers_painted(&h, &format!("{case}, after a switch to {other:?}"));

            h.press(Key::ArrowDown);
            h.press(Key::ArrowUp);
            assert_headers_painted(&h, &format!("{case}, after Down and Up"));

            h.handle().set_grouped_pagination(back);
            h.settle();
            h.set_active(0, "group");
            assert_headers_painted(&h, &format!("{case}, after a switch back to {back:?}"));
        }
    }
}
