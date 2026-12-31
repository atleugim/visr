//! Dragging the sidebar's and the right panel's edge to change their width, with a pull toward
//! the default one.

use super::*;

/// How close to the default a drag lands on it.
const SNAP: f32 = 12.0;
const SIDEBAR_RANGE: (f32, f32) = (160.0, 480.0);
const PANEL_RANGE: (f32, f32) = (200.0, 640.0);
/// The panes always keep this much of the window.
const MIN_MAIN: f32 = 320.0;

/// The width of the strip over an edge that takes the pointer.
pub(super) const EDGE_STRIP: f32 = 6.0;

/// A draggable edge between the main area and a side column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Edge {
  Sidebar,
  Panel,
}

/// An edge being dragged: where the pointer was, and how wide it was, when the drag began.
pub(super) struct EdgeDrag {
  edge: Edge,
  start_x: Pixels,
  start_width: f32,
}

impl EdgeDrag {
  /// The width the edge takes with the pointer at `x`, beside `other_side` in a window
  /// `viewport` wide.
  fn width_at(&self, x: Pixels, viewport: f32, other_side: f32) -> f32 {
    let delta = f32::from(x - self.start_x);
    // The panel's edge is its left one: dragging left makes it wider.
    let raw = match self.edge {
      Edge::Sidebar => self.start_width + delta,
      Edge::Panel => self.start_width - delta,
    };
    let (default, range) = Workspace::edge_default_and_range(self.edge);
    let most = widest(range, viewport, other_side);
    snapped(raw, default, (range.0, most))
  }
}

/// The width a drag asks for, kept within `range` and pulled onto `default` when near it and
/// inside it.
fn snapped(raw: f32, default: f32, range: (f32, f32)) -> f32 {
  let width = raw.clamp(range.0, range.1);
  if (range.0..=range.1).contains(&default) && (width - default).abs() <= SNAP {
    default
  } else {
    width
  }
}

/// The widths to draw: as wide as asked, narrower when the window has no room for them and the
/// panes' minimum. The panel gives way first.
pub(super) fn fit_widths(
  viewport: f32,
  (sidebar, sidebar_open): (f32, bool),
  (panel, panel_open): (f32, bool),
) -> (f32, f32) {
  let room = (viewport - MIN_MAIN).max(0.0);
  let beside_panel = if sidebar_open { sidebar } else { 0.0 };
  let panel = if panel_open {
    panel.min((room - beside_panel).max(PANEL_RANGE.0))
  } else {
    panel
  };
  let beside_sidebar = if panel_open { panel } else { 0.0 };
  let sidebar = if sidebar_open {
    sidebar.min((room - beside_sidebar).max(SIDEBAR_RANGE.0))
  } else {
    sidebar
  };
  (sidebar, panel)
}

/// The widest an edge may go: its range's end, less what the window cannot spare.
fn widest(range: (f32, f32), viewport: f32, other_side: f32) -> f32 {
  range.1.min(viewport - MIN_MAIN - other_side).max(range.0)
}

impl Workspace {
  /// How wide an edge is drawn now.
  fn edge_width(&self, edge: Edge) -> f32 {
    match edge {
      Edge::Sidebar => self.sidebar_drawn,
      Edge::Panel => self.panel_drawn,
    }
  }

  fn edge_default_and_range(edge: Edge) -> (f32, (f32, f32)) {
    match edge {
      Edge::Sidebar => (SIDEBAR_WIDTH, SIDEBAR_RANGE),
      Edge::Panel => (PANEL_WIDTH, PANEL_RANGE),
    }
  }

  fn set_edge_width(&mut self, edge: Edge, width: f32) {
    match edge {
      Edge::Sidebar => self.sidebar_width = width,
      Edge::Panel => self.panel_width = width,
    }
  }

  /// A drag in progress moves its edge; true when there was one.
  pub(super) fn drag_edge(
    &mut self,
    event: &MouseMoveEvent,
    viewport: f32,
    cx: &mut Context<Self>,
  ) -> bool {
    let Some(drag) = &self.edge_drag else {
      return false;
    };
    if event.pressed_button != Some(MouseButton::Left) {
      self.edge_drag = None;
      cx.notify();
      return true;
    }
    let edge = drag.edge;
    let other_side = match edge {
      Edge::Sidebar if self.panel.is_some() => self.panel_drawn,
      Edge::Panel if self.sidebar_open => self.sidebar_drawn,
      _ => 0.0,
    };
    let width = drag.width_at(event.position.x, viewport, other_side);
    self.set_edge_width(edge, width);
    cx.notify();
    true
  }

  /// The strip over an edge that takes the pointer to resize it; a double click resets it. Its
  /// line shows on hover and all through a drag, in another color while the width is the
  /// default one.
  pub(super) fn edge_handle(
    &self,
    edge: Edge,
    cx: &mut Context<Self>,
  ) -> gpui::Stateful<gpui::Div> {
    let (id, group) = match edge {
      Edge::Sidebar => ("edge-sidebar", "edge-sidebar-group"),
      Edge::Panel => ("edge-panel", "edge-panel-group"),
    };
    let colors = Colors::active(cx);
    let dragged = self
      .edge_drag
      .as_ref()
      .is_some_and(|drag| drag.edge == edge);
    let at_default = self.edge_width(edge) == Self::edge_default_and_range(edge).0;
    let held = dragged.then_some(if at_default {
      colors.border_snapped
    } else {
      colors.border_focused
    });
    div()
      .id(id)
      .group(group)
      .absolute()
      .top_0()
      .h_full()
      .w(px(EDGE_STRIP))
      .flex()
      .justify_center()
      .cursor_col_resize()
      .child(resize_line(group, gpui::Axis::Horizontal, held, colors))
      .on_mouse_down(
        MouseButton::Left,
        cx.listener(move |workspace, event: &MouseDownEvent, _, cx| {
          cx.stop_propagation();
          if event.click_count == 2 {
            workspace.set_edge_width(edge, Self::edge_default_and_range(edge).0);
          } else {
            workspace.edge_drag = Some(EdgeDrag {
              edge,
              start_x: event.position.x,
              start_width: workspace.edge_width(edge),
            });
          }
          cx.notify();
        }),
      )
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// A drag of `edge` from `start_width`, with the pointer moved by `moved`, in a wide window.
  fn dragged(edge: Edge, start_width: f32, moved: f32) -> f32 {
    let drag = EdgeDrag {
      edge,
      start_x: px(500.0),
      start_width,
    };
    drag.width_at(px(500.0 + moved), 1600.0, 0.0)
  }

  #[test]
  fn a_drag_is_not_pulled_past_the_room_the_window_has() {
    let drag = EdgeDrag {
      edge: Edge::Sidebar,
      start_x: px(500.0),
      start_width: 240.0,
    };
    // 870 px less the panes' 320 and a 280 px panel leaves the sidebar 270 px, short of 280.
    assert_eq!(drag.width_at(px(530.0), 870.0, 280.0), 270.0);
  }

  #[test]
  fn both_edges_open_at_one_width_and_a_drag_pulls_both_onto_it() {
    let (sidebar, _) = Workspace::edge_default_and_range(Edge::Sidebar);
    let (panel, _) = Workspace::edge_default_and_range(Edge::Panel);
    assert_eq!(sidebar, panel);
    // The sidebar widens to the right and the panel to the left.
    for (edge, wider) in [(Edge::Sidebar, 1.0), (Edge::Panel, -1.0)] {
      assert_eq!(
        dragged(edge, sidebar + 40.0, -wider * (40.0 - SNAP)),
        sidebar
      );
      assert_eq!(
        dragged(edge, sidebar - 40.0, wider * (40.0 - SNAP)),
        sidebar
      );
      let past = dragged(edge, sidebar + 40.0, -wider * (40.0 - SNAP - 1.0));
      assert_eq!(past, sidebar + SNAP + 1.0);
    }
  }
}
