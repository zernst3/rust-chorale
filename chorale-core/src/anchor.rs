//! Scroll anchoring for variable-height virtualized tables (issue #83).
//!
//! An adapter measures the rows it has drawn and records their real heights
//! in `TableState::row_heights`. [`anchored_scroll_top`] says where the
//! scroller must be afterwards so the row at the top edge of the viewport
//! stays where the user sees it.
//!
//! The rule is documented on [`anchored_scroll_top`].

use std::collections::HashMap;

/// Geometry of one measured row, from the DOM.
///
/// `#[non_exhaustive]`: build it with [`MeasuredRow::new`] so fields can be
/// added in a patch release.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct MeasuredRow {
    /// The row's height in CSS px.
    pub height: f64,
    /// The row's top edge in scroll content coordinates: the distance from
    /// the top of the scrolled content to the row's top edge.
    pub top: f64,
}

impl MeasuredRow {
    /// A measured row of `height` px whose top edge is `top` px from the top
    /// of the scrolled content.
    #[must_use]
    pub fn new(height: f64, top: f64) -> Self {
        Self { height, top }
    }
}

/// The inputs of [`anchored_scroll_top`].
///
/// `#[non_exhaustive]`: build it with [`AnchorInput::new`] and the `with_*`
/// methods, so inputs can be added in a patch release without breaking callers.
///
/// - `scroll_top`: the scroller's offset when the rows were measured.
/// - `cached`: `TableState::row_heights` before the measurement is recorded.
/// - `measured`: every row drawn, by view index, as the DOM shows it now.
/// - `default_row_height`: the estimate (`TableState::row_height`).
/// - `top_inset` (default 0): the height of a sticky header that covers the
///   top of the viewport. The anchor is the first row whose top edge is at or
///   below `scroll_top + top_inset`.
/// - `previous_window` (default `None`): the first and last view index drawn
///   at the previous measurement.
///
/// # Example
///
/// ```
/// use std::collections::HashMap;
/// use chorale_core::{anchored_scroll_top, AnchorInput, MeasuredRow};
///
/// // Rows 8..=12 measured at 62 px (the estimate is 40) on a first
/// // measurement: there is no earlier view to keep, so nothing moves.
/// let cached: HashMap<usize, f64> = HashMap::new();
/// let measured: HashMap<usize, MeasuredRow> = (8..=12)
///     .map(|i| (i, MeasuredRow::new(62.0, 320.0 + (i - 8) as f64 * 62.0)))
///     .collect();
/// let input = AnchorInput::new(443.0, &cached, &measured, 40.0);
/// assert_eq!(anchored_scroll_top(&input), 443.0);
///
/// // Rows 6 and 7 then enter above the previous window (8, 12) at 62 px
/// // where the spacer assumed 40 px: the scroller follows by 2 * 22 px.
/// let cached: HashMap<usize, f64> = (8..=12).map(|i| (i, 62.0)).collect();
/// let measured: HashMap<usize, MeasuredRow> = (6..=12)
///     .map(|i| (i, MeasuredRow::new(62.0, 240.0 + (i - 6) as f64 * 62.0)))
///     .collect();
/// let input = AnchorInput::new(443.0, &cached, &measured, 40.0)
///     .with_previous_window(Some((8, 12)));
/// assert_eq!(anchored_scroll_top(&input), 487.0);
/// ```
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct AnchorInput<'a> {
    /// The scroller's offset when the rows were measured.
    pub(crate) scroll_top: f64,
    /// `TableState::row_heights` before the measurement is recorded.
    pub(crate) cached: &'a HashMap<usize, f64>,
    /// Every row drawn, by view index, as the DOM shows it now.
    pub(crate) measured: &'a HashMap<usize, MeasuredRow>,
    /// The estimate (`TableState::row_height`).
    pub(crate) default_row_height: f64,
    /// Height of a sticky header covering the top of the viewport.
    pub(crate) top_inset: f64,
    /// First and last view index drawn at the previous measurement.
    pub(crate) previous_window: Option<(usize, usize)>,
}

impl<'a> AnchorInput<'a> {
    /// Inputs with no sticky header and no previous window.
    #[must_use]
    pub fn new(
        scroll_top: f64,
        cached: &'a HashMap<usize, f64>,
        measured: &'a HashMap<usize, MeasuredRow>,
        default_row_height: f64,
    ) -> Self {
        Self {
            scroll_top,
            cached,
            measured,
            default_row_height,
            top_inset: 0.0,
            previous_window: None,
        }
    }

    /// Set the height of the sticky header that covers the viewport top.
    #[must_use]
    pub fn with_top_inset(mut self, top_inset: f64) -> Self {
        self.top_inset = top_inset;
        self
    }

    /// Set the first and last view index drawn at the previous measurement.
    #[must_use]
    pub fn with_previous_window(mut self, previous_window: Option<(usize, usize)>) -> Self {
        self.previous_window = previous_window;
        self
    }
}

/// The `scrollTop` that keeps the row at the top edge of the viewport where
/// it is, after the measured rows are recorded. See [`AnchorInput`] for the
/// inputs and an example.
///
/// # The rule
///
/// A drawn row sits in the DOM at its real height, so the browser's own
/// `scrollTop` already accounts for it. Recording that height changes nothing
/// the user sees. Only a drawn row above the viewport whose real height
/// differs from the height the user last saw it at moves the content:
///
/// - a row whose height changed since the previous measurement (a detail
///   panel that grew), compared with its cached height, and
/// - a row that entered the drawn window above the previous window since the
///   previous measurement. It replaced spacer space worth the estimate (or its
///   cached height) with its real height.
///
/// The first row whose top edge is at or below the visible top of the
/// viewport (under a sticky header, if any) is the anchor. The scroller moves
/// by the sum of those differences over the rows above the anchor, which
/// leaves the anchor's offset from the viewport top unchanged. Rows that came
/// into the drawn rows below the previous window push nothing the user had
/// seen and do not count.
///
/// A first measurement, a measurement with an empty cache, or one after a jump
/// to rows the previous window did not touch has no earlier view to keep: its
/// drawn rows are just what the user landed on, and the cached heights of rows
/// the user never saw may be stale. The scroller stays where it is.
///
/// Returns `scroll_top` unchanged when nothing needs correcting. The result
/// is never negative. The pure function reads no clock and touches no DOM.
#[must_use]
pub fn anchored_scroll_top(input: &AnchorInput<'_>) -> f64 {
    let AnchorInput {
        scroll_top,
        cached,
        measured,
        default_row_height,
        top_inset,
        previous_window,
    } = *input;
    let (Some(first), Some(last)) = (
        measured.keys().min().copied(),
        measured.keys().max().copied(),
    ) else {
        return scroll_top;
    };
    // The anchor: the first drawn row whose top edge is at or below the
    // visible top of the viewport. A row partly scrolled out above it counts as
    // above the anchor, so its height change moves the scroller. When no row
    // starts below that line (one row fills the viewport) the row that covers
    // it is the anchor.
    let visible_top = scroll_top + top_inset.max(0.0);
    let anchor = (first..=last)
        .find(|i| measured.get(i).is_some_and(|m| m.top >= visible_top - 0.5))
        .or_else(|| {
            (first..=last).find(|i| {
                measured
                    .get(i)
                    .is_some_and(|m| m.top + m.height.max(0.0) > visible_top)
            })
        });
    let Some(anchor) = anchor else {
        return scroll_top;
    };
    // Without a cache there is no earlier view to compare with, and rows that
    // were drawn before the previous window ended are not "entering".
    let reference = previous_window.filter(|(prev_first, prev_last)| {
        !cached.is_empty() && first <= *prev_last && last >= *prev_first
    });
    // A jump or a first measurement has no earlier view to keep, whatever the
    // cache says: its cached heights may be stale (a panel opened, rows rewrapped).
    let Some((prev_first, prev_last)) = reference else {
        return scroll_top;
    };
    let mut shift = 0.0_f64;
    for index in first..anchor {
        // A row below the previous window came into the drawn rows after the
        // user saw them: it pushed nothing the user had seen.
        if index > prev_last {
            break;
        }
        let Some(row) = measured.get(&index) else {
            continue;
        };
        let height = row.height.max(0.0);
        if let Some(old) = cached.get(&index) {
            shift += height - old.max(0.0);
        } else if index < prev_first {
            shift += height - default_row_height.max(0.0);
        }
    }
    (scroll_top + shift).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EST: f64 = 40.0;
    const THEAD: f64 = 0.0;

    /// Rows `first..=last` at real height `height` under a spacer of `spacer` px.
    fn drawn(first: usize, last: usize, spacer: f64, height: f64) -> HashMap<usize, MeasuredRow> {
        (first..=last)
            .map(|i| {
                (
                    i,
                    MeasuredRow {
                        height,
                        top: THEAD + spacer + (i - first) as f64 * height,
                    },
                )
            })
            .collect()
    }

    #[test]
    fn rows_taller_than_the_estimate_on_a_first_measurement_do_not_move_the_scroller() {
        // 40 px estimate, 62 px rows, scrolled to 443: the window starts at
        // row 8 (11 - 3 buffer rows) under a 320 px spacer. Nothing cached.
        let measured = drawn(8, 24, 320.0, 62.0);
        let new = anchored_scroll_top(
            &AnchorInput::new(443.0, &HashMap::new(), &measured, EST)
                .with_top_inset(0.0)
                .with_previous_window(None),
        );
        assert!((new - 443.0).abs() < f64::EPSILON, "moved to {new}");
    }

    #[test]
    fn rows_shorter_than_the_estimate_on_a_first_measurement_do_not_move_the_scroller() {
        let measured = drawn(8, 24, 320.0, 25.0);
        let new = anchored_scroll_top(
            &AnchorInput::new(443.0, &HashMap::new(), &measured, EST)
                .with_top_inset(0.0)
                .with_previous_window(None),
        );
        assert!((new - 443.0).abs() < f64::EPSILON, "moved to {new}");
    }

    #[test]
    fn a_jump_to_rows_the_previous_window_did_not_touch_does_not_move_the_scroller() {
        // Rows 0..=16 were cached at 62 px. The user jumps to rows 25.. which
        // were never drawn or measured.
        let cached: HashMap<usize, f64> = (0..=16).map(|i| (i, 62.0)).collect();
        let measured = drawn(25, 40, 1054.0 + 8.0 * 40.0, 62.0);
        let new = anchored_scroll_top(
            &AnchorInput::new(1500.0, &cached, &measured, EST)
                .with_top_inset(0.0)
                .with_previous_window(Some((0, 16))),
        );
        assert!((new - 1500.0).abs() < f64::EPSILON, "moved to {new}");
    }

    #[test]
    fn a_jump_onto_rows_with_stale_cached_heights_does_not_move_the_scroller() {
        // Rows 25..=40 were cached at 40 px, but a detail panel opened or the
        // table was resized since, so they are 62 px now. The user jumps there
        // from a window (0, 16) that did not touch them: nothing moved on screen
        // between the first frame after the jump and the measurement.
        let mut cached: HashMap<usize, f64> = (0..=16).map(|i| (i, 62.0)).collect();
        cached.extend((25..=40).map(|i| (i, 40.0)));
        let measured = drawn(25, 40, 1054.0 + 8.0 * 40.0, 62.0);
        let new = anchored_scroll_top(
            &AnchorInput::new(1500.0, &cached, &measured, EST)
                .with_top_inset(0.0)
                .with_previous_window(Some((0, 16))),
        );
        assert!((new - 1500.0).abs() < f64::EPSILON, "moved to {new}");
    }

    #[test]
    fn a_cached_row_that_enters_above_the_previous_window_still_moves_the_scroller() {
        // The spacer used the cached 40 px for rows 6 and 7; they are drawn at
        // 62 px now and entered above the previous window (8, 24).
        let mut cached: HashMap<usize, f64> = (8..=24).map(|i| (i, 62.0)).collect();
        cached.insert(6, 40.0);
        cached.insert(7, 40.0);
        let measured = drawn(6, 24, 240.0, 62.0);
        let new = anchored_scroll_top(
            &AnchorInput::new(443.0, &cached, &measured, EST)
                .with_top_inset(0.0)
                .with_previous_window(Some((8, 24))),
        );
        assert!((new - (443.0 + 44.0)).abs() < 1e-9, "moved to {new}");
    }

    #[test]
    fn rows_that_entered_above_the_previous_window_move_the_scroller_by_their_growth() {
        // First measurement drew rows 8..=24 at 62 px. Recording them moved
        // the window start to row 6, which drew rows 6 and 7 at 62 px where
        // the spacer assumed 40 px: the content moved down by 2 * 22.
        let cached: HashMap<usize, f64> = (8..=24).map(|i| (i, 62.0)).collect();
        let measured = drawn(6, 24, 240.0, 62.0);
        let new = anchored_scroll_top(
            &AnchorInput::new(443.0, &cached, &measured, EST)
                .with_top_inset(0.0)
                .with_previous_window(Some((8, 24))),
        );
        assert!((new - (443.0 + 44.0)).abs() < 1e-9, "moved to {new}");
    }

    #[test]
    fn a_detail_panel_growing_above_the_viewport_moves_the_scroller_by_its_growth() {
        // Rows 10..=30, the panel is row 12 and grew from 120 to 320 px.
        let cached: HashMap<usize, f64> = (10..=30)
            .map(|i| (i, if i == 12 { 120.0 } else { 62.0 }))
            .collect();
        let mut measured = drawn(10, 30, 10.0 * 62.0, 62.0);
        // Rebuild the tops with the grown panel.
        let mut top = 10.0 * 62.0;
        for i in 10..=30 {
            let height = if i == 12 { 320.0 } else { 62.0 };
            measured.insert(i, MeasuredRow { height, top });
            top += height;
        }
        // Scrolled so row 14 is the first one at the top edge.
        let scroll_top = measured[&14].top + 10.0;
        let new = anchored_scroll_top(
            &AnchorInput::new(scroll_top, &cached, &measured, EST)
                .with_top_inset(0.0)
                .with_previous_window(Some((10, 30))),
        );
        assert!((new - (scroll_top + 200.0)).abs() < 1e-9, "moved to {new}");
    }

    #[test]
    fn a_row_below_the_anchor_that_changes_height_does_not_move_the_scroller() {
        let cached: HashMap<usize, f64> = (0..=20).map(|i| (i, 62.0)).collect();
        let mut measured = drawn(0, 20, 0.0, 62.0);
        measured.insert(
            18,
            MeasuredRow {
                height: 200.0,
                top: 18.0 * 62.0,
            },
        );
        let new = anchored_scroll_top(
            &AnchorInput::new(300.0, &cached, &measured, EST)
                .with_top_inset(0.0)
                .with_previous_window(Some((0, 20))),
        );
        assert!((new - 300.0).abs() < f64::EPSILON, "moved to {new}");
    }

    #[test]
    fn the_anchor_row_keeps_its_offset_from_the_viewport_top() {
        // Property check on the 40 vs 62 case with a second measurement: the
        // anchor's offset before the content moved equals its offset after
        // the scroller follows the correction.
        let cached: HashMap<usize, f64> = (8..=24).map(|i| (i, 62.0)).collect();
        let measured = drawn(6, 24, 240.0, 62.0);
        let scroll_top = 443.0;
        let anchor = (6..=24).find(|i| measured[i].top >= scroll_top);
        let Some(anchor) = anchor else {
            panic!("no row below the top edge");
        };
        // Where the anchor was drawn before rows 6 and 7 replaced spacer.
        let before = measured[&anchor].top - 2.0 * (62.0 - EST) - scroll_top;
        let new = anchored_scroll_top(
            &AnchorInput::new(scroll_top, &cached, &measured, EST)
                .with_top_inset(0.0)
                .with_previous_window(Some((8, 24))),
        );
        let after = measured[&anchor].top - new;
        assert!((before - after).abs() < 1e-9, "{before} vs {after}");
    }

    #[test]
    fn empty_measurements_leave_the_scroller_alone() {
        let new = anchored_scroll_top(
            &AnchorInput::new(100.0, &HashMap::new(), &HashMap::new(), EST)
                .with_top_inset(0.0)
                .with_previous_window(None),
        );
        assert!((new - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn the_result_is_never_negative() {
        let cached: HashMap<usize, f64> = (0..=10).map(|i| (i, 500.0)).collect();
        let measured = drawn(0, 10, 0.0, 10.0);
        let new = anchored_scroll_top(
            &AnchorInput::new(520.0, &cached, &measured, EST)
                .with_top_inset(0.0)
                .with_previous_window(Some((0, 10))),
        );
        assert!(new >= 0.0);
    }

    #[test]
    fn a_cleared_cache_ignores_the_previous_window() {
        // A sort cleared the cache: rows in the new window are not entering.
        let measured = drawn(0, 16, 0.0, 62.0);
        let new = anchored_scroll_top(
            &AnchorInput::new(300.0, &HashMap::new(), &measured, EST)
                .with_top_inset(0.0)
                .with_previous_window(Some((20, 40))),
        );
        assert!((new - 300.0).abs() < f64::EPSILON);
    }
}
