//! How controls show that the keyboard is on them.

use gpui::{Div, FocusHandle, Hsla, Window, div, prelude::*, px};

use crate::colors::Colors;

/// The ring around a control the keyboard is on.
const CONTROL_RING: f32 = 2.0;
/// The offset of a ring drawn inside its control, for one with no room around it.
pub const INNER_RING: f32 = -CONTROL_RING;
/// The gap between a picked card and its ring.
const PICKED_OFFSET: f32 = 2.0;
/// The ring around a field being typed in.
const FIELD_RING: f32 = 1.5;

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

fn ring(width: f32, radius: f32, offset: f32, color: Hsla) -> Div {
  let reach = width + offset;
  div()
    .absolute()
    .inset(px(-reach))
    .rounded(px(radius + reach))
    .border(px(width))
    .border_color(color)
}
