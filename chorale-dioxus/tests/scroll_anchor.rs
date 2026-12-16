//! Scroll anchoring after a row measurement (issue #83) and measured heights in
//! grouped virtualized tables (issue #82).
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
//! it reads the markup the table rendered (the top spacer height and the rows
//! drawn), gives every drawn row its real height and applies the `scrollTop`
//! writes the table sends. The numbers below are therefore the geometry a
//! browser would produce for the markup the table renders.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::wildcard_imports)]

mod common;

use chorale_core::{visible_grouped_view, visible_view, RenderRow};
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
    /// The markup after the last render.
    html: Rc<RefCell<String>>,
    /// Set by `jump`: the next measurement records what the user sees.
    pending_start: Rc<RefCell<bool>>,
    start_seen: Rc<RefCell<Option<(usize, f64)>>>,
}

/// The number after `height: ` in a style, up to `px`.
fn style_height(chunk: &str) -> Option<f64> {
    let at = chunk.find("height: ")? + "height: ".len();
    chunk[at..].split("px").next()?.trim().parse().ok()
}

impl Layout {
    fn new(real: RealHeight) -> Self {
        Self {
            real,
            scroll_top: Rc::new(RefCell::new(0.0)),
            slot: Rc::new(RefCell::new(None)),
            html: Rc::new(RefCell::new(String::new())),
            pending_start: Rc::new(RefCell::new(false)),
            start_seen: Rc::new(RefCell::new(None)),
        }
    }

    /// The rows drawn in the last render, with their real heights, under the top
    /// spacer that render holds.
    fn drawn_now(&self) -> Vec<Drawn> {
        let html = self.html.borrow();
        let Some((_, body)) = html.split_once("<tbody") else {
            return vec![];
        };
        let mut top = THEAD;
        let mut seen_row = false;
        let mut out = vec![];
        for chunk in body.split("<tr").skip(1) {
            let tag = chunk.split('>').next().unwrap_or("");
            let index = Harness::attr(tag, "data-chorale-index")
                .or_else(|| Harness::attr(tag, "data-chorale-group-index"))
                .and_then(|v| v.parse::<usize>().ok());
            match index {
                Some(index) => {
                    seen_row = true;
                    let height = (self.real)(index);
                    out.push(Drawn { index, top, height });
                    top += height;
                }
                None if !seen_row => {
                    // The top spacer: a row without an index before the first row.
                    if let Some(h) = style_height(chunk) {
                        top += h;
                    }
                }
                None => {}
            }
        }
        out
    }

    /// The first row whose top edge is at or below the sticky header when the
    /// scroller is at `scroll_top`, as `(index, top edge relative to the viewport)`.
    fn first_visible_now(&self, scroll_top: f64) -> (usize, f64) {
        let row = self
            .drawn_now()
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
            if !measures_table || me.slot.borrow().is_none() {
                return serde_json::Value::Null;
            }
            let rows = me.drawn_now();
            if rows.is_empty() {
                return serde_json::Value::Null;
            }
            if *me.pending_start.borrow() {
                *me.pending_start.borrow_mut() = false;
                let top = *me.scroll_top.borrow();
                *me.start_seen.borrow_mut() = Some(me.first_visible_now(top));
            }
            let with_tops = js.contains("chorale:measure-table");
            let mut lines: Vec<String> = vec![];
            if with_tops {
                lines.push(format!("cover:{THEAD}"));
            }
            lines.extend(rows.iter().map(|r| {
                if with_tops {
                    format!("{}:{}:{}", r.index, r.height, r.top)
                } else {
                    format!("{}:{}", r.index, r.height)
                }
            }));
            serde_json::Value::String(lines.join("\n"))
        })
    }

    /// Like `Harness::settle`, and keeps the markup snapshot the model reads.
    fn settle(&self, h: &mut Harness) {
        for _ in 0..40 {
            for _ in 0..8 {
                h.dom.process_events();
                let muts = h.dom.render_immediate_to_vec();
                h.record(&muts);
                *self.html.borrow_mut() = h.html();
            }
            let wakers: Vec<std::task::Waker> = h.frame_wakers.borrow_mut().drain(..).collect();
            for w in wakers {
                w.wake();
            }
        }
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
    *layout.html.borrow_mut() = h.html();
    if measured_first {
        // The table mounted before the model could read its markup, so the
        // first measurement found no rows. A data refresh measures again.
        let handle = h.handle();
        h.dom.in_runtime(|| {
            let mut sig = handle.signal();
            let mut s = sig.peek().clone();
            s.data_generation += 1;
            sig.set(s);
        });
        layout.settle(&mut h);
    }
    (h, layout)
}

/// Move the model scroller to `to` and deliver the scroll event, the way a
/// scrollbar drag or `scrollIntoView` does. Returns what the user sees right
/// after the jump (as the first measurement finds it): the row at the top edge
/// and its offset from the viewport top.
fn jump(h: &mut Harness, layout: &Layout, to: f64) -> (usize, f64) {
    *layout.start_seen.borrow_mut() = None;
    *layout.pending_start.borrow_mut() = true;
    *layout.scroll_top.borrow_mut() = to;
    let payload: Rc<dyn Any> = Rc::new(PlatformEventData::new(wheel_scroll(to)));
    h.dom
        .runtime()
        .handle_event("scroll", Event::new(payload, true), h.scroll_element());
    layout.settle(h);
    let seen = *layout.start_seen.borrow();
    seen.unwrap_or_else(|| layout.first_visible_now(to))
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
    let end = layout.first_visible_now(top);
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
            layout.settle(&mut h);
            layout.settle(&mut h);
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
        layout.settle(&mut h);
        let to = f64::from(to);
        jump(&mut h, &layout, to);
        layout.settle(&mut h);
        layout.settle(&mut h);
        let s = h.state();
        let top_before = *layout.scroll_top.borrow();
        let before = layout.first_visible_now(top_before);
        let panel_drawn = layout.drawn_now().iter().any(|r| r.index == opened + 1);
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
        layout.settle(&mut h);
        layout.settle(&mut h);
        let top_after = *layout.scroll_top.borrow();
        let after = layout.first_visible_now(top_after);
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
    layout.settle(&mut h);
    layout.settle(&mut h);
    jump(&mut h, &layout, 0.0);
    layout.settle(&mut h);
    layout.settle(&mut h);
    let id = match &visible_view(&h.state())[opened] {
        RenderRow::Data { id, .. } => *id,
        RenderRow::DetailPanel { .. } => panic!("row {opened} is a panel"),
    };
    *panel_open.borrow_mut() = true;
    let handle = h.handle();
    h.dom.in_runtime(|| handle.toggle_row_expansion(id));
    layout.settle(&mut h);
    layout.settle(&mut h);
    // Back to rows measured before the panel opened.
    let to = 1200.0;
    let start = jump(&mut h, &layout, to);
    layout.settle(&mut h);
    layout.settle(&mut h);
    assert_kept(
        &h,
        &layout,
        to,
        start,
        false,
        "jump back after a panel opened above",
    );
}

fn grouped_layout() -> (Cfg, RealHeight) {
    let cfg = Cfg {
        virtualized: true,
        ..Cfg::default()
    };
    let headers = PagedLayout::new(&cfg).headers;
    // Wrapped data rows are 62 px; a group header is pinned to the estimate.
    let real: RealHeight = Rc::new(move |i| {
        if headers.get(i) == Some(&true) {
            40.0
        } else {
            62.0
        }
    });
    (cfg, real)
}

/// Scroll by `step` px at a time from `from` to `to` and check, after every
/// step, that no row the user could see before moved in the scroll content:
/// the content moves exactly as far as the scroll, with no step when a row
/// crosses the top of the drawn window.
fn smooth_scroll_moves_content_exactly(h: &mut Harness, layout: &Layout, from: f64, to: f64) {
    let step = if to >= from { 20.0 } else { -20.0 };
    let mut at = from;
    let mut before = layout.drawn_now();
    while (to - at) * step > 0.0 {
        at += step;
        jump(h, layout, at);
        let now = layout.drawn_now();
        for row in &now {
            if let Some(old) = before.iter().find(|r| r.index == row.index) {
                assert!(
                    (row.top - old.top).abs() <= 1.0,
                    "scrolled to {at}: row {} moved in the content from {} to {}",
                    row.index,
                    old.top,
                    row.top
                );
            }
        }
        assert!(
            (h.state().scroll_top - at).abs() <= 1.0,
            "scrolled to {at}: the table moved the scroller to {}",
            h.state().scroll_top
        );
        before = now;
    }
}

#[test]
fn a_smooth_scroll_through_a_grouped_table_with_wrapped_rows_moves_the_content_as_far_as_the_scroll(
) {
    let (cfg, real) = grouped_layout();
    let (mut h, layout) = mount(cfg, real, true);
    smooth_scroll_moves_content_exactly(&mut h, &layout, 0.0, 2000.0);
}

#[test]
fn no_step_when_a_cached_row_crosses_the_top_of_a_grouped_table() {
    let (cfg, real) = grouped_layout();
    let (mut h, layout) = mount(cfg, real, true);
    // Measure the rows on the way down, then come back up through cached rows.
    smooth_scroll_moves_content_exactly(&mut h, &layout, 0.0, 2000.0);
    smooth_scroll_moves_content_exactly(&mut h, &layout, 2000.0, 0.0);
}
