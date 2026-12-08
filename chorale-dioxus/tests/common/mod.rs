//! Shared harness for the grouped-table keyboard and scroll tests (issue #51).
//!
//! It mounts the real `Table` in a `VirtualDom`, reads the element ids of its
//! event listeners from the mutation stream and sends events (keydown,
//! scroll, focus, click) through `Runtime::handle_event` the way a renderer
//! does. A fake `Document` records every `eval` script the table runs and
//! answers measurement scripts with geometry chosen by the test, so the
//! scroll-follow logic runs without a browser. What only a browser can show
//! (real layout, real scrolling) is covered by the hand-test steps in
//! `docs/QA.md` section 16a.

#![allow(dead_code, unused_imports, clippy::unwrap_used, clippy::expect_used)]

pub use std::any::Any;
pub use std::cell::RefCell;
pub use std::collections::HashMap;
pub use std::rc::Rc;
use std::task::{Context, Poll};

pub use chorale_core::{
    visible_grouped_view, ActiveCell, CellValue, ColumnDef, ColumnId, EditorKind,
    GroupedPaginationMode, GroupedRow, RowId, TableState,
};
pub use chorale_dioxus::{
    use_table, CellRenderer, CellRenderers, GroupHeaderContext, Table, UseTableHandle,
};
pub use dioxus::dioxus_core::{AttributeValue, ElementId, Event, Mutation, Mutations};
use dioxus::document::{Document, Eval, EvalError, Evaluator};
pub use dioxus::prelude::*;
use dioxus::signals::Owner;
pub use dioxus_html::{
    Code, Key, Location, Modifiers, PlatformEventData, SerializedFocusData,
    SerializedHtmlEventConverter, SerializedKeyboardData, SerializedMouseData,
    SerializedScrollData,
};

// ---------------------------------------------------------------------------
// Fixture
// ---------------------------------------------------------------------------

pub const GROUPS: usize = 8;
pub const ROWS_PER_GROUP: usize = 10;

#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub group: String,
    pub name: String,
}

#[derive(Clone, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct Cfg {
    pub hook: bool,
    pub selection: bool,
    pub virtualized: bool,
    /// Give the name column a text editor (for Enter-to-edit checks).
    pub editable: bool,
    /// Set a detail renderer (adds the detail-expander column).
    pub detail: bool,
    /// No grouping at all.
    pub ungrouped: bool,
    /// Override `page_size` (default 50).
    pub page_size: Option<usize>,
    /// Initial `scroll_top` (so a virtualized window starts away from the top).
    pub initial_scroll: f64,
    /// A text filter on the name column, with the filter row shown.
    pub filter: bool,
    /// `variable_row_height` on the table.
    pub variable: bool,
    /// A `CellRenderer` on the name column that renders a button (DOM id
    /// `cell-btn-<name>`) and a text input (`cell-input-<name>`) in each cell.
    pub cell_controls: bool,
    /// The column visibility toolbar (`column_toolbar`).
    pub column_toolbar: bool,
    /// A `selection_toolbar` slot holding one button (DOM id
    /// `selection-toolbar-btn`).
    pub selection_toolbar: bool,
}

/// Props for the fixture app. `slot` hands the table handle back to the test.
#[derive(Clone)]
pub struct Props {
    pub cfg: Cfg,
    pub slot: Rc<RefCell<Option<UseTableHandle<Item>>>>,
}

impl PartialEq for Props {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

pub fn dataset() -> Vec<(RowId, Item)> {
    (0..GROUPS * ROWS_PER_GROUP)
        .map(|i| {
            (
                RowId::new(),
                Item {
                    group: format!("Group {}", i / ROWS_PER_GROUP),
                    name: format!("Item {i}"),
                },
            )
        })
        .collect()
}

#[allow(clippy::needless_pass_by_value)]
pub fn app(props: Props) -> Element {
    let cfg = props.cfg.clone();
    let table = use_table(move || {
        let name = ColumnDef::new(ColumnId("name"), "Name", |r: &Item| {
            CellValue::Text(r.name.clone())
        });
        let name = if cfg.editable {
            name.editor(EditorKind::Text)
        } else {
            name
        };
        let name = if cfg.filter {
            name.filter(chorale_core::FilterKind::Text)
        } else {
            name
        };
        let columns = vec![
            ColumnDef::new(ColumnId("group"), "Group", |r: &Item| {
                CellValue::Text(r.group.clone())
            }),
            name,
        ];
        let mut s = TableState::new(dataset(), columns);
        if !cfg.ungrouped {
            s.grouping = vec![ColumnId("group")];
        }
        if cfg.virtualized {
            s.grouped_pagination = GroupedPaginationMode::Virtualized;
        }
        if let Some(n) = cfg.page_size {
            s.page_size = n;
        }
        s.scroll_top = cfg.initial_scroll;
        s
    });
    *props.slot.borrow_mut() = Some(table);
    let header_cb = Callback::new(|ctx: GroupHeaderContext| {
        rsx! {
            strong { "{ctx.label}" }
            select { aria_label: "Group action", option { "Keep" } }
        }
    });
    let detail_cb = Callback::new(|item: Item| rsx! { p { "detail {item.name}" } });
    // A dynamic `id` (interpolated) so the harness records it.
    let toolbar_id = "selection-toolbar-btn";
    let selection_toolbar = props.cfg.selection_toolbar.then(|| {
        rsx! {
            button { id: "{toolbar_id}", onclick: move |_| {}, "Delete selected" }
        }
    });
    let mut renderers: HashMap<ColumnId, CellRenderer> = HashMap::new();
    if props.cfg.cell_controls {
        let controls: CellRenderer = std::sync::Arc::new(|val: &CellValue| {
            let name = match val {
                CellValue::Text(t) => t.clone(),
                other => format!("{other:?}"),
            };
            rsx! {
                button { id: "cell-btn-{name}", onclick: move |_| {}, "Open" }
                input { id: "cell-input-{name}", r#type: "text", oninput: move |_| {} }
            }
        });
        renderers.insert(ColumnId("name"), controls);
    }
    rsx! {
        Table::<Item> {
            handle: table,
            selection_enabled: props.cfg.selection,
            group_header_renderer: if props.cfg.hook { Some(header_cb) } else { None },
            detail_renderer: if props.cfg.detail { Some(detail_cb) } else { None },
            filter_enabled: props.cfg.filter,
            variable_row_height: props.cfg.variable,
            cell_renderers: CellRenderers::new(renderers),
            column_toolbar: props.cfg.column_toolbar,
            selection_toolbar: selection_toolbar,
        }
    }
}

// ---------------------------------------------------------------------------
// Fake document: records eval scripts, answers measurement scripts
// ---------------------------------------------------------------------------

/// What the fake document answers for one script.
pub type Reply = Rc<dyn Fn(&str) -> serde_json::Value>;

pub struct FakeEval {
    /// Computed from `reply` when the script answers (after any yield), so
    /// the answer reflects writes made in between, as in a browser.
    pub value: Option<serde_json::Value>,
    pub reply: Reply,
    pub js: String,
    /// Scripts that wait for animation frames answer only after this many
    /// harness "frames" (settle cycles), so renders, effects and their eval
    /// round trips (microtasks in a browser, much shorter than two frames)
    /// run first.
    pub pending_frames: u8,
    /// Wakers of evals waiting for a frame; the harness wakes them once per
    /// settle cycle.
    pub frame_wakers: Rc<RefCell<Vec<std::task::Waker>>>,
}

impl Evaluator for FakeEval {
    fn send(&self, _data: serde_json::Value) -> Result<(), EvalError> {
        Ok(())
    }
    fn poll_recv(&mut self, cx: &mut Context<'_>) -> Poll<Result<serde_json::Value, EvalError>> {
        if self.pending_frames > 0 {
            self.pending_frames -= 1;
            self.frame_wakers.borrow_mut().push(cx.waker().clone());
            return Poll::Pending;
        }
        Poll::Ready(Ok(self.answer()))
    }
    fn poll_join(&mut self, _: &mut Context<'_>) -> Poll<Result<serde_json::Value, EvalError>> {
        Poll::Ready(Ok(self.answer()))
    }
}

impl FakeEval {
    fn answer(&mut self) -> serde_json::Value {
        if self.value.is_none() {
            self.value = Some((self.reply)(&self.js));
        }
        self.value.clone().unwrap_or(serde_json::Value::Null)
    }
}

pub struct FakeDocument {
    pub log: Rc<RefCell<Vec<String>>>,
    pub frame_wakers: Rc<RefCell<Vec<std::task::Waker>>>,
    pub reply: Reply,
    // Keeps every eval's storage alive; dropping an owner ends its eval.
    pub owners: RefCell<Vec<Owner>>,
}

impl Document for FakeDocument {
    fn eval(&self, js: String) -> Eval {
        let waits_for_frames = js.contains("requestAnimationFrame");
        self.log.borrow_mut().push(js.clone());
        // Scripts that are never awaited (fire-and-forget writes) still take
        // effect on the model right away.
        let value = (!waits_for_frames).then(|| (self.reply)(&js));
        let owner = Owner::default();
        let boxed: Box<dyn Evaluator> = Box::new(FakeEval {
            value,
            reply: self.reply.clone(),
            js,
            pending_frames: if waits_for_frames { 2 } else { 0 },
            frame_wakers: self.frame_wakers.clone(),
        });
        let eval = Eval::new(owner.insert(boxed));
        self.owners.borrow_mut().push(owner);
        eval
    }
}

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

pub struct Harness {
    pub dom: VirtualDom,
    /// Evals waiting for an animation frame (see `FakeEval`).
    pub frame_wakers: Rc<RefCell<Vec<std::task::Waker>>>,
    pub slot: Rc<RefCell<Option<UseTableHandle<Item>>>>,
    pub evals: Rc<RefCell<Vec<String>>>,
    /// Element id -> value of its dynamic `id` attribute.
    pub dom_ids: HashMap<ElementId, String>,
    /// Element id -> value of its dynamic `style` attribute.
    pub styles: HashMap<ElementId, String>,
    /// (event name, element id) of every live listener.
    pub listeners: Vec<(String, ElementId)>,
    /// The fixture config, so a finder can replay it on a scratch harness.
    pub cfg: Cfg,
    /// Every `style` value written to each live element since it was
    /// created, in order. More than one entry means the element's `style`
    /// was rewritten in place (see `painted_style`).
    pub style_history: HashMap<ElementId, Vec<String>>,
}

pub fn null_reply() -> Reply {
    Rc::new(|_| serde_json::Value::Null)
}

impl Harness {
    pub fn new(cfg: Cfg) -> Self {
        Self::with_reply(cfg, null_reply())
    }

    pub fn with_reply(cfg: Cfg, reply: Reply) -> Self {
        dioxus_html::set_event_converter(Box::new(SerializedHtmlEventConverter));
        let slot = Rc::new(RefCell::new(None));
        let evals = Rc::new(RefCell::new(Vec::new()));
        let dom = VirtualDom::new_with_props(
            app,
            Props {
                cfg: cfg.clone(),
                slot: slot.clone(),
            },
        );
        let frame_wakers = Rc::new(RefCell::new(Vec::new()));
        let doc: Rc<dyn Document> = Rc::new(FakeDocument {
            log: evals.clone(),
            frame_wakers: frame_wakers.clone(),
            reply,
            owners: RefCell::new(Vec::new()),
        });
        dom.provide_root_context(doc);
        let mut h = Self {
            dom,
            frame_wakers,
            slot,
            evals,
            dom_ids: HashMap::new(),
            styles: HashMap::new(),
            listeners: Vec::new(),
            cfg,
            style_history: HashMap::new(),
        };
        let muts = h.dom.rebuild_to_vec();
        h.record(&muts);
        h.settle();
        h
    }

    pub fn record(&mut self, muts: &Mutations) {
        for m in &muts.edits {
            match m {
                Mutation::SetAttribute {
                    name,
                    value: AttributeValue::Text(v),
                    id,
                    ..
                } => {
                    if *name == "id" {
                        self.dom_ids.insert(*id, v.clone());
                    } else if *name == "style" {
                        self.styles.insert(*id, v.clone());
                        self.style_history.entry(*id).or_default().push(v.clone());
                    }
                }
                // A new element under a reused id starts with no attributes,
                // and a removed one has none left.
                Mutation::LoadTemplate { id, .. }
                | Mutation::AssignId { id, .. }
                | Mutation::CreatePlaceholder { id }
                | Mutation::CreateTextNode { id, .. }
                | Mutation::Remove { id }
                | Mutation::ReplaceWith { id, .. } => {
                    self.styles.remove(id);
                    self.dom_ids.remove(id);
                    self.style_history.remove(id);
                }
                Mutation::NewEventListener { name, id } => {
                    self.listeners.push((name.clone(), *id));
                }
                Mutation::RemoveEventListener { name, id } => {
                    self.listeners.retain(|(n, i)| !(n == name && i == id));
                }
                _ => {}
            }
        }
    }

    /// Run spawned tasks and re-render until nothing is left to do.
    /// Run spawned tasks and re-render until nothing is left to do. Each
    /// cycle ends a "frame": evals waiting for an animation frame are woken
    /// after the renders, effects and tasks of that cycle have run.
    pub fn settle(&mut self) {
        for _ in 0..40 {
            for _ in 0..8 {
                self.dom.process_events();
                let muts = self.dom.render_immediate_to_vec();
                self.record(&muts);
            }
            let wakers: Vec<std::task::Waker> = self.frame_wakers.borrow_mut().drain(..).collect();
            for w in wakers {
                w.wake();
            }
        }
    }

    pub fn handle(&self) -> UseTableHandle<Item> {
        self.slot.borrow().expect("table mounted")
    }

    pub fn state(&self) -> TableState<Item> {
        let h = self.handle();
        self.dom.in_runtime(|| h.signal().peek().clone())
    }

    pub fn active(&self) -> Option<ActiveCell> {
        self.state().active_cell
    }

    pub fn set_active(&mut self, row_idx: usize, col: &'static str) {
        let h = self.handle();
        self.dom.in_runtime(|| {
            let mut sig = h.signal();
            let mut s = sig.peek().clone();
            s.active_cell = Some(ActiveCell::new(row_idx, ColumnId(col)));
            s.range_selection = vec![chorale_core::RangeSelection::single(row_idx, ColumnId(col))];
            sig.set(s);
        });
        self.settle();
    }

    /// The table's keyboard container: the element whose dynamic id ends in `-kb`.
    pub fn kb_element(&self) -> ElementId {
        let (_, id) = self
            .listeners
            .iter()
            .find(|(n, id)| {
                n == "keydown" && self.dom_ids.get(id).is_some_and(|v| v.ends_with("-kb"))
            })
            .expect("keyboard container listener");
        *id
    }

    pub fn press_on(&mut self, element: ElementId, key: Key, modifiers: Modifiers) {
        let data = SerializedKeyboardData::new(
            key,
            Code::Unidentified,
            Location::Standard,
            false,
            modifiers,
            false,
        );
        let payload: Rc<dyn Any> = Rc::new(PlatformEventData::new(Box::new(data)));
        self.dom
            .runtime()
            .handle_event("keydown", Event::new(payload, true), element);
        self.settle();
    }

    /// Send any event with `data` as its platform payload to `element`.
    pub fn fire(&mut self, name: &str, data: Box<dyn Any>, element: ElementId) {
        let payload: Rc<dyn Any> = Rc::new(PlatformEventData::new(data));
        self.dom
            .runtime()
            .handle_event(name, Event::new(payload, true), element);
        self.settle();
    }

    /// The table's scroll container (dynamic id `chorale-scroll-N`).
    pub fn scroll_element(&self) -> ElementId {
        let (_, id) =
            self.listeners
                .iter()
                .find(|(n, id)| {
                    n == "scroll"
                        && self.dom_ids.get(id).is_some_and(|v| {
                            v.starts_with("chorale-scroll-") && !v.ends_with("-kb")
                        })
                })
                .expect("scroll container listener");
        *id
    }

    /// Like `press_on`, and report whether the browser default stays enabled
    /// (`true` means the handler did not call `prevent_default`).
    pub fn press_default(&mut self, element: ElementId, key: Key, modifiers: Modifiers) -> bool {
        let data = SerializedKeyboardData::new(
            key,
            Code::Unidentified,
            Location::Standard,
            false,
            modifiers,
            false,
        );
        let payload: Rc<dyn Any> = Rc::new(PlatformEventData::new(Box::new(data)));
        let event = Event::new(payload, true);
        let probe = event.clone();
        self.dom.runtime().handle_event("keydown", event, element);
        self.settle();
        probe.default_action_enabled()
    }

    /// Element ids of the rendered data cells (`<td>`s with a click
    /// listener and the fixed data-cell style), in document order. Valid
    /// right after `Harness::new` (first render); `cells_per_row` cells each.
    pub fn data_cells(&self) -> Vec<ElementId> {
        self.listeners
            .iter()
            .filter(|(n, id)| {
                n == "click"
                    && self
                        .styles
                        .get(id)
                        .is_some_and(|s| s.starts_with("position: relative; padding: 0.5rem 1rem;"))
            })
            .map(|(_, id)| *id)
            .collect()
    }

    /// Names of the live listeners on `element`.
    fn listener_names(&self, element: ElementId) -> Vec<&str> {
        self.listeners
            .iter()
            .filter(|(_, id)| *id == element)
            .map(|(n, _)| n.as_str())
            .collect()
    }

    /// Element ids of the checkboxes without a dynamic id: the select-all
    /// checkbox and the row checkboxes, the elements whose only listener is
    /// `change`. The footer's page input also listens to `change`, but it
    /// listens to `input` too, so it is left out. Listener creation order is
    /// not document order (the footer is created before the `<thead>`), so
    /// use `select_all_checkbox` and `row_checkboxes` to tell them apart.
    /// Valid right after `Harness::new`.
    pub fn plain_checkboxes(&self) -> Vec<ElementId> {
        self.listeners
            .iter()
            .filter(|(n, id)| {
                n == "change"
                    && !self.dom_ids.contains_key(id)
                    && self.listener_names(*id) == ["change"]
            })
            .map(|(_, id)| *id)
            .collect()
    }

    /// The `<thead>` select-all checkbox, found by what it does: of the
    /// `plain_checkboxes`, the one whose change selects every row. Each
    /// candidate is tried on a scratch harness built from the same config,
    /// which assigns the same element ids. Valid right after `Harness::new`.
    pub fn select_all_checkbox(&self) -> ElementId {
        let total = dataset().len();
        self.plain_checkboxes()
            .into_iter()
            .find(|el| {
                let mut scratch = Harness::new(self.cfg.clone());
                let data = dioxus_html::SerializedFormData::new("true".into(), Vec::new());
                scratch.fire("change", Box::new(data), *el);
                scratch.state().selection.len() == total
            })
            .expect("select-all checkbox (selection on)")
    }

    /// The row selection checkboxes in creation order, which for the rows
    /// of one render is document order. Valid right after `Harness::new`.
    pub fn row_checkboxes(&self) -> Vec<ElementId> {
        let all = self.select_all_checkbox();
        let toolbar = self.column_toolbar_checkboxes();
        self.plain_checkboxes()
            .into_iter()
            .filter(|el| *el != all && !toolbar.contains(el))
            .collect()
    }

    /// The column visibility toolbar's checkboxes, found by what they do:
    /// of the `plain_checkboxes`, those whose change hides a column (tried
    /// on a scratch harness, like `select_all_checkbox`). Empty unless
    /// `Cfg::column_toolbar`. Valid right after `Harness::new`.
    pub fn column_toolbar_checkboxes(&self) -> Vec<ElementId> {
        if !self.cfg.column_toolbar {
            return Vec::new();
        }
        // One checkbox per column: stop trying candidates once all are found.
        // The toolbar's listeners are created after the rows' and the
        // select-all's, so try from the end.
        let columns = self.state().columns.len();
        let mut found = Vec::new();
        for el in self.plain_checkboxes().into_iter().rev() {
            if found.len() == columns {
                break;
            }
            let mut scratch = Harness::new(self.cfg.clone());
            let data = dioxus_html::SerializedFormData::new("false".into(), Vec::new());
            scratch.fire("change", Box::new(data), el);
            if scratch.state().column_visibility.values().any(|v| !v) {
                found.push(el);
            }
        }
        found.reverse();
        found
    }

    /// The filter row's text input: the only element whose sole listener is
    /// `input` (the footer's page input also listens to `change`).
    pub fn filter_input(&self) -> ElementId {
        let found: Vec<ElementId> = self
            .listeners
            .iter()
            .filter(|(n, id)| n == "input" && self.listener_names(*id) == ["input"])
            .map(|(_, id)| *id)
            .collect();
        assert_eq!(found.len(), 1, "exactly one filter input (filter on)");
        found[0]
    }

    /// The footer's go-to-page number input (listens to `input` and
    /// `change`).
    pub fn page_input(&self) -> ElementId {
        let found: Vec<ElementId> = self
            .listeners
            .iter()
            .filter(|(n, id)| n == "input" && self.listener_names(*id) == ["input", "change"])
            .map(|(_, id)| *id)
            .collect();
        assert_eq!(found.len(), 1, "exactly one page input");
        found[0]
    }

    /// Plain left click on `element`.
    pub fn click(&mut self, element: ElementId, modifiers: Modifiers) {
        use dioxus_html::geometry::{ClientPoint, ElementPoint, PagePoint, ScreenPoint};
        let data = SerializedMouseData::new(
            Some(dioxus_html::input_data::MouseButton::Primary),
            dioxus_html::input_data::MouseButtonSet::empty(),
            dioxus_html::geometry::Coordinates::new(
                ScreenPoint::origin(),
                ClientPoint::origin(),
                ElementPoint::origin(),
                PagePoint::origin(),
            ),
            modifiers,
        );
        self.fire("click", Box::new(data), element);
    }

    /// Opening tag of the keyboard container `<div>`.
    pub fn kb_tag(&self) -> String {
        let html = self.html();
        html.split("<div ")
            .skip(1)
            .map(|t| t.split('>').next().unwrap_or("").to_owned())
            .find(|t| t.contains("-kb\""))
            .unwrap_or_default()
    }

    /// Value of attribute `name` in an opening tag.
    pub fn attr(tag: &str, name: &str) -> Option<String> {
        let needle = format!(" {name}=\"");
        let at = tag.find(&needle)? + needle.len();
        Some(tag[at..].split('"').next()?.to_owned())
    }

    /// Indexes of the grouped rows rendered right now, in document order.
    pub fn rendered_rows(&self) -> Vec<usize> {
        self.html()
            .split("<tr ")
            .skip(1)
            .filter_map(|t| {
                let tag = t.split('>').next().unwrap_or("");
                Self::attr(tag, "data-chorale-index")
                    .or_else(|| Self::attr(tag, "data-chorale-group-index"))
                    .and_then(|v| v.parse().ok())
            })
            .collect()
    }

    pub fn press(&mut self, key: Key) {
        let kb = self.kb_element();
        self.press_on(kb, key, Modifiers::empty());
    }

    pub fn press_mod(&mut self, key: Key, modifiers: Modifiers) {
        let kb = self.kb_element();
        self.press_on(kb, key, modifiers);
    }

    pub fn html(&self) -> String {
        dioxus_ssr::render(&self.dom)
    }

    /// The live element whose dynamic `id` attribute is `dom_id`.
    pub fn element_by_dom_id(&self, dom_id: &str) -> Option<ElementId> {
        self.dom_ids
            .iter()
            .find(|(_, v)| v.as_str() == dom_id)
            .map(|(id, _)| *id)
    }

    /// The inline declarations a browser keeps on the element with DOM id
    /// `dom_id`, as `(property, value)` pairs. The `style` it was created
    /// with comes from the markup (a static style never changes); every
    /// later write goes through `apply_style_write`, a model of the Dioxus
    /// web interpreter's `style` setter. `None` when no element has that id.
    pub fn painted_style(&self, dom_id: &str) -> Option<Vec<(String, String)>> {
        let html = self.html();
        let needle = format!(" id=\"{dom_id}\"");
        let tag = html.split('<').find(|t| {
            t.split('>')
                .next()
                .is_some_and(|open| open.contains(&needle))
        })?;
        let open = tag.split('>').next().unwrap_or("");
        let history = self
            .element_by_dom_id(dom_id)
            .and_then(|el| self.style_history.get(&el))
            .cloned()
            .unwrap_or_default();
        let (first, writes) = match history.split_first() {
            Some((first, rest)) => (first.clone(), rest.to_vec()),
            None => (Self::attr(open, "style").unwrap_or_default(), Vec::new()),
        };
        let mut decls = parse_style(&first);
        for w in &writes {
            decls = apply_style_write(&decls, w);
        }
        Some(decls)
    }

    /// Opening tag of the `<tr>` that renders grouped row `idx` (a data row
    /// carries `data-chorale-index`, a header `data-chorale-group-index`).
    pub fn tr_tag(&self, idx: usize) -> Option<String> {
        let html = self.html();
        let data = format!(" data-chorale-index=\"{idx}\"");
        let header = format!(" data-chorale-group-index=\"{idx}\"");
        html.split("<tr ")
            .skip(1)
            .map(|t| t.split('>').next().unwrap_or("").to_owned())
            .find(|t| t.contains(&data) || t.contains(&header))
    }

    pub fn evals_since(&self, from: usize) -> Vec<String> {
        self.evals.borrow()[from..].to_vec()
    }

    pub fn eval_count(&self) -> usize {
        self.evals.borrow().len()
    }
}

/// `prop: value;` pairs of an inline style, in order.
pub fn parse_style(style: &str) -> Vec<(String, String)> {
    style
        .split(';')
        .filter_map(|d| {
            let (p, v) = d.split_once(':')?;
            Some((p.trim().to_owned(), v.trim().to_owned()))
        })
        .filter(|(p, _)| !p.is_empty())
        .collect()
}

/// CSS shorthands that occur in chorale's inline styles.
const SHORTHANDS: &[&str] = &[
    "background",
    "border",
    "border-top",
    "border-right",
    "border-bottom",
    "border-left",
    "outline",
    "padding",
    "padding-block",
    "padding-inline",
    "margin",
    "font",
    "overflow",
];

/// What a browser keeps after the Dioxus 0.7 web interpreter writes `new`
/// to the `style` of a mounted element whose inline declarations are `old`
/// (`setAttributeInner` in `dioxus-interpreter-js`, `set_attribute.ts`).
/// The setter saves every old property with `getPropertyValue`, sets the
/// attribute, then calls `setProperty(prop, saved)` for each saved property
/// that now reads empty. A property of a shorthand declared with `var(..)`
/// always reads empty (its value waits for substitution), so:
/// - an old `var()` shorthand that the new style declares with `var()`
///   again is removed (`setProperty(prop, "")` removes it);
/// - an old declaration the new style does not have is put back, except an
///   old `var()` shorthand, which was saved as empty;
/// - an old plain declaration whose shorthand the new style declares with
///   `var()` wins over the new one.
///
/// Checked in Chromium: rewriting `background: var(--chorale-group-header-bg,
/// #f0f4ff); font-weight: 600;` with the same value plus `height: 40px;`
/// leaves `font-weight: 600; height: 40px;` and a transparent background.
pub fn apply_style_write(old: &[(String, String)], new: &str) -> Vec<(String, String)> {
    let is_var_shorthand = |p: &str, v: &str| SHORTHANDS.contains(&p) && v.contains("var(");
    let mut out = parse_style(new);
    for (p, v) in old {
        let now = out.iter().position(|(q, _)| q == p);
        let now_var = now.is_some_and(|i| is_var_shorthand(p, &out[i].1));
        if is_var_shorthand(p, v) {
            if now_var {
                out.retain(|(q, _)| q != p);
            }
        } else if now.is_none() {
            out.push((p.clone(), v.clone()));
        } else if now_var {
            if let Some(i) = now {
                out[i].1.clone_from(v);
            }
        }
    }
    out
}

/// The background color an element's inline declarations paint, if any:
/// `background-color`, else the `background` shorthand.
pub fn background_of(decls: &[(String, String)]) -> Option<String> {
    let get = |p: &str| decls.iter().find(|(q, _)| q == p).map(|(_, v)| v.clone());
    get("background-color").or_else(|| get("background"))
}

pub fn view_of(s: &TableState<Item>) -> Vec<GroupedRow<Item>> {
    visible_grouped_view(s)
}

pub fn is_header(s: &TableState<Item>, idx: usize) -> bool {
    matches!(view_of(s).get(idx), Some(GroupedRow::Header { .. }))
}

pub fn header_collapsed(s: &TableState<Item>, idx: usize) -> bool {
    match view_of(s).get(idx) {
        Some(GroupedRow::Header { is_collapsed, .. }) => *is_collapsed,
        _ => panic!("row {idx} is not a header"),
    }
}

pub const ON_OFF: [bool; 2] = [true, false];

// ---------------------------------------------------------------------------
// Fix 2: scroll-follow keeps the active row fully visible
// ---------------------------------------------------------------------------

/// Index `N` from the first `data-chorale-index="N"` in a script.
pub fn script_row_index(js: &str) -> Option<usize> {
    let at = js.find("data-chorale-index=\"")? + "data-chorale-index=\"".len();
    js[at..].split('"').next()?.parse().ok()
}

/// Value `X` of the last `scrollTop = X;` write in a script.
/// Accepts every form the table writes: `scrollTop = X;`, `scrollTop=X;`
/// and `scrollTo({ top: X, ... })`.
pub fn script_scroll_write(js: &str) -> Option<f64> {
    ["scrollTop = ", "scrollTop=", "scrollTo({ top: "]
        .iter()
        .filter_map(|pat| js.rfind(pat).map(|at| at + pat.len()))
        .max()
        .and_then(|at| js[at..].split([';', ',', '}']).next()?.trim().parse().ok())
}

pub const THEAD_H: f64 = 41.0;
pub const CLIENT_H: f64 = 500.0;
pub const DATA_H: f64 = 40.0;
pub const HEADER_H: f64 = 37.0;

/// A Paged-mode browser stand-in: every row of the page is rendered, header
/// rows are 37px and data rows 40px (`row_height` is 40), under a 41px sticky
/// `<thead>`. It answers row measurements from that layout and applies the
/// `scrollTop` writes the table sends.
#[derive(Clone)]
pub struct PagedLayout {
    pub headers: Rc<Vec<bool>>,
    pub scroll_top: Rc<RefCell<f64>>,
}

impl PagedLayout {
    pub fn new(cfg: &Cfg) -> Self {
        // The fixture's grouped view, built the same way the app builds it.
        let mut s = TableState::new(
            dataset(),
            vec![ColumnDef::new(ColumnId("group"), "Group", |r: &Item| {
                CellValue::Text(r.group.clone())
            })],
        );
        s.grouping = vec![ColumnId("group")];
        if cfg.virtualized {
            s.grouped_pagination = GroupedPaginationMode::Virtualized;
        }
        let headers = visible_grouped_view(&s)
            .iter()
            .map(|r| matches!(r, GroupedRow::Header { .. }))
            .collect();
        Self {
            headers: Rc::new(headers),
            scroll_top: Rc::new(RefCell::new(0.0)),
        }
    }

    pub fn height(&self, idx: usize) -> f64 {
        if self.headers[idx] {
            HEADER_H
        } else {
            DATA_H
        }
    }

    /// Row top in scroll-content coordinates.
    pub fn top(&self, idx: usize) -> f64 {
        THEAD_H + (0..idx).map(|i| self.height(i)).sum::<f64>()
    }

    pub fn reply(&self) -> Reply {
        let me = self.clone();
        Rc::new(move |js: &str| {
            if let Some(v) = script_scroll_write(js) {
                *me.scroll_top.borrow_mut() = v;
            }
            if !js.contains("chorale:measure-row") {
                return serde_json::Value::Null;
            }
            let st = *me.scroll_top.borrow();
            match script_row_index(js) {
                Some(i) if i < me.headers.len() => {
                    serde_json::json!([1, me.top(i), me.height(i), st, CLIENT_H, THEAD_H, THEAD_H])
                }
                _ => serde_json::json!([0, 0, 0, st, CLIENT_H, THEAD_H, THEAD_H]),
            }
        })
    }

    /// Whether row `idx` lies fully inside the band below the sticky header.
    pub fn fully_visible(&self, idx: usize) -> bool {
        let st = *self.scroll_top.borrow();
        let top = self.top(idx);
        top >= st + THEAD_H - 0.5 && top + self.height(idx) <= st + CLIENT_H + 0.5
    }
}

// ---------------------------------------------------------------------------
// Scroll-follow is keyboard-driven only
// ---------------------------------------------------------------------------

pub fn wheel_scroll(scroll_top: f64) -> Box<dyn Any> {
    Box::new(SerializedScrollData {
        scroll_top,
        scroll_left: 0.0,
        scroll_width: 1000,
        scroll_height: 4000,
        client_width: 1000,
        client_height: 500,
    })
}
