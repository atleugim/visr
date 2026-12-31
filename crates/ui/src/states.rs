//! How controls show their state: the keyboard on them, and the pointer over them.

use gpui::{
  App, Background, Div, FocusHandle, Hsla, Pixels, RenderOnce, Window, div, linear_color_stop,
  linear_gradient, prelude::*, px,
};

use crate::colors::{Colors, mix};
use crate::motion;

/// The ring around a control the keyboard is on.
const CONTROL_RING: f32 = 2.0;
/// The offset of a ring drawn inside its control, for one with no room around it.
pub const INNER_RING: f32 = -CONTROL_RING;
/// The gap between a picked card and its ring.
const PICKED_OFFSET: f32 = 2.0;
/// The ring around a field being typed in.
const FIELD_RING: f32 = 1.5;
/// The name a hover fill hears a press under.
const HOVER_FILL: &str = "hover-fill";

/// Whether `handle` has the keyboard and it got there by keyboard, so a click shows no ring.
pub fn focus_visible(handle: &FocusHandle, window: &Window) -> bool {
  handle.is_focused(window) && window.last_input_was_keyboard()
}

/// The ring of a focused button, switch, row or slider, `offset` pixels away from it. It is drawn
/// outside its parent, which must be positioned and have no border of its own, so showing it moves
/// nothing.
pub fn control_ring(focused: bool, radius: f32, offset: f32, colors: Colors) -> Option<Div> {
  focused.then(|| ring(CONTROL_RING, radius, offset, colors.button_primary))
}

/// The ring of a field or a select in use, over its edge. The parent is as in [`control_ring`].
pub fn field_ring(focused: bool, radius: f32, colors: Colors) -> Option<Div> {
  focused.then(|| ring(FIELD_RING, radius, -1.0, colors.button_primary))
}

/// The ring of a picked card. The gap between them shows it around a card of any color. The parent
/// is as in [`control_ring`].
pub fn selected_ring(selected: bool, radius: f32, color: Hsla) -> Option<Div> {
  selected.then(|| ring(CONTROL_RING, radius, PICKED_OFFSET, color))
}

/// What a [`HoverFill`] paints with the pointer over the control.
#[derive(Debug, Clone, Copy, PartialEq)]
enum HoverPaint {
  /// One color all over, from `rest` with the pointer away to `hover` with it over.
  Solid { rest: Hsla, hover: Hsla },
  /// A color at the top that fades to nothing at the bottom.
  Rising(Hsla),
}

impl HoverPaint {
  /// The paint `amount` of the way in, from 0 with the pointer away to 1 with it over.
  fn at(self, amount: f32) -> Background {
    match self {
      HoverPaint::Solid { rest, hover } => mix(rest..hover, amount).into(),
      HoverPaint::Rising(color) => {
        let top = color.opacity(amount);
        linear_gradient(
          180.0,
          linear_color_stop(top, 0.0),
          linear_color_stop(top.opacity(0.0), 1.0),
        )
      }
    }
  }
}

/// The fill a control shows under the pointer. It eases in and out instead of switching, and
/// shows `pressed` at once while the control is held. It goes first among the control's
/// children, so it lies behind their content.
#[derive(IntoElement)]
pub(crate) struct HoverFill {
  paint: HoverPaint,
  pressed: Hsla,
  radius: Pixels,
  inset_y: Pixels,
}

impl HoverFill {
  /// `hover` laid over the control, fading in with the pointer.
  pub(crate) fn color(hover: Hsla, pressed: Hsla, radius: Pixels) -> Self {
    let rest = hover.opacity(0.0);
    Self::new(HoverPaint::Solid { rest, hover }, pressed, radius)
  }

  /// Shows `rest`, if any, with the pointer away, for a control with a fill of its own such as a
  /// selected one: the hover color takes its place instead of going over it, which a see-through
  /// window would show.
  pub(crate) fn resting(mut self, rest: Option<Hsla>) -> Self {
    if let (Some(rest), HoverPaint::Solid { hover, .. }) = (rest, self.paint) {
      self.paint = HoverPaint::Solid { rest, hover };
    }
    self
  }

  /// `top` laid over the control's top and fading out toward its bottom, as a lit face brightens.
  pub(crate) fn rising(top: Hsla, pressed: Hsla, radius: Pixels) -> Self {
    Self::new(HoverPaint::Rising(top), pressed, radius)
  }

  fn new(paint: HoverPaint, pressed: Hsla, radius: Pixels) -> Self {
    Self {
      paint,
      pressed,
      radius,
      inset_y: px(0.0),
    }
  }

  /// Paints `inset` short of the control's top and bottom, for a face smaller than its hit area.
  pub(crate) fn inset_y(mut self, inset: Pixels) -> Self {
    self.inset_y = inset;
    self
  }
}

impl RenderOnce for HoverFill {
  fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let hovered = window.use_keyed_state("hover-fill-hovered", cx, |_, _| false);
    let target = if *hovered.read(cx) { 1.0 } else { 0.0 };
    let amount = motion::animated("hover-fill", target, window, cx);
    let pressed = self.pressed;
    div()
      .id("hover-fill")
      .group(HOVER_FILL)
      .absolute()
      .inset_0()
      .on_hover(move |now, window, cx| {
        hovered.update(cx, |hovered, _| *hovered = *now);
        window.refresh();
      })
      .child(
        div()
          .id("paint")
          .absolute()
          .left_0()
          .right_0()
          .top(self.inset_y)
          .bottom(self.inset_y)
          .rounded(self.radius)
          // A pointer cursor, as its control has, gives it the hitbox a press needs to show.
          .cursor_pointer()
          .bg(self.paint.at(amount))
          .group_active(HOVER_FILL, move |fill| fill.bg(pressed)),
      )
  }
}

fn ring(width: f32, radius: f32, offset: f32, color: Hsla) -> Div {
  let reach = width + offset;
  div()
    .absolute()
    .inset(px(-reach))
    .rounded(px(radius + reach))
    .border(px(width))
    .border_color(color)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_solid_hover_comes_in_from_nothing_to_its_color() {
    let hover = gpui::red();
    let paint = HoverPaint::Solid {
      rest: hover.opacity(0.0),
      hover,
    };
    assert_eq!(paint.at(0.0), Background::from(hover.opacity(0.0)));
    assert_eq!(paint.at(1.0), Background::from(hover));
  }
}
