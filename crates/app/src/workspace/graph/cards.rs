//! Drawing the graph: the lines and the cards, as the camera sees them.

use super::*;

/// How thick the lines between cards are.
const LINE_WIDTH: f32 = 1.5;
/// The strip on a card's right edge that takes the pointer to resize it.
const RESIZE_STRIP: f32 = 8.0;

impl Workspace {
  /// The lines and the cards over them, placed from the middle of the area as `camera` sees them.
  pub(super) fn graph_canvas(
    &self,
    graph: &Graph,
    items: &[SidebarItem],
    camera: Camera,
    cx: &mut Context<Self>,
  ) -> AnyElement {
    let colors = Colors::active(cx);
    let Camera { zoom, pan } = camera;
    let on_screen = |at: Point<Pixels>| point(at.x * zoom + pan.x, at.y * zoom + pan.y);
    let lines: Vec<(Point<Pixels>, Point<Pixels>, Hsla)> = graph
      .lines
      .iter()
      .filter_map(|line| {
        let from = self.card_bounds(graph, &line.from)?;
        let to = self.card_bounds(graph, &line.to)?;
        let color = match self.status_mark(&line.to) {
          Some(mark @ (StatusMark::Working | StatusMark::NeedsYou)) => mark.color(colors),
          _ => colors.border_input,
        };
        Some((
          on_screen(from.bottom_center()),
          on_screen(point(to.center().x, to.top())),
          color,
        ))
      })
      .collect();
    let lines = canvas(
      |_, _, _| {},
      move |bounds, _, window, _| {
        let middle = bounds.center();
        for (from, to, color) in lines {
          let (from, to) = (middle + from, middle + to);
          let bend = (from.y + to.y) / 2.0;
          let mut path = gpui::PathBuilder::stroke(px(LINE_WIDTH * zoom.max(0.5)));
          path.move_to(from);
          path.cubic_bezier_to(to, point(from.x, bend), point(to.x, bend));
          if let Ok(path) = path.build() {
            window.paint_path(path, color);
          }
        }
      },
    )
    .absolute()
    .inset_0()
    .size_full();
    let cards: Vec<AnyElement> = graph
      .nodes()
      .filter_map(|address| {
        let bounds = self.card_bounds(graph, address)?;
        let at = on_screen(bounds.origin);
        let card = self.graph_card(graph, address, bounds.origin, items, zoom, cx);
        Some(card.absolute().left(at.x).top(at.y).into_any_element())
      })
      .collect();
    div()
      .absolute()
      .inset_0()
      .child(lines)
      // A point in the area's middle, which the cards are placed from.
      .child(
        div()
          .absolute()
          .left(relative(0.5))
          .top(relative(0.5))
          .children(cards),
      )
      .into_any_element()
  }

  /// What `address`'s status icon says. `None` for a plain shell, which has no status.
  fn status_mark(&self, address: &str) -> Option<StatusMark> {
    let terminal = self.terminals.get(address)?;
    match indicator(terminal) {
      Indicator::Working => Some(StatusMark::Working),
      Indicator::NeedsYou => Some(StatusMark::NeedsYou),
      Indicator::Done => Some(StatusMark::Done),
      Indicator::Finished => Some(StatusMark::Ended),
      Indicator::Quiet => runs_agent(terminal).then_some(StatusMark::Idle),
    }
  }

  /// A session's card or the folder's, with its clicks and drags. `origin` is where it is in the
  /// graph's own coordinates.
  fn graph_card(
    &self,
    graph: &Graph,
    address: &str,
    origin: Point<Pixels>,
    items: &[SidebarItem],
    zoom: f32,
    cx: &mut Context<Self>,
  ) -> gpui::Stateful<gpui::Div> {
    let colors = Colors::active(cx);
    let terminal = self.terminals.get(address);
    let model = self.agent_model(address);
    let logo = if graph.folder_at(address).is_some() {
      ICON_FOLDER
    } else {
      model
        .and_then(model_logo)
        .or_else(|| terminal.and_then(Agent::of).map(Agent::logo))
        .map_or(ICON_TERMINAL, |logo| logo.path())
    };
    let status = self.status_mark(address);
    let details: Vec<&str> = model
      .into_iter()
      .chain(terminal.and_then(activity))
      .collect();
    let open = self.graph_open();
    let dragging = self.graph.as_ref().is_some_and(|view| view.drag.is_some());
    let selected = self
      .graph
      .as_ref()
      .and_then(|view| view.selected.as_deref());
    let card = NodeCard {
      logo,
      name: self.card_name(graph, items, address).into(),
      details: (!details.is_empty()).then(|| details.join(" · ").into()),
      status,
      selected: selected == Some(address),
      interactive: open,
      opens: terminal.is_some_and(|terminal| terminal.state == TerminalState::Live),
      zoom,
    };
    node_card(
      SharedString::from(format!("graph-node-{address}")),
      card,
      self.card_width(address),
      colors,
    )
    .when(open, |card| {
      let owned = address.to_string();
      let edge_owner = owned.clone();
      let resizing = self.graph.as_ref().is_some_and(|view| {
        matches!(&view.drag, Some(GraphDrag::Resize { address: held, .. }) if held == address)
      });
      // Its line shows on hover, as the sidebar's edge does.
      let resize = div()
        .id(SharedString::from(format!("graph-node-edge-{address}")))
        .group("graph-node-edge")
        .absolute()
        .top_0()
        .right(px(-RESIZE_STRIP / 2.0))
        .h_full()
        .w(px(RESIZE_STRIP))
        .flex()
        .justify_center()
        .cursor_col_resize()
        .on_mouse_down(
          MouseButton::Left,
          cx.listener(move |workspace, event: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            workspace.press_card_edge(&edge_owner, event);
            cx.notify();
          }),
        )
        .child(resize_line(
          "graph-node-edge",
          gpui::Axis::Horizontal,
          resizing.then_some(colors.border_focused),
          colors,
        ));
      // The status in words, and the details in full: GPUI can't tell whether the line was cut.
      let hint: Vec<&str> = status
        .map(StatusMark::label)
        .into_iter()
        .chain(details.iter().copied())
        .collect();
      card
        // Every card moves; a live one also opens on a press that doesn't move it.
        .on_mouse_down(
          MouseButton::Left,
          cx.listener(move |workspace, event: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            workspace.press_card(&owned, event.position, origin);
            cx.notify();
          }),
        )
        // A tooltip stays where it first showed, so a drag would leave it behind.
        .when(!hint.is_empty() && !dragging, |card| {
          card.tooltip(tooltip(hint.join(" · ")))
        })
        .child(resize)
    })
  }
}
