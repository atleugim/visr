//! Small marks beside other things: a count, and a dot that shows a state by its color.

use gpui::{Div, FontWeight, Hsla, SharedString, div, prelude::*, px};

use crate::colors::Colors;
use crate::tokens::TEXT_XS;

/// The diameter of a dot.
const DOT_SIZE: f32 = 7.0;
/// The height of a badge's line of text, without its padding.
const LINE_HEIGHT: f32 = 16.0;

/// What a badge says about what it counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeTone {
  Neutral,
  /// The things counted wait for a person.
  NeedsYou,
}

/// A short text, such as a count, on a pill.
pub fn badge(text: impl Into<SharedString>, tone: BadgeTone, colors: Colors) -> Div {
  let (background, color) = match tone {
    BadgeTone::Neutral => (colors.surface_active, colors.text),
    BadgeTone::NeedsYou => (colors.surface_error, colors.status_blocked),
  };
  div()
    .flex_none()
    .px_2()
    .py_0p5()
    .rounded_full()
    .bg(background)
    .text_size(px(TEXT_XS))
    .line_height(px(LINE_HEIGHT))
    .font_weight(FontWeight::MEDIUM)
    .text_color(color)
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
