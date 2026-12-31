//! The active tab's panes: the split tree, the pane cards, and what moves them (zoom, closing).

use gpui::Corners;

use super::keys_view::action_label;
use super::*;

pub(super) fn path_id(prefix: &str, path: &[Branch]) -> SharedString {
  let steps: String = path
    .iter()
    .map(|branch| match branch {
      Branch::First => '0',
      Branch::Second => '1',
    })
    .collect();
  format!("{prefix}-{steps}").into()
}

/// An invisible layer that reports where the element it sits in was laid out.
pub(super) fn measure(on_bounds: impl FnOnce(Bounds<Pixels>) + 'static) -> impl IntoElement {
  canvas(move |bounds, _, _| on_bounds(bounds), |_, _, _, _| {})
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A header's left padding. The top left one makes room, as the sidebar goes, for what is fixed
/// at the window's corner (the traffic lights on macOS, and the sidebar toggle): its title starts
/// a gap past the toggle.
pub(super) fn header_left(top_left: bool, hidden: f32) -> f32 {
  let room = if top_left {
    TOGGLE_LEFT + TITLEBAR_BUTTON + TOGGLE_GAP - PANE_EDGE - HEADER_PADDING
  } else {
    0.0
  };
  HEADER_PADDING + room * hidden
}

/// What the empty state says. The + is in the sidebar, so it is only named while that is open.
fn empty_message(sidebar_open: bool) -> &'static str {
  if sidebar_open {
    "No terminal open. Press + to start a shell."
  } else {
    "No terminal open. Open the sidebar and press + to start a shell."
  }
}

impl Workspace {
  /// What shows when no terminal is open. Its header is part of the title bar.
  pub(super) fn render_empty(&self, cx: &App) -> AnyElement {
    let colors = Colors::active(cx);
    let header =
      pane_header(HEADER_PADDING).on_mouse_down(MouseButton::Left, on_titlebar_mouse_down);
    pane_frame(colors.border)
      .flex()
      .flex_col()
      .child(header)
      .child(empty_state(empty_message(self.sidebar_open), colors))
      .into_any_element()
  }

  /// `edges` says which window edges the node touches, top and left.
  pub(super) fn render_node(
    &self,
    node: &Node,
    path: Vec<Branch>,
    edges: (bool, bool),
    cx: &mut Context<Self>,
  ) -> AnyElement {
    match node {
      Node::Leaf { terminal } => match self.panes.get(terminal) {
        // Its view is drawn over the tab; its place keeps an empty card to grow from.
        Some(_) if self.zoomed().is_some_and(|zoom| &zoom.address == terminal) => {
          self.pane_placeholder(terminal, cx)
        }
        Some(pane) => self.render_pane(terminal, pane, edges, false, cx),
        None => div().size_full().into_any_element(),
      },
      Node::Split {
        axis,
        ratio,
        first,
        second,
      } => {
        let axis = *axis;
        let horizontal = axis == Axis::Horizontal;
        let (ratio, divider_width) = self.moving_split(&path).unwrap_or((*ratio, DIVIDER_WIDTH));
        let first_path = [path.as_slice(), &[Branch::First]].concat();
        let (top, left) = edges;
        let second_edges = if horizontal {
          (top, false)
        } else {
          (false, left)
        };
        let second_path = [path.as_slice(), &[Branch::Second]].concat();
        let store = Rc::clone(&self.split_bounds);
        let measured = path.clone();
        let measure = measure(move |bounds| {
          store.borrow_mut().insert(measured, bounds);
        });
        let dragged = path.clone();
        let colors = Colors::active(cx);
        let held = self
          .dragging
          .as_ref()
          .is_some_and(|(held, _)| *held == path)
          .then_some(colors.border_focused);
        let id = path_id("divider", &path);
        let way = if horizontal {
          gpui::Axis::Horizontal
        } else {
          gpui::Axis::Vertical
        };
        let divider = div()
          .id(id.clone())
          .group(id.clone())
          .flex_none()
          .flex()
          .items_center()
          .justify_center()
          .child(resize_line(id, way, held, colors))
          .when(horizontal, |divider| {
            divider.w(px(divider_width)).h_full().cursor_col_resize()
          })
          .when(!horizontal, |divider| {
            divider.h(px(divider_width)).w_full().cursor_row_resize()
          })
          .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |workspace, _, _, cx| {
              cx.stop_propagation();
              workspace.dragging = Some((dragged.clone(), axis));
            }),
          );
        let first = div()
          .overflow_hidden()
          .min_w_0()
          .min_h_0()
          .when(horizontal, |pane| pane.w(relative(ratio)).h_full())
          .when(!horizontal, |pane| pane.h(relative(ratio)).w_full())
          .child(self.render_node(first, first_path, edges, cx));
        let second = div()
          .flex_1()
          .overflow_hidden()
          .min_w_0()
          .min_h_0()
          .child(self.render_node(second, second_path, second_edges, cx));
        div()
          .relative()
          .size_full()
          .flex()
          .when(horizontal, |split| split.flex_row())
          .when(!horizontal, |split| split.flex_col())
          .child(measure)
          .child(first)
          .child(divider)
          .child(second)
          .into_any_element()
      }
    }
  }

  pub(super) fn pane_button(
    &self,
    address: &str,
    action: Action,
    icon: AnyElement,
    cx: &mut Context<Self>,
  ) -> AnyElement {
    let colors = self.colors(cx);
    let target = address.to_string();
    let id = SharedString::from(format!("{action:?}-{address}"));
    icon_button(id, colors)
      .child(icon)
      .tooltip(tooltip(action_label(action)))
      .on_click(cx.listener(move |workspace, _, window, cx| {
        cx.stop_propagation();
        workspace.layout.focus(&target);
        workspace.run_action(action, window, cx);
      }))
      .into_any_element()
  }

  /// Makes the pane showing `address` the active one.
  pub(super) fn focus_pane(&mut self, address: &str, window: &mut Window, cx: &mut Context<Self>) {
    self.layout.focus(address);
    self.changed(window, cx);
  }

  /// Shows or hides the side panel for the terminal at `address`. From another pane than the active
  /// one, an open panel stays and turns to that pane's terminal.
  fn panel_button(&self, address: &str, cx: &mut Context<Self>) -> AnyElement {
    let target = address.to_string();
    self
      .panel_toggle(SharedString::from(format!("panel-{address}")), true, cx)
      .on_click(cx.listener(move |workspace, _, window, cx| {
        cx.stop_propagation();
        let was_active = workspace.layout.focused() == Some(target.as_str());
        workspace.focus_pane(&target, window, cx);
        if was_active || workspace.panel.is_none() {
          workspace.toggle_panel(workspace.shown_panel, cx);
        }
      }))
      .into_any_element()
  }

  /// Measures where a pane sits, for a zoom to grow from it.
  pub(super) fn measure_pane(&self, address: &str) -> impl IntoElement {
    let store = Rc::clone(&self.pane_bounds);
    let address = address.to_string();
    measure(move |bounds| {
      store.borrow_mut().insert(address, bounds);
    })
  }

  pub(super) fn pane_placeholder(&self, address: &str, cx: &App) -> AnyElement {
    let colors = Colors::active(cx);
    pane_frame(colors.border)
      .relative()
      .child(self.measure_pane(address))
      .into_any_element()
  }

  /// `zoomed` is the copy drawn over the tab: it offers restore instead of expand.
  pub(super) fn render_pane(
    &self,
    address: &str,
    pane: &Pane,
    (top, left): (bool, bool),
    zoomed: bool,
    cx: &mut Context<Self>,
  ) -> AnyElement {
    // With the sidebar hidden, the top left pane's header takes the title bar's place: it leaves
    // room for the traffic lights and the fixed sidebar toggle. The room grows as the sidebar goes.
    let hidden = 1.0 - self.sidebar.value(Instant::now());
    let header_left = header_left(top && left, hidden);
    let is_focused = self.layout.focused() == Some(address);
    let closing = self
      .closing_pane
      .as_ref()
      .filter(|closing| closing.address == address);
    let title = match (closing, self.terminals.get(address)) {
      (Some(closing), _) => closing.title.clone(),
      (None, Some(terminal)) => display_name(terminal),
      (None, None) => address.to_string(),
    };
    let colors = Colors::active(cx);
    let palette = TerminalColors::palette(cx);
    let dim = colors.text_muted;
    let split = self
      .layout
      .active()
      .is_some_and(|tab| tab.root.leaves().len() > 1);
    let zoom_icon = if zoomed { ICON_RESTORE } else { ICON_EXPAND };
    let zoom_button = split.then(|| {
      let places = Rc::clone(&self.zoom_bounds);
      let measured = address.to_string();
      div()
        .relative()
        .flex_none()
        .child(self.pane_button(
          address,
          Action::ZoomPane,
          icon(zoom_icon, dim, IconSize::Small).into_any_element(),
          cx,
        ))
        .child(measure(move |bounds| {
          places.borrow_mut().insert(measured, bounds);
        }))
    });
    // The focused pane shows its buttons; the others show them on hover. They are laid out from the
    // right, and in a pane too narrow for all, the ones that split it wrap out of sight first.
    let buttons = div()
      .h(px(TITLEBAR_BUTTON))
      .min_w_0()
      .flex()
      .flex_row_reverse()
      .flex_wrap()
      .gap_1()
      .overflow_hidden()
      .when(!is_focused, |buttons| {
        buttons
          .opacity(0.0)
          .group_hover("pane-header", |buttons| buttons.opacity(1.0))
      })
      .child(self.pane_button(
        address,
        Action::ClosePane,
        icon(ICON_CLOSE, dim, IconSize::Small).into_any_element(),
        cx,
      ))
      .child(self.more_button(address, cx))
      .children(zoom_button)
      .child(self.panel_button(address, cx))
      .child(self.pane_button(
        address,
        Action::SplitDown,
        split_icon(gpui::Axis::Vertical, dim),
        cx,
      ))
      .child(self.pane_button(
        address,
        Action::SplitRight,
        split_icon(gpui::Axis::Horizontal, dim),
        cx,
      ));
    let focused = address.to_string();
    let header = pane_header(header_left)
      .group("pane-header")
      .text_color(if is_focused { colors.text } else { dim })
      .child(icon(ICON_TERMINAL, dim, IconSize::Small))
      .child(div().flex_1().min_w_0().truncate().child(title))
      .child(buttons)
      .on_mouse_down(
        MouseButton::Left,
        cx.listener(move |workspace, event: &MouseDownEvent, window, cx| {
          // A header along the top is part of the title bar too.
          if top {
            on_titlebar_mouse_down(event, window, cx);
          }
          workspace.focus_pane(&focused, window, cx);
        }),
      );
    let background = hsla(palette.background);
    // Dragged files light the edge of the terminal they would land on, and only that one.
    let border = if is_focused && !self.files_dragged {
      colors.border_focused
    } else {
      colors.border
    };
    let see_through = self.config.window.see_through();
    let layers = self.wallpaper_layers(background);
    // See-through cards get their background from the window itself.
    let fill = (see_through.is_none() && layers.is_none()).then_some(background);
    // Under a zoomed pane, the others can't be seen.
    let in_sight = zoomed || self.zoomed().is_none();
    pane_frame(border)
      .relative()
      .flex()
      .flex_col()
      .overflow_hidden()
      .when(in_sight, |card| self.takes_files(card, address, cx))
      .when_some(fill, |card, fill| card.bg(fill))
      .children(layers.into_iter().flatten())
      .when(!zoomed, |card| card.child(self.measure_pane(address)))
      .child(header)
      .child(
        div()
          .flex_1()
          .min_h_0()
          .pl(px(PANE_PADDING_LEFT))
          .pb(px(PANE_PADDING_BOTTOM))
          .child(pane.view.clone()),
      )
      .into_any_element()
  }

  /// The wallpaper behind a card, with the terminal's `background` over it, or `None` without one.
  ///
  /// Each card draws its own part of the image, so the gaps between panes show what is behind the
  /// cards. The background goes on top, see-through, so it is the same under the header and the
  /// screen. The image follows the card's inner curve, and the card's border, painted after its
  /// children, covers the seam.
  fn wallpaper_layers(&self, background: Hsla) -> Option<[AnyElement; 3]> {
    let image = self.wallpaper.clone()?;
    let dim = self.config.wallpaper.as_ref()?.dim;
    // An opaque window keeps the wallpaper's usual glass, whether `opacity` is missing or 1.
    let opacity = self.config.window.see_through().unwrap_or(GLASS_ALPHA);
    let layer = || {
      div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .rounded(px(PANE_INNER_RADIUS))
    };
    Some([
      self.wallpaper_slice(image).into_any_element(),
      layer().bg(dim_overlay(dim)).into_any_element(),
      layer().bg(glass(background, opacity)).into_any_element(),
    ])
  }

  /// The part of the wallpaper behind a pane. The image covers the whole area of the panes, so the
  /// ones of a split show a single picture between them.
  fn wallpaper_slice(&self, image: Arc<RenderImage>) -> impl IntoElement {
    let area = Rc::clone(&self.panes_area);
    canvas(
      |_, _, _| {},
      move |pane, _, window, _| {
        // Read while painting, when this frame's area has been measured.
        let Some(area) = *area.borrow() else {
          return;
        };
        let whole = ObjectFit::Cover.get_bounds(area, image.size(0));
        let radii = Corners::all(px(PANE_INNER_RADIUS));
        // It fails only when the GPU has no room for the image, and the pane works without it.
        let _ = window.paint_image(pane, whole, radii, image, 0, false);
      },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
  }

  /// Where the panes are drawn, inside their borders, for the frame around them to leave out. What
  /// it returns reads the places this frame gave them, so it is called while painting.
  pub(super) fn panes_in_sight(&self) -> impl FnOnce() -> Vec<Bounds<Pixels>> + use<> {
    // A zoomed pane, the graph, a document and the empty window's card take the panes' whole area.
    // They count as doing so while they come and go, as a pane that grows is over the others.
    let split = self
      .layout
      .active()
      .filter(|_| self.zoomed().is_none() && self.graph.is_none() && self.document().is_none());
    let shown: Option<Vec<String>> = split.map(|tab| {
      let leaves = tab.root.leaves().into_iter();
      leaves
        .filter(|address| self.panes.contains_key(*address))
        .map(str::to_string)
        .collect()
    });
    let places = Rc::clone(&self.pane_bounds);
    let area = Rc::clone(&self.panes_area);
    move || match shown {
      Some(shown) => {
        let places = places.borrow();
        shown
          .iter()
          .filter_map(|address| places.get(address).copied())
          .collect()
      }
      None => area
        .borrow()
        .iter()
        .map(|area| area.inset(px(PANE_BORDER_WIDTH)))
        .collect(),
    }
  }

  pub(super) fn measure_area(&self) -> impl IntoElement {
    let store = Rc::clone(&self.panes_area);
    measure(move |bounds| {
      *store.borrow_mut() = Some(bounds);
    })
  }

  /// The zoomed pane, over the tab: from its place to the whole area as the zoom eases in.
  pub(super) fn render_zoom(
    &self,
    now: Instant,
    cx: &mut Context<Self>,
  ) -> Option<impl IntoElement> {
    let zoom = self.zoomed()?;
    let pane = self.panes.get(&zoom.address)?;
    let area = (*self.panes_area.borrow())?;
    let from = self.pane_bounds.borrow().get(&zoom.address).copied()?;
    let t = zoom.tween.value(now);
    let ease = |start: Pixels, end: Pixels| start + (end - start) * t;
    // A shadow is painted under the whole card too, so it would darken a see-through one.
    let card = if self.config.window.see_through().is_some() {
      div()
    } else {
      lifted_pane()
    };
    Some(
      card
        .absolute()
        .left(ease(from.origin.x - area.origin.x, px(0.0)))
        .top(ease(from.origin.y - area.origin.y, px(0.0)))
        .w(ease(from.size.width, area.size.width))
        .h(ease(from.size.height, area.size.height))
        .opacity(self.opacity_under_covers(now))
        // Shrinking back, it lets clicks through to the panes coming back.
        .when(zoom.tween.target() > 0.0, |card| card.occlude())
        .child(self.render_pane(&zoom.address, pane, (true, true), true, cx)),
    )
  }

  /// The frame of what covers the panes: the graph or a document. In a see-through window it gets
  /// its background as the panes do, from the window itself or from the wallpaper.
  pub(super) fn cover_frame(&self, border: Hsla, cx: &App) -> gpui::Div {
    let colors = Colors::active(cx);
    let see_through = self.config.window.see_through().is_some();
    let layers = see_through
      .then(|| self.wallpaper_layers(hsla(TerminalColors::palette(cx).background)))
      .flatten();
    pane_frame(border)
      .absolute()
      .top_0()
      .left_0()
      .flex()
      .flex_col()
      .when(!see_through, |cover| cover.bg(colors.surface))
      .children(layers.into_iter().flatten())
      .text_color(colors.text)
  }

  /// How much of the tab's panes shows. In a see-through window they fade out as something covers
  /// them, one of them zoomed included, or their text would show through it.
  pub(super) fn panes_opacity(&self, now: Instant) -> f32 {
    let zoom = self.zoomed().map(|zoom| &zoom.tween);
    self
      .opacity_under(zoom, now)
      .min(self.opacity_under_covers(now))
  }

  /// How much shows of what the graph and a document open over, a zoomed pane included.
  fn opacity_under_covers(&self, now: Instant) -> f32 {
    let document = self.document().map(|view| &view.fade);
    self
      .opacity_under(document, now)
      .min(self.opacity_under_graph(now))
  }

  /// How much shows of what the graph opens over, a document included.
  pub(super) fn opacity_under_graph(&self, now: Instant) -> f32 {
    self.opacity_under(self.graph.as_ref().map(|view| &view.fade), now)
  }

  /// How much shows of what is under something that comes in with `shown`: all of it in an opaque
  /// window, where it is hidden anyway.
  fn opacity_under(&self, shown: Option<&Tween>, now: Instant) -> f32 {
    match shown {
      Some(shown) if self.config.window.see_through().is_some() => 1.0 - shown.value(now),
      _ => 1.0,
    }
  }

  /// The ratio and divider width a split is drawn at while it opens or closes. The divider grows
  /// and shrinks with the pane, so the pane that stays ends at its full size instead of jumping by
  /// the divider's width when the split is gone.
  pub(super) fn moving_split(&self, path: &[Branch]) -> Option<(f32, f32)> {
    let now = Instant::now();
    let root = &self.layout.active()?.root;
    if let Some(closing) = &self.closing_pane
      && closing.path == path
      && root.contains(&closing.address)
    {
      let shown = 1.0 - closing.tween.eased(now);
      return Some((closing.tween.value(now), DIVIDER_WIDTH * shown));
    }
    let (added, moving, tween) = self.split_motion.as_ref()?;
    (moving == path && root.contains(added))
      .then(|| (tween.value(now), DIVIDER_WIDTH * tween.eased(now)))
  }

  /// The pane zoomed in the active tab, while it still is.
  pub(super) fn zoomed(&self) -> Option<&Zoom> {
    let zoom = self.zoom.as_ref()?;
    let shown = self.layout.active()?.root.leaves();
    zoom_in_sight(&zoom.address, &shown).then_some(zoom)
  }

  /// Moves the zoom onto the focused pane, so the keyboard never goes to one hidden behind it.
  pub(super) fn zoom_focused(&mut self) {
    let Some(focused) = self.layout.focused() else {
      return;
    };
    let moves = self
      .zoomed()
      .is_some_and(|zoom| zoom_follows(&zoom.address, zoom.tween.target(), focused));
    if moves && let Some(zoom) = self.zoom.as_mut() {
      zoom.address = focused.to_string();
    }
  }

  /// Draws the pane over its tab, or puts it back where it was.
  pub(super) fn toggle_zoom(&mut self, address: &str, window: &mut Window, cx: &mut Context<Self>) {
    let now = Instant::now();
    let zoomed_here = self.zoomed().is_some_and(|zoom| zoom.address == address);
    if zoomed_here && let Some(zoom) = self.zoom.as_mut() {
      zoom.tween = zoom.tween.retarget(0.0, now, motion::duration());
      zoom._done = Some(cx.spawn_in(window, async move |this, cx| {
        cx.background_executor().timer(motion::duration()).await;
        let _ = this.update(cx, |workspace, cx| {
          workspace.zoom = None;
          cx.notify();
        });
      }));
    } else {
      self.zoom = Some(Zoom {
        address: address.to_string(),
        tween: Tween::new(0.0, 1.0, now, motion::duration()),
        _done: None,
      });
      self.layout.focus(address);
    }
    self.settle_notices(window, cx);
    cx.notify();
  }

  pub(super) fn is_closing(&self, address: &str) -> bool {
    self
      .closing_pane
      .as_ref()
      .is_some_and(|closing| closing.address == address)
  }

  /// Takes the pane out of the layout. In the active tab its split folds away first; a pane
  /// alone in its tab, or one closing while another is, goes at once.
  pub(super) fn close_pane(&mut self, address: &str, window: &mut Window, cx: &mut Context<Self>) {
    let side = self.layout.active().and_then(|tab| {
      let mut path = tab.root.path_to(address)?;
      let branch = path.pop()?;
      let ratio = tab.root.ratio_at(&path)?;
      Some((path, branch, ratio))
    });
    let Some((path, branch, ratio)) = side.filter(|_| self.closing_pane.is_none()) else {
      self.layout.stop_showing(address);
      return;
    };
    let gone = if branch == Branch::First { 0.0 } else { 1.0 };
    let title = self
      .terminals
      .get(address)
      .map(display_name)
      .unwrap_or_else(|| address.to_string());
    // The pane that stays takes the focus now, not when the other is gone.
    if self.layout.focused() == Some(address) {
      self.layout.focus_prev();
    }
    let done = cx.spawn_in(window, async move |this, cx| {
      cx.background_executor().timer(motion::duration()).await;
      let _ = this.update_in(cx, |workspace, window, cx| {
        if let Some(closing) = workspace.closing_pane.take() {
          workspace.layout.stop_showing(&closing.address);
          workspace.keep_overlay_focus(window, cx, Self::changed);
        }
      });
    });
    self.closing_pane = Some(ClosingPane {
      path,
      address: address.to_string(),
      title,
      tween: Tween::new(ratio, gone, Instant::now(), motion::duration()),
      _done: done,
    });
    cx.notify();
  }
}

/// Whether a zoom on `address` shows among the active tab's `shown` panes: a pane alone in its tab
/// has nothing to be zoomed over.
fn zoom_in_sight(address: &str, shown: &[&str]) -> bool {
  shown.len() > 1 && shown.contains(&address)
}

/// Whether a zoom on `address`, heading for `target`, moves to the `focused` pane. One shrinking
/// back stays on its pane until it is in place.
fn zoom_follows(address: &str, target: f32, focused: &str) -> bool {
  target > 0.0 && address != focused
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_zoom_shows_only_over_other_panes_of_its_tab() {
    assert!(zoom_in_sight("a", &["a", "b"]));
    assert!(!zoom_in_sight("a", &["a"]));
    assert!(!zoom_in_sight("c", &["a", "b"]));
  }

  #[test]
  fn a_zoom_follows_the_focus_unless_it_is_shrinking_or_already_there() {
    assert!(zoom_follows("a", 1.0, "b"));
    assert!(!zoom_follows("a", 0.0, "b"));
    assert!(!zoom_follows("a", 1.0, "a"));
  }
}
