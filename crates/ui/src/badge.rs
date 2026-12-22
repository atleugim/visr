//! Small marks beside other things: a count, and a dot that shows a state by its color.

use gpui::{Div, FontWeight, Hsla, SharedString, div, prelude::*, px};

use crate::colors::Colors;
use crate::tokens::TEXT_XS;

/// The diameter of a dot.
const DOT_SIZE: f32 = 6.0;

/// A short text, such as a count, on a pill.
pub fn badge(text: impl Into<SharedString>, colors: Colors) -> Div {
  div()
    .flex_none()
    .px(px(6.0))
    .rounded_full()
    .bg(colors.surface_active)
    .text_size(px(TEXT_XS))
    .font_weight(FontWeight::MEDIUM)
    .text_color(colors.text)
    .child(text.into())
}

/// A dot in `color`. `None` keeps its room, so what follows doesn't move when it shows.
pub fn dot(color: Option<Hsla>) -> Div {
  div()
    .size(px(DOT_SIZE))
    .flex_none()
    .rounded_full()
    .when_some(color, |dot, color| dot.bg(color))
}
