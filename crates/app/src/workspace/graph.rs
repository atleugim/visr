//! A folder's agents, or a single session's, drawn as a graph in place of the panes.

use app_state::graph::{self, Graph, Toward, activity, node_label};
use app_state::indicator;
use gpui::{PinchEvent, TextRun, size};
use ui::button::{IconButtonStyle, icon_button_with_style};
use ui::icons::{ICON_ADD, ICON_GRAPH, ICON_REMOVE};
use ui::node_card::{
  NODE_CHROME, NODE_HEIGHT, NODE_NAME_SIZE, NODE_NAME_WEIGHT, NodeCard, node_card,
};
use ui::status::StatusMark;
use ui::tokens::{PANE_BORDER_WIDTH, PANE_RADIUS};
use ui::tooltip::tooltip;

use super::panes::header_left;
use super::*;
use crate::agents::{Agent, model_logo};
use camera::{Camera, ZOOM_STEP};

mod camera;
mod cards;

/// The narrowest a card is.
const NODE_WIDTH: f32 = 208.0;
const COLUMN_GAP: f32 = 24.0;
const ROW_GAP: f32 = 56.0;
/// How far the pointer may travel on a card and still count as a click, not a move.
const CLICK_SLOP: f32 = 4.0;
/// The widest a card grows by itself to show a long name. Past it the name is cut.
const FITTED_WIDTH_MAX: f32 = 2.0 * NODE_WIDTH;
/// How narrow and how wide a card can be dragged.
const NODE_WIDTH_RANGE: (f32, f32) = (NODE_WIDTH, 3.0 * NODE_WIDTH);
/// How much a scroll of one pixel with the zoom modifier held changes the size.
const SCROLL_ZOOM: f32 = 0.005;
/// Room for the size in the header, so the buttons beside it stay put.
const ZOOM_LABEL_WIDTH: f32 = 40.0;

/// The graph drawn in place of the panes: whose sessions, what it shows, and its fade.
pub(super) struct GraphView {
  /// Whose sessions are shown and their graph; `None` when it was opened with no terminal open.
  shown: Option<(Scope, Graph)>,
  /// The node the keyboard acts on.
  selected: Option<String>,
  /// Still drawn while it fades out after closing.
  pub(super) open: bool,
  /// 0 shows the panes, 1 the graph.
  pub(super) fade: Tween,
  /// How wide cards are drawn unless the person resized them: wide enough for the longest name.
  card_width: f32,
  /// Which model labels the automatic width was fitted to.
  model_revision: u64,
  camera: Camera,
  /// Whether the camera follows the graph as it grows, until the person moves it.
  follows: bool,
  drag: Option<GraphDrag>,
}

/// A press on the graph that the pointer is carrying.
enum GraphDrag {
  /// The canvas moves with the pointer, from where it last was.
  Pan { last: Point<Pixels> },
  /// A card follows the pointer once it leaves the click slop; released inside it, the press
  /// was a click that opens the session.
  Card {
    address: String,
    start: Point<Pixels>,
    origin: Point<Pixels>,
    moved: bool,
  },
  /// A card's right edge follows the pointer: where the pointer went down and the width then.
  Resize {
    address: String,
    start_x: Pixels,
    start_width: f32,
  },
}

/// What a shortcut does while the graph covers the panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GraphEffect {
  /// It would act on a pane the person can't see, so it only closes the graph.
  CloseGraphOnly,
  /// Its result shows in the panes, so the graph closes and it runs.
  CloseGraphFirst,
  /// It has nothing to act on.
  Ignored,
  /// It doesn't touch the panes, so it runs as usual.
  Unaffected,
}

/// How `action` behaves while the graph covers the panes.
pub(super) fn graph_effect(action: Action) -> GraphEffect {
  match action {
    Action::ClosePane | Action::CloseTab => GraphEffect::CloseGraphOnly,
    Action::NewTab
    | Action::SplitRight
    | Action::SplitDown
    | Action::ZoomPane
    | Action::FocusNext
    | Action::FocusPrev
    | Action::SelectTab(_)
    | Action::MoveTabUp
    | Action::MoveTabDown
    | Action::IncreaseFontSize
    | Action::DecreaseFontSize
    | Action::ResetFontSize => GraphEffect::CloseGraphFirst,
    Action::Copy | Action::Paste => GraphEffect::Ignored,
    Action::MoveToNewFolder
    | Action::NewFolder
    | Action::ToggleFolder
    | Action::RemoveFromFolder
    | Action::ToggleSidebar
    | Action::ToggleGraph
    // It closes the graph itself, and only when there is a session to open.
    | Action::OpenNotification
    | Action::OpenSettings
    | Action::ReloadTheme
    | Action::Quit => GraphEffect::Unaffected,
  }
}

impl Workspace {
  /// Whether the graph is open, not just still fading out.
  pub(super) fn graph_open(&self) -> bool {
    self.graph.as_ref().is_some_and(|view| view.open)
  }

  /// Opens the graph of the active tab's folder, or of its session outside folders, or closes the open one. The caller runs `changed`.
  pub(super) fn toggle_graph(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    if self.graph_open() {
      self.close_graph();
    } else {
      let scope = match self.active_folder() {
        Some(folder) => Some(Scope::Folder(folder)),
        None => self.active_row().map(Scope::Row),
      };
      self.open_graph(scope, window, cx);
    }
  }

  /// Opens the graph of `scope`, or switches to it. A row in a folder opens its folder's graph,
  /// with the row selected.
  pub(super) fn open_graph(
    &mut self,
    scope: Option<Scope>,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    let now = Instant::now();
    let fade = match &self.graph {
      Some(view) if view.open => view.fade,
      Some(view) => view.fade.retarget(1.0, now, motion::duration()),
      None => Tween::new(0.0, 1.0, now, motion::duration()),
    };
    let items = self.sidebar_items();
    let (scope, row) = match scope {
      Some(Scope::Row(row)) => match folder_of(&items, &row) {
        Some(folder) => (Some(Scope::Folder(folder)), Some(row)),
        None => (Some(Scope::Row(row)), None),
      },
      scope => (scope, None),
    };
    let shown = scope.and_then(|scope| {
      let graph = graph::graph(&items, &scope, &self.terminals, runs_agent)?;
      Some((scope, graph))
    });
    let wanted = row.as_deref().into_iter().chain(self.layout.focused());
    let selected = shown.as_ref().and_then(|(_, graph)| graph.pick(wanted));
    let card_width = shown.as_ref().map_or(NODE_WIDTH, |(_, graph)| {
      self.fitted_card_width(graph, &items, window, cx)
    });
    self.graph = Some(GraphView {
      shown,
      selected,
      card_width,
      model_revision: self.model_revision,
      open: true,
      fade,
      camera: Camera::default(),
      follows: true,
      drag: None,
    });
    self.fit_graph();
    window.focus(&self.focus_handle, cx);
    cx.notify();
  }

  /// Follows the setting that turns the graph on or off: an open graph closes with it, and the
  /// subagents move between the sidebar and the graph.
  pub(super) fn graph_view_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    self.look_at_models(cx);
    if !self.config.graph_view {
      self.close_graph();
    }
    self.changed(window, cx);
  }

  /// Starts the fade out. The caller runs `changed`, which puts focus back on the pane.
  pub(super) fn close_graph(&mut self) {
    let Some(view) = self.graph.as_mut().filter(|view| view.open) else {
      return;
    };
    view.open = false;
    view.drag = None;
    view.fade = view.fade.retarget(0.0, Instant::now(), motion::duration());
  }

  /// Recomputes the open graph. A folder or a session that is gone closes it.
  pub(super) fn refresh_graph(&mut self, window: &Window, cx: &App) {
    let Some(scope) = self
      .graph
      .as_ref()
      .filter(|view| view.open)
      .and_then(|view| view.shown.as_ref())
      .map(|(scope, _)| scope.clone())
    else {
      return;
    };
    let items = self.sidebar_items();
    let Some(fresh) = graph::graph(&items, &scope, &self.terminals, runs_agent) else {
      self.close_graph();
      return;
    };
    let card_width = self.fitted_card_width(&fresh, &items, window, cx);
    let Some(view) = self.graph.as_mut() else {
      return;
    };
    let Some((_, graph)) = &mut view.shown else {
      return;
    };
    view.card_width = card_width;
    view.model_revision = self.model_revision;
    let wanted = view
      .selected
      .as_deref()
      .into_iter()
      .chain(self.layout.focused());
    view.selected = fresh.pick(wanted);
    *graph = fresh;
    if view.follows {
      self.fit_graph();
    }
  }

  /// Measure changed model labels with the window's text system, without redoing graph topology.
  fn refresh_graph_card_width(&mut self, items: &[SidebarItem], window: &Window, cx: &App) {
    let Some(view) = self
      .graph
      .as_ref()
      .filter(|view| view.open && view.model_revision != self.model_revision)
    else {
      return;
    };
    let width = view.shown.as_ref().map_or(NODE_WIDTH, |(_, graph)| {
      self.fitted_card_width(graph, items, window, cx)
    });
    if let Some(view) = self.graph.as_mut() {
      let refit = view.follows && view.card_width != width;
      view.model_revision = self.model_revision;
      view.card_width = width;
      if refit {
        self.fit_graph();
      }
    }
  }

  /// Where the graph is drawn on screen: the panes' area without the header.
  fn graph_area(&self) -> Option<Bounds<Pixels>> {
    let area = (*self.panes_area.borrow())?;
    let header = px(PANE_HEADER_HEIGHT);
    Some(Bounds::new(
      point(area.origin.x, area.origin.y + header),
      size(area.size.width, area.size.height - header),
    ))
  }

  /// Where a card is from the graph's middle, at full size.
  fn card_bounds(&self, graph: &Graph, address: &str) -> Option<Bounds<Pixels>> {
    let fitted = self.graph.as_ref()?.card_width;
    let at = card_origin(
      graph,
      address,
      fitted,
      self.graph_moved.get(address).copied(),
    )?;
    let card = size(px(self.card_width(address)), px(NODE_HEIGHT));
    Some(Bounds::new(at, card))
  }

  /// Moves the camera to show every card.
  fn fit_graph(&mut self) {
    let content = self
      .graph
      .as_ref()
      .and_then(|view| view.shown.as_ref())
      .and_then(|(_, graph)| {
        graph
          .nodes()
          .filter_map(|address| self.card_bounds(graph, address))
          .reduce(|all, card| all.union(&card))
      });
    let (Some(content), Some(area)) = (content, self.graph_area()) else {
      return;
    };
    if let Some(view) = self.graph.as_mut() {
      view.camera = Camera::fitted(content, area.size);
      view.follows = true;
    }
  }

  /// Draws the graph `factor` times as big around `at` in the window, or around the middle.
  fn zoom_graph(&mut self, factor: f32, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
    let middle = self.graph_area().map(|area| area.center());
    let anchor = at
      .zip(middle)
      .map_or_else(Point::default, |(at, middle)| at - middle);
    if let Some(view) = self.graph.as_mut() {
      view.camera = view.camera.zoomed(factor, anchor);
      view.follows = false;
      cx.notify();
    }
  }

  /// Shows `address` in its pane and closes the graph. Does nothing while the graph fades out,
  /// or for an ended session, which would take the focused pane's place and then leave the tab.
  pub(super) fn open_from_graph(
    &mut self,
    address: &str,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    if self.graph_open() {
      self.open_session(address, window, cx);
    }
  }

  /// Shows `address` in its pane, out from behind the graph or a zoomed pane. Does nothing when it
  /// ended.
  pub(super) fn open_session(
    &mut self,
    address: &str,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    let live = self
      .terminals
      .get(address)
      .is_some_and(|terminal| terminal.state == TerminalState::Live);
    if !live {
      return;
    }
    let is_open = self.layout.shown().contains(&address);
    if is_open || self.terminals.owner(address).is_none() {
      self.layout.show(address);
    } else {
      // Never in place of a pane: the subagent goes away when it ends or is left.
      self.layout.new_tab(address);
    }
    if self.zoomed().is_some_and(|zoom| zoom.address != address) {
      self.zoom = None;
    }
    self.close_graph();
    self.changed(window, cx);
  }

  /// The graph's own keys: Esc closes it, the arrows move the selection, Enter opens the selected
  /// session, + and - zoom, and 0 fits the graph. Says whether `key` was one of them.
  pub(super) fn graph_key(
    &mut self,
    key: &str,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) -> bool {
    let toward = match key {
      "escape" => {
        self.close_graph();
        self.changed(window, cx);
        return true;
      }
      "enter" => {
        let selected = self.graph.as_ref().and_then(|view| view.selected.clone());
        if let Some(selected) = selected {
          self.open_from_graph(&selected, window, cx);
        }
        return true;
      }
      // The key that types + is = on many keyboards.
      "+" | "=" => {
        self.zoom_graph(ZOOM_STEP, None, cx);
        return true;
      }
      "-" => {
        self.zoom_graph(1.0 / ZOOM_STEP, None, cx);
        return true;
      }
      "0" => {
        self.fit_graph();
        cx.notify();
        return true;
      }
      "up" => Toward::Up,
      "down" => Toward::Down,
      "left" => Toward::Left,
      "right" => Toward::Right,
      _ => return false,
    };
    let step = self.graph.as_ref().and_then(|view| {
      let (_, graph) = view.shown.as_ref()?;
      let next = graph.step(view.selected.as_deref()?, toward)?;
      Some((next.to_string(), self.card_bounds(graph, next)?))
    });
    let area = self.graph_area();
    if let (Some((next, card)), Some(view)) = (step, self.graph.as_mut()) {
      view.selected = Some(next);
      if let Some(area) = area {
        view.camera = view.camera.revealing(card, area.size);
      }
      cx.notify();
    }
    true
  }

  /// A press on a card selects it and starts what may be a click or a move.
  fn press_card(&mut self, address: &str, at: Point<Pixels>, origin: Point<Pixels>) {
    let Some(view) = self.graph.as_mut() else {
      return;
    };
    view.selected = Some(address.to_string());
    view.drag = Some(GraphDrag::Card {
      address: address.to_string(),
      start: at,
      origin,
      moved: false,
    });
  }

  /// How wide `address`'s card is drawn: as the person left it, or as wide as the graph's
  /// longest name needs.
  fn card_width(&self, address: &str) -> f32 {
    let fitted = self
      .graph
      .as_ref()
      .map_or(NODE_WIDTH, |view| view.card_width);
    self.graph_widths.get(address).copied().unwrap_or(fitted)
  }

  /// What `node`'s card is called: its folder's name, or its session's.
  fn card_name(&self, graph: &Graph, items: &[SidebarItem], node: &str) -> String {
    match graph.folder_at(node).and_then(|id| self.layout.folder(id)) {
      Some(folder) => folder.name.clone(),
      None => node_label(&self.layout, &self.terminals, items, node),
    }
  }

  /// The card width that shows every name and model in `graph` in full, between the narrowest card
  /// and `FITTED_WIDTH_MAX`.
  fn fitted_card_width(
    &self,
    graph: &Graph,
    items: &[SidebarItem],
    window: &Window,
    cx: &App,
  ) -> f32 {
    let style = window.text_style();
    // The window's root sets the interface font, which isn't in the style outside a frame.
    let family = crate::ui_font_family(window, cx);
    let text_width = |text: String, size: f32, weight| {
      let mut run: TextRun = style.to_run(text.len());
      run.font.family = family.clone();
      run.font.weight = weight;
      let line = window
        .text_system()
        .shape_line(text.into(), px(size), &[run], None);
      f32::from(line.width)
    };
    let widest = graph
      .nodes()
      .map(|address| {
        let name = self.card_name(graph, items, address);
        let name = text_width(name, NODE_NAME_SIZE, NODE_NAME_WEIGHT);
        self.agent_model(address).map_or(name, |model| {
          name.max(text_width(model.to_owned(), TEXT_XS, style.font_weight))
        })
      })
      .fold(0.0, f32::max);
    // Rounded up, or a width between two pixels cuts the last letter.
    (widest.ceil() + NODE_CHROME).clamp(NODE_WIDTH, FITTED_WIDTH_MAX)
  }

  /// A press on a card's right edge starts resizing it; a double click gives back its width.
  fn press_card_edge(&mut self, address: &str, event: &MouseDownEvent) {
    if event.click_count == 2 {
      self.graph_widths.remove(address);
      return;
    }
    let start_width = self.card_width(address);
    let Some(view) = self.graph.as_mut() else {
      return;
    };
    view.follows = false;
    view.drag = Some(GraphDrag::Resize {
      address: address.to_string(),
      start_x: event.position.x,
      start_width,
    });
  }

  fn graph_drag_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
    let Some(view) = self.graph.as_mut() else {
      return;
    };
    if event.pressed_button != Some(MouseButton::Left) {
      // Released outside the graph, where its mouse up never came.
      if view.drag.take().is_some() {
        cx.notify();
      }
      return;
    }
    let zoom = view.camera.zoom;
    match &mut view.drag {
      None => return,
      Some(GraphDrag::Pan { last }) => {
        view.camera.pan += event.position - *last;
        view.follows = false;
        *last = event.position;
      }
      Some(GraphDrag::Card {
        address,
        start,
        origin,
        moved,
      }) => {
        let travel = event.position - *start;
        if !*moved && f32::from(travel.x.abs().max(travel.y.abs())) < CLICK_SLOP {
          return;
        }
        *moved = true;
        // The person arranges the graph now, so it stays where they see it.
        view.follows = false;
        let travel = point(travel.x / zoom, travel.y / zoom);
        self.graph_moved.insert(address.clone(), *origin + travel);
      }
      Some(GraphDrag::Resize {
        address,
        start_x,
        start_width,
      }) => {
        let raw = *start_width + f32::from(event.position.x - *start_x) / zoom;
        let width = raw.clamp(NODE_WIDTH_RANGE.0, NODE_WIDTH_RANGE.1);
        self.graph_widths.insert(address.clone(), width);
      }
    }
    cx.notify();
  }

  fn graph_drag_end(&mut self, _: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
    let Some(drag) = self.graph.as_mut().and_then(|view| view.drag.take()) else {
      return;
    };
    if let GraphDrag::Card {
      address,
      moved: false,
      ..
    } = drag
    {
      self.open_from_graph(&address, window, cx);
    }
    cx.notify();
  }

  pub(super) fn render_graph(
    &mut self,
    items: &[SidebarItem],
    now: Instant,
    window: &Window,
    cx: &mut Context<Self>,
  ) -> Option<AnyElement> {
    self.refresh_graph_card_width(items, window, cx);
    let view = self.graph.as_ref()?;
    let colors = Colors::active(cx);
    let open = view.open;
    let title = match view.shown.as_ref().map(|(scope, _)| scope) {
      Some(Scope::Folder(id)) => self.layout.folder(*id).map(|folder| folder.name.clone()),
      Some(Scope::Row(row)) => {
        find_row(items, row).map(|entry| entry_label(&self.layout, &self.terminals, entry))
      }
      None => None,
    };
    let title = title.unwrap_or_else(|| "Graph".to_string());
    let button_style = IconButtonStyle::Titlebar { interactive: open };
    let close = icon_button_with_style("close-graph", button_style, colors)
      .child(icon(ICON_CLOSE, colors.text_muted, IconSize::Small))
      .when(open, |button| {
        button
          .tooltip(tooltip("Close graph", self.shortcut(Action::ToggleGraph)))
          .on_click(cx.listener(|workspace, _, window, cx| {
            cx.stop_propagation();
            workspace.close_graph();
            workspace.changed(window, cx);
          }))
      });
    let zoom_button = |id: &'static str, icon_path, hint, key: &str, factor: Option<f32>| {
      icon_button_with_style(id, button_style, colors)
        .child(icon(icon_path, colors.text_muted, IconSize::Small))
        .when(open, |button| {
          button
            .tooltip(tooltip(hint, Some(vec![key.to_string()])))
            .on_click(cx.listener(move |workspace, _, _, cx| {
              if let Some(factor) = factor {
                workspace.zoom_graph(factor, None, cx);
              } else {
                workspace.fit_graph();
                cx.notify();
              }
            }))
        })
    };
    let zoom_controls = view.shown.is_some().then(|| {
      div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1()
        .child(zoom_button(
          "graph-zoom-out",
          ICON_REMOVE,
          "Zoom out",
          "-",
          Some(1.0 / ZOOM_STEP),
        ))
        .child(
          caption(format!("{:.0}%", view.camera.zoom * 100.0), colors)
            .w(px(ZOOM_LABEL_WIDTH))
            .text_center(),
        )
        .child(zoom_button(
          "graph-zoom-in",
          ICON_ADD,
          "Zoom in",
          "+",
          Some(ZOOM_STEP),
        ))
        .child(zoom_button(
          "graph-fit",
          ICON_EXPAND,
          "Fit to window",
          "0",
          None,
        ))
    });
    // With the sidebar hidden, the header sits under the traffic lights and the sidebar toggle,
    // as the top left pane's does.
    let hidden = 1.0 - self.sidebar.value(now);
    let header = div()
      .h(px(PANE_HEADER_HEIGHT))
      .flex_none()
      .flex()
      .items_center()
      .gap_2()
      .pl(px(header_left(true, hidden)))
      .pr_1()
      .text_size(px(TEXT_SM))
      .when(open, |header| {
        header.on_mouse_down(MouseButton::Left, on_titlebar_mouse_down)
      })
      .child(div().flex_1().min_w_0().truncate().child(title))
      .children(zoom_controls)
      .child(close);
    let body = match &view.shown {
      None => graph_message("Open a terminal to see its graph.", colors),
      Some((_, graph)) if graph.nodes().next().is_none() => graph_message(
        "No agents are running here. Start one to see it in the graph.",
        colors,
      ),
      Some((_, graph)) => div()
        .flex_1()
        .min_h_0()
        .flex()
        .overflow_hidden()
        .when(open, |body| {
          body
            .cursor_grab()
            .on_mouse_down(
              MouseButton::Left,
              cx.listener(|workspace, event: &MouseDownEvent, _, _| {
                if let Some(view) = workspace.graph.as_mut() {
                  view.drag = Some(GraphDrag::Pan {
                    last: event.position,
                  });
                }
              }),
            )
            .on_scroll(cx.listener(|workspace, event: &ScrollEvent, window, cx| {
              let delta = event.delta.pixel_delta(window.line_height());
              if event.modifiers.secondary(cx) {
                let factor = (f32::from(delta.y) * SCROLL_ZOOM).exp();
                workspace.zoom_graph(factor, Some(event.position), cx);
              } else if let Some(view) = workspace.graph.as_mut() {
                view.camera.pan += delta;
                view.follows = false;
                cx.notify();
              }
            }))
            .on_pinch(cx.listener(|workspace, event: &PinchEvent, _, cx| {
              workspace.zoom_graph(1.0 + event.delta, Some(event.position), cx);
            }))
        })
        .relative()
        .child(self.graph_canvas(graph, items, view.camera, cx))
        .into_any_element(),
    };
    let overlay = div()
      .absolute()
      .top_0()
      .left_0()
      .size_full()
      .flex()
      .flex_col()
      .rounded(px(PANE_RADIUS))
      .border(px(PANE_BORDER_WIDTH))
      .border_color(colors.border)
      .bg(colors.surface)
      .text_color(colors.text)
      .opacity(view.fade.value(now))
      // Fading out, it lets clicks through to the panes coming back. It blocks the mouse from
      // the window's own drag handlers, so it carries the graph's drags itself.
      .when(open, |overlay| {
        overlay
          .occlude()
          .on_mouse_move(cx.listener(Self::graph_drag_move))
          .on_mouse_up(MouseButton::Left, cx.listener(Self::graph_drag_end))
      })
      .child(header)
      .child(body);
    Some(overlay.into_any_element())
  }

  /// Whether the open graph is the one of `scope`.
  pub(super) fn shows_graph_of(&self, scope: &Scope) -> bool {
    self
      .graph
      .as_ref()
      .is_some_and(|view| view.open && view.shown.as_ref().is_some_and(|(shown, _)| shown == scope))
  }

  /// The button of a sidebar line that shows or hides its graph.
  pub(super) fn graph_button(&self, scope: Scope, cx: &mut Context<Self>) -> AnyElement {
    let colors = Colors::active(cx);
    let shown = self.shows_graph_of(&scope);
    let label = if shown { "Hide graph" } else { "Show graph" };
    let id = match &scope {
      Scope::Folder(folder) => format!("graph-{folder}"),
      Scope::Row(row) => format!("graph-row-{row}"),
    };
    icon_button_with_style(
      SharedString::from(id),
      IconButtonStyle::Sidebar { selected: shown },
      colors,
    )
    .when(!shown, |button| {
      button
        .opacity(0.0)
        .group_hover("row", |button| button.opacity(1.0))
    })
    .tooltip(tooltip(label, self.shortcut(Action::ToggleGraph)))
    .on_click(cx.listener(move |workspace, _, window, cx| {
      cx.stop_propagation();
      if shown {
        workspace.close_graph();
        workspace.changed(window, cx);
      } else {
        workspace.open_graph(Some(scope.clone()), window, cx);
      }
    }))
    .child(small_icon(ICON_GRAPH, colors.text_muted, IconSize::Small))
    .into_any_element()
  }
}

/// Whether a coding agent, or a program that reports its status like one, runs in `terminal`.
pub(super) fn runs_agent(terminal: &Terminal) -> bool {
  terminal.state == TerminalState::Live
    && (terminal.status.is_some() || Agent::of(terminal).is_some())
}

/// A line of text in the middle of the graph's body, for when there is no graph to draw.
fn graph_message(message: &'static str, colors: Colors) -> AnyElement {
  div()
    .flex_1()
    .flex()
    .items_center()
    .justify_center()
    .text_color(colors.text_muted)
    .child(message)
    .into_any_element()
}

/// How far `count` things of `size` reach with `gap` between them.
fn span(count: usize, size: f32, gap: f32) -> f32 {
  let count = count as f32;
  (count * size + (count - 1.0) * gap).max(0.0)
}

/// The card's top left corner from the graph's middle. A saved origin does not depend on the
/// current automatic layout.
fn card_origin(
  graph: &Graph,
  address: &str,
  width: f32,
  saved: Option<Point<Pixels>>,
) -> Option<Point<Pixels>> {
  saved.or_else(|| {
    let spot = graph.spot(address)?;
    let x = spot.offset * (width + COLUMN_GAP) - width / 2.0;
    let y = spot.row as f32 * (NODE_HEIGHT + ROW_GAP)
      - span(graph.rows.len(), NODE_HEIGHT, ROW_GAP) / 2.0;
    Some(point(px(x), px(y)))
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn close_actions_only_close_the_graph() {
    for action in [Action::ClosePane, Action::CloseTab] {
      assert_eq!(
        graph_effect(action),
        GraphEffect::CloseGraphOnly,
        "{action:?}"
      );
    }
  }

  #[test]
  fn pane_actions_close_the_graph_first() {
    let first = [
      Action::NewTab,
      Action::SplitRight,
      Action::SplitDown,
      Action::ZoomPane,
      Action::FocusNext,
      Action::FocusPrev,
      Action::SelectTab(0),
      Action::MoveTabUp,
      Action::MoveTabDown,
      Action::IncreaseFontSize,
      Action::DecreaseFontSize,
      Action::ResetFontSize,
    ];
    for action in first {
      assert_eq!(
        graph_effect(action),
        GraphEffect::CloseGraphFirst,
        "{action:?}"
      );
    }
    for action in [Action::Copy, Action::Paste] {
      assert_eq!(graph_effect(action), GraphEffect::Ignored, "{action:?}");
    }
    let unaffected = [
      Action::ToggleSidebar,
      Action::NewFolder,
      Action::ReloadTheme,
      Action::ToggleGraph,
      Action::OpenNotification,
    ];
    for action in unaffected {
      assert_eq!(graph_effect(action), GraphEffect::Unaffected, "{action:?}");
    }
  }

  #[test]
  fn nodes_never_overlap_and_fit_the_graph() {
    let names = |names: &[&str]| {
      names
        .iter()
        .map(|name| name.to_string())
        .collect::<Vec<_>>()
    };
    let graph = Graph {
      folder: None,
      rows: vec![names(&["a"]), names(&["b", "c", "d", "e", "f"])],
      lines: Vec::new(),
    };
    let size = size(
      px(span(5, NODE_WIDTH, COLUMN_GAP)),
      px(span(2, NODE_HEIGHT, ROW_GAP)),
    );
    let origin = |address: &str| {
      card_origin(&graph, address, NODE_WIDTH, None).expect("every name is a node") + size.center()
    };
    for row in &graph.rows {
      for (i, a) in row.iter().enumerate() {
        for b in &row[i + 1..] {
          let gap = (origin(a).x - origin(b).x).abs();
          assert!(gap >= px(NODE_WIDTH + COLUMN_GAP), "{a} and {b} overlap");
        }
      }
    }
    for node in graph.nodes() {
      let at = origin(node);
      assert!(at.x >= px(0.0) && at.y >= px(0.0), "{node} starts outside");
      assert!(
        at.x + px(NODE_WIDTH) <= size.width,
        "{node} is past the right edge"
      );
      assert!(
        at.y + px(NODE_HEIGHT) <= size.height,
        "{node} is past the bottom"
      );
    }
    assert!(origin("b").y >= origin("a").y + px(NODE_HEIGHT + ROW_GAP));
  }

  #[test]
  fn saved_card_origins_do_not_shift_when_the_graph_grows() {
    let mut graph = Graph {
      folder: None,
      rows: vec![vec!["a".into(), "b".into()]],
      lines: Vec::new(),
    };
    let moved =
      card_origin(&graph, "a", NODE_WIDTH, None).expect("a is a node") + point(px(40.0), px(20.0));
    graph.rows[0].push("c".into());
    graph.rows.push(vec!["d".into()]);
    assert_eq!(
      card_origin(&graph, "a", FITTED_WIDTH_MAX, Some(moved)),
      Some(moved)
    );
  }
}
