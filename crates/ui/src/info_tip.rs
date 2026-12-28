//! The small (i) beside a setting's name that explains what it does, as Kumo's label has it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
  Anchor, AnchoredPositionMode, App, Bounds, Context, Div, ElementId, FocusHandle, IntoElement,
  Pixels, RenderOnce, SharedString, Task, Window, anchored, canvas, deferred, div, point,
  prelude::*, px, size,
};

use crate::button::{IconButtonStyle, icon_button_with_style};
use crate::colors::Colors;
use crate::icons::{ICON_INFO, IconSize, icon};
use crate::motion;
use crate::states::{control_ring, focus_visible};
use crate::tokens::{MIN_HIT_HEIGHT, RADIUS_SM, SIDEBAR_ACTION_SIZE};
use crate::tooltip::{ARROW_GAP, paint_arrow, tooltip_card};

/// How long the pointer rests on the button before the explanation shows, as with the other hints.
const HOVER_DELAY: Duration = Duration::from_millis(500);
/// The room the explanation keeps from the window's edges.
const WINDOW_MARGIN: f32 = 8.0;

/// What the button keeps between frames.
#[derive(Default)]
struct TipState {
  /// The pointer has been on the button long enough.
  hovered: bool,
  /// Waits for that. Dropping it, when the pointer leaves, cancels it.
  wait: Option<Task<()>>,
  /// Where the button was drawn, for the arrow to point at.
  button: Rc<Cell<Bounds<Pixels>>>,
}

impl TipState {
  fn set_hovered(&mut self, hovered: bool, cx: &mut Context<Self>) {
    self.wait = hovered.then(|| {
      cx.spawn(async move |this, cx| {
        cx.background_executor().timer(HOVER_DELAY).await;
        // Fails only when the button is gone, and then there is nothing to show.
        let _ = this.update(cx, |state, cx| state.show(cx));
      })
    });
    if !hovered {
      self.hovered = false;
      cx.notify();
    }
  }

  fn show(&mut self, cx: &mut Context<Self>) {
    self.hovered = true;
    cx.notify();
  }
}

/// Shows `text` over itself on hover, at once on a click, and while the keyboard is on it.
#[derive(IntoElement)]
pub struct InfoTip {
  id: ElementId,
  text: SharedString,
  focus_handle: FocusHandle,
}

impl InfoTip {
  pub fn new(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    focus_handle: &FocusHandle,
  ) -> Self {
    Self {
      id: id.into(),
      text: text.into(),
      focus_handle: focus_handle.clone(),
    }
  }
}

impl RenderOnce for InfoTip {
  fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = Colors::active(cx);
    let state = window.use_keyed_state((self.id.clone(), "state"), cx, |_, _| TipState::default());
    let ring = focus_visible(&self.focus_handle, window);
    let open = ring || state.read(cx).hovered;
    let target = if open { 1.0 } else { 0.0 };
    let shown = motion::animated((self.id.clone(), "shown"), target, window, cx);
    let button_bounds = state.read(cx).button.clone();

    let measure = {
      let button_bounds = button_bounds.clone();
      canvas(
        move |bounds, _, _| button_bounds.set(bounds),
        |_, _, _, _| {},
      )
      .absolute()
      .inset_0()
    };
    let tip = (shown > 0.0).then(|| {
      let arrow = canvas(
        |_, _, _| {},
        move |card, _, window, _| paint_arrow(card, button_bounds.get(), colors, window),
      )
      .absolute()
      .inset_0();
      let button = Bounds::new(
        point(px(0.0), px(0.0)),
        size(px(SIDEBAR_ACTION_SIZE), px(MIN_HIT_HEIGHT)),
      );
      // Over the button, or under it where there is no room.
      let place = anchored()
        .position_mode(AnchoredPositionMode::Local)
        .anchor(Anchor::BottomCenter)
        .attach(button, Anchor::TopCenter)
        .offset(point(px(0.0), px(-ARROW_GAP)))
        .snap_to_window_with_margin(px(WINDOW_MARGIN))
        .child(
          div()
            .relative()
            .opacity(shown)
            .when(open, |tip| tip.occlude())
            .child(tooltip_card(self.text, colors))
            .child(arrow),
        );
      div()
        .absolute()
        .top_0()
        .left_0()
        .child(deferred(place).with_priority(1))
    });

    icon_button_with_style(
      self.id,
      IconButtonStyle::Sidebar { selected: false },
      colors,
    )
    // It tells something and does nothing, so it doesn't look like it would.
    .cursor_default()
    .track_focus(&self.focus_handle)
    .on_hover({
      let state = state.clone();
      move |hovered, _, cx| state.update(cx, |state, cx| state.set_hovered(*hovered, cx))
    })
    .on_click(move |_, _, cx| state.update(cx, |state, cx| state.show(cx)))
    .children(control_ring(ring, RADIUS_SM, -2.0, colors))
    .child(icon(ICON_INFO, colors.text, IconSize::Base))
    .child(measure)
    .children(tip)
  }
}

/// A setting's name with its explanation beside it.
pub fn explained(name: &'static str, tip: InfoTip) -> Div {
  div().flex().items_center().gap_1().child(name).child(tip)
}
