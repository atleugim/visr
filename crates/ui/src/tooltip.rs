//! A small tooltip for hover hints. It is a view rather than a `RenderOnce` because GPUI's
//! tooltip API takes an `AnyView`.

use std::time::Instant;

use gpui::{
  AnyView, App, Bounds, Context, Div, FontWeight, IntoElement, PathBuilder, Pixels, Render,
  SharedString, Window, div, point, prelude::*, px,
};

use crate::colors::Colors;
use crate::menu::{PopupSide, popup};
use crate::motion::{self, Tween};
use crate::tokens::{MENU_MAX_WIDTH, RADIUS_MD, TEXT_SM};

/// The view a hovered element shows. It fades and slides in as it comes; GPUI takes it away at
/// once.
struct Tooltip {
  text: SharedString,
  shown: Tween,
}

impl Render for Tooltip {
  fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let colors = Colors::active(cx);
    let now = Instant::now();
    if !self.shown.done(now) {
      window.request_animation_frame();
    }
    popup(
      tooltip_card(self.text.clone(), colors),
      self.shown.value(now),
      false,
      PopupSide::Below,
    )
  }
}

/// How far a hint with an arrow is from what it is about.
pub(crate) const ARROW_GAP: f32 = 10.0;
/// The arrow's measures. It is a little shorter than the gap, so it points without touching.
const ARROW_HEIGHT: f32 = 6.0;
const ARROW_HALF_WIDTH: f32 = 7.0;
/// How far from the tip its sides start to round.
const ARROW_ROUNDING: f32 = 1.5;

/// The card a hint is written on.
pub(crate) fn tooltip_card(text: SharedString, colors: Colors) -> Div {
  // As wide as a menu at most, so a long text wraps instead of running across the window.
  div()
    .max_w(px(MENU_MAX_WIDTH))
    .px_2p5()
    .py_1p5()
    .rounded(px(RADIUS_MD))
    .border_1()
    .border_color(colors.border_input)
    .bg(colors.surface_raised)
    .shadow_md()
    .text_size(px(TEXT_SM))
    .font_weight(FontWeight::NORMAL)
    .text_color(colors.text)
    .child(text)
}

/// Draws the arrow from a hint's `card` to the middle of `target`, over the card's edge so the two
/// read as one shape.
pub(crate) fn paint_arrow(
  card: Bounds<Pixels>,
  target: Bounds<Pixels>,
  colors: Colors,
  window: &mut Window,
) {
  let above = card.center().y < target.center().y;
  // `down` is the way the arrow points.
  let (edge, down) = if above {
    (card.bottom() - px(1.0), 1.0)
  } else {
    (card.top() + px(1.0), -1.0)
  };
  // It never leaves the straight part of the edge.
  let reach = px(RADIUS_MD + ARROW_HALF_WIDTH);
  let middle = target
    .center()
    .x
    .min(card.right() - reach)
    .max(card.left() + reach);
  let at = |x: f32, y: f32| point(middle + px(x), edge + px(y * down));
  let slope = ARROW_HALF_WIDTH / ARROW_HEIGHT;
  let outline = |mut path: PathBuilder| {
    path.move_to(at(-ARROW_HALF_WIDTH, 0.0));
    path.line_to(at(-ARROW_ROUNDING * slope, ARROW_HEIGHT - ARROW_ROUNDING));
    path.curve_to(
      at(ARROW_ROUNDING * slope, ARROW_HEIGHT - ARROW_ROUNDING),
      at(0.0, ARROW_HEIGHT),
    );
    path.line_to(at(ARROW_HALF_WIDTH, 0.0));
    path
  };
  let mut fill = outline(PathBuilder::fill());
  fill.close();
  // A path that can't be built is only a missing arrow.
  if let Ok(path) = fill.build() {
    window.paint_path(path, colors.surface_raised);
  }
  if let Ok(path) = outline(PathBuilder::stroke(px(1.0))).build() {
    window.paint_path(path, colors.border_input);
  }
}

/// A builder for `Stateful<Div>::tooltip` that shows `text`.
pub fn tooltip(
  text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
  let text = text.into();
  move |_window, cx| {
    let shown = Tween::new(0.0, 1.0, Instant::now(), motion::control_duration());
    cx.new(|_| Tooltip {
      text: text.clone(),
      shown,
    })
    .into()
  }
}
