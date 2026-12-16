//! Scroll anchoring after a row measurement (issue #83).
//!
//! A virtualized table measures the rows it has drawn and records their real
//! heights. A user who scrolls to a row and lets go must keep that place: after the
//! table has measured, the scroll offset and the row at the top edge of the
//! viewport are what they were right after the scroll, unless a row above the
//! viewport changed height, and then the row at the top edge still keeps its
//! offset from the viewport top.
//!
//! The harness (`tests/common/mod.rs`) mounts the real `Table` in a `VirtualDom`
//! with a fake document. Here the fake document is a layout model of a browser:
//! it reads the table's own state to decide which rows are drawn and how tall the
//! top spacer is, gives every drawn row its real height and applies the
//! `scrollTop` writes the table sends. The numbers below are therefore the
//! geometry a browser would produce for the markup the table renders.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::wildcard_imports)]

mod common;

use chorale_core::{
    set_scroll, visible_grouped_view, visible_view, visible_window_variable, RenderRow,
};
use common::*;

/// Height of the sticky `<thead>` that sits above the first body row.
const THEAD: f64 = 41.0;

/// Real height of the view row with this index (the table's estimate is 40).
type RealHeight = Rc<dyn Fn(usize) -> f64>;

/// A row the model draws: view index, top in scroll content coordinates, height.
#[derive(Clone, Copy, Debug)]
struct Drawn {
    index: usize,
    top: f64,
    height: f64,
}

#[derive(Clone)]
struct Layout {
    real: RealHeight,
    /// The scroller's `scrollTop` in the model browser.
    scroll_top: Rc<RefCell<f64>>,
    slot: Rc<RefCell<Option<UseTableHandle<Item>>>>,
}

impl Layout {
    fn new(real: RealHeight) -> Self {
        Self {
            real,
            scroll_top: Rc::new(RefCell::new(0.0)),
            slot: Rc::new(RefCell::new(None)),
        }
    }

    /// The rows the table draws for `s`, with their real heights, under the
    /// top spacer the table renders for `s`.
    fn drawn(&self, s: &TableState<Item>) -> Vec<Drawn> {
        let (start, end, spacer) = if s.grouping.is_empty() {
            let total = visible_view(s).len();
            let win = visible_window_variable(
                &s.row_heights,
                s.scroll_top,
                s.viewport_height,
                s.row_height,
                total,
                s.buffer_rows,
            );
            (win.start_index, win.end_index + 1, win.top_pad_px)
        } else {
            // Grouped virtualized: the window and the spacers use the fixed row height.
            let len = visible_grouped_view(s).len();
            let raw_start = (s.scroll_top / s.row_height).floor() as usize;
            let visible = (s.viewport_height / s.row_height).ceil() as usize;
            let start = raw_start.saturating_sub(s.buffer_rows);
            let end = (raw_start + visible + s.buffer_rows).min(len);
            (start.min(end), end, start.min(end) as f64 * s.row_height)
        };
        let mut top = THEAD + spacer;
        (start..end)
            .map(|index| {
                let height = (self.real)(index);
                let row = Drawn { index, top, height };
                top += height;
                row
            })
            .collect()
    }

    /// The first row whose top edge is at or below the sticky header when the
    /// scroller is at `scroll_top`, as `(index, top edge relative to the viewport)`.
    fn first_visible(&self, s: &TableState<Item>, scroll_top: f64) -> (usize, f64) {
        let row = self
            .drawn(s)
            .into_iter()
            .find(|r| r.top >= scroll_top + THEAD - 0.01)
            .expect("a row at the top of the viewport");
        (row.index, row.top - scroll_top)
    }

    /// Answers the table's measurement script from the model, applies its
    /// `scrollTop` writes.
    fn reply(&self) -> Reply {
        let me = self.clone();
        Rc::new(move |js: &str| {
            if let Some(v) = script_scroll_write(js) {
                *me.scroll_top.borrow_mut() = v;
            }
            let measures_table = js.contains("tr[data-chorale-index]")
                && !js.contains("chorale:measure-row\"")
                && !js.contains("chorale:measure-row ");
            if !measures_table {
                return serde_json::Value::Null;
            }
            let Some(handle) = *me.slot.borrow() else {
                return serde_json::Value::Null;
            };
            let s = handle.signal().peek().clone();
            let with_tops = js.contains("chorale:measure-table");
            let mut lines: Vec<String> = vec![];
            if with_tops {
                lines.push(format!("cover:{THEAD}"));
            }
            lines.extend(me.drawn(&s).iter().map(|r| {
                if with_tops {
                    format!("{}:{}:{}", r.index, r.height, r.top)
                } else {
                    format!("{}:{}", r.index, r.height)
                }
            }));
            serde_json::Value::String(lines.join("\n"))
        })
    }
}

/// Mount the table. With `measured_first` the table has measured the rows
/// drawn at the top before the user scrolls. Without it the user scrolls
/// before the first measurement (a jump right after the table opens), so
/// the height cache is empty at the jump.
fn mount(cfg: Cfg, real: RealHeight, measured_first: bool) -> (Harness, Layout) {
    let layout = Layout::new(real);
    let mut h = Harness::with_reply(cfg, layout.reply());
    *layout.slot.borrow_mut() = Some(h.handle());
    if measured_first {
        // The table mounted before the model could read its state, so the
        // first measurement found no rows. A data refresh measures again.
        let handle = h.handle();
        h.dom.in_runtime(|| {
            let mut sig = handle.signal();
            let mut s = sig.peek().clone();
            s.data_generation += 1;
            sig.set(s);
        });
        h.settle();
    }
    (h, layout)
}

/// Move the model scroller to `to` and deliver the scroll event, the way a
/// scrollbar drag or `scrollIntoView` does. Returns what the user sees right
/// after the jump: the row at the top edge and its offset from the viewport top.
fn jump(h: &mut Harness, layout: &Layout, to: f64) -> (usize, f64) {
    let seen = layout.first_visible(&set_scroll(&h.state(), to), to);
    *layout.scroll_top.borrow_mut() = to;
    h.fire("scroll", wheel_scroll(to), h.scroll_element());
    seen
}

/// The row at the top edge keeps its place. With `strict` the scroller also
/// keeps its offset. That holds whenever every row drawn above the viewport
/// has a known height. When rows enter the drawn window above the viewport
/// that were never measured (a jump past the rows measured so far), their real
/// height replaces estimate spacer and the content moves; the scroller then
/// has to move with it to keep the row where it was, so only the row is held.
fn assert_kept(
    h: &Harness,
    layout: &Layout,
    start_top: f64,
    start: (usize, f64),
    strict: bool,
    what: &str,
) {
    let s = h.state();
    let top = *layout.scroll_top.borrow();
    let end = layout.first_visible(&s, top);
    assert!(
        !strict || (top - start_top).abs() <= 1.0,
        "{what}: the table moved the scroller by itself from {start_top} to {top}"
    );
    assert!(
        (s.scroll_top - top).abs() <= 1.0,
        "{what}: the state offset {} and the scroller offset {top} differ",
        s.scroll_top
    );
    assert_eq!(
        end.0, start.0,
        "{what}: the row at the top edge changed from {start:?} to {end:?}"
    );
    assert!(
        (end.1 - start.1).abs() <= 1.0,
        "{what}: the row at the top edge moved from {start:?} to {end:?}"
    );
}

fn variable_cfg() -> Cfg {
    Cfg {
        ungrouped: true,
        variable: true,
        page_size: Some(200),
        ..Cfg::default()
    }
}

fn kept_after_jump(cfg: &Cfg, real: &RealHeight, targets: &[f64], what: &str) {
    for measured_first in [true, false] {
        for to in targets {
            let (mut h, layout) = mount(cfg.clone(), real.clone(), measured_first);
            let start = jump(&mut h, &layout, *to);
            h.settle();
            h.settle();
            let what = format!("{what}, jump to {to}, measured before the jump: {measured_first}");
            // Rows 0 to 15 are measured at mount, so a jump inside them has no
            // unmeasured row above the viewport.
            let strict = measured_first && *to < 500.0;
            assert_kept(&h, &layout, *to, start, strict, &what);
        }
    }
}

#[test]
fn rows_taller_than_the_estimate_keep_their_place_after_measurement() {
    let real: RealHeight = Rc::new(|_| 62.0);
    kept_after_jump(
        &variable_cfg(),
        &real,
        &[443.0, 1200.0],
        "62 px rows, estimate 40",
    );
}

#[test]
fn rows_shorter_than_the_estimate_keep_their_place_after_measurement() {
    let real: RealHeight = Rc::new(|_| 25.0);
    kept_after_jump(
        &variable_cfg(),
        &real,
        &[443.0, 1200.0],
        "25 px rows, estimate 40",
    );
}

#[test]
fn rows_of_different_heights_keep_their_place_after_measurement() {
    let real: RealHeight = Rc::new(|i| 45.0 + ((i * 17) % 41) as f64);
    kept_after_jump(
        &variable_cfg(),
        &real,
        &[443.0, 1200.0],
        "mixed row heights",
    );
}

#[test]
fn a_grouped_virtualized_table_keeps_its_place_after_measurement() {
    let cfg = Cfg {
        virtualized: true,
        ..Cfg::default()
    };
    let real: RealHeight = Rc::new(|_| 62.0);
    kept_after_jump(
        &cfg,
        &real,
        &[443.0, 1200.0],
        "grouped, 62 px rows, estimate 40",
    );
}

/// The case anchoring exists for: a detail panel above the viewport grows
/// after it was measured, and the row at the top edge must not move.
#[test]
fn a_detail_panel_growing_above_the_viewport_does_not_move_the_visible_row() {
    let opened = 17;
    // Look for a scroll offset where the panel (view row `opened + 1`) is
    // drawn above the first row at the top edge.
    let mut tried = 0;
    for to in (900..1800).step_by(20) {
        let panel_height = Rc::new(RefCell::new(120.0_f64));
        let real: RealHeight = {
            let panel_height = panel_height.clone();
            Rc::new(move |i| {
                if i == opened + 1 {
                    *panel_height.borrow()
                } else {
                    62.0
                }
            })
        };
        let cfg = Cfg {
            ungrouped: true,
            detail: true,
            page_size: Some(200),
            ..Cfg::default()
        };
        let (mut h, layout) = mount(cfg, real, true);
        let id = match &visible_view(&h.state())[opened] {
            RenderRow::Data { id, .. } => *id,
            RenderRow::DetailPanel { .. } => panic!("row {opened} is a panel"),
        };
        let handle = h.handle();
        h.dom.in_runtime(|| handle.toggle_row_expansion(id));
        h.settle();
        let to = f64::from(to);
        jump(&mut h, &layout, to);
        h.settle();
        h.settle();
        let s = h.state();
        let top_before = *layout.scroll_top.borrow();
        let before = layout.first_visible(&s, top_before);
        let panel_drawn = layout.drawn(&s).iter().any(|r| r.index == opened + 1);
        if !panel_drawn || before.0 <= opened + 1 {
            continue;
        }
        tried += 1;
        // The panel's content loads and it grows by 200 px. Nothing measures
        // again until something else triggers it; opening a row far below
        // (past the drawn rows) does that.
        *panel_height.borrow_mut() = 320.0;
        let far_id = match &visible_view(&s)[70] {
            RenderRow::Data { id, .. } => *id,
            RenderRow::DetailPanel { .. } => panic!("row 70 is a panel"),
        };
        h.dom.in_runtime(|| handle.toggle_row_expansion(far_id));
        h.settle();
        h.settle();
        let top_after = *layout.scroll_top.borrow();
        let after = layout.first_visible(&h.state(), top_after);
        assert_eq!(
            after.0, before.0,
            "jump {to}: the row at the top edge changed from {before:?} to {after:?}"
        );
        assert!(
            (after.1 - before.1).abs() <= 1.0,
            "jump {to}: the visible row moved from {before:?} to {after:?} \
             (scroller {top_before} -> {top_after})"
        );
        // The grown panel pushed the content down by 200 px, so the scroller
        // had to follow by the same amount.
        assert!(
            ((top_after - top_before) - 200.0).abs() <= 1.0,
            "jump {to}: the scroller went from {top_before} to {top_after}, expected +200"
        );
    }
    assert!(
        tried > 0,
        "no scroll offset drew the panel above the viewport"
    );
}

/// Opening a detail panel does not clear the height cache, which is keyed by
/// view index, so the cached heights below the panel belong to their
/// neighbors. A jump back to rows measured before must not read that as a move.
#[test]
fn a_jump_back_after_a_panel_opened_above_keeps_the_visible_row() {
    let opened = 2;
    let panel_open: Rc<RefCell<bool>> = Rc::new(RefCell::new(false));
    let real: RealHeight = {
        let panel_open = panel_open.clone();
        Rc::new(move |i| {
            let open = *panel_open.borrow();
            if open && i == opened + 1 {
                120.0
            } else {
                // Height of the data row shown at view index `i`.
                let data = if open && i > opened + 1 { i - 1 } else { i };
                45.0 + ((data * 17) % 41) as f64
            }
        })
    };
    let cfg = Cfg {
        ungrouped: true,
        detail: true,
        page_size: Some(200),
        ..Cfg::default()
    };
    let (mut h, layout) = mount(cfg, real, true);
    // Measure rows far down, then go back to the top.
    jump(&mut h, &layout, 1200.0);
    h.settle();
    h.settle();
    jump(&mut h, &layout, 0.0);
    h.settle();
    h.settle();
    let id = match &visible_view(&h.state())[opened] {
        RenderRow::Data { id, .. } => *id,
        RenderRow::DetailPanel { .. } => panic!("row {opened} is a panel"),
    };
    *panel_open.borrow_mut() = true;
    let handle = h.handle();
    h.dom.in_runtime(|| handle.toggle_row_expansion(id));
    h.settle();
    h.settle();
    // Back to rows measured before the panel opened.
    let to = 1200.0;
    let start = jump(&mut h, &layout, to);
    h.settle();
    h.settle();
    assert_kept(
        &h,
        &layout,
        to,
        start,
        false,
        "jump back after a panel opened above",
    );
}
