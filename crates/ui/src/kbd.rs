//! A shortcut drawn as keys of a keyboard, one cap for each.

use gpui::{App, FontWeight, IntoElement, RenderOnce, Window, div, prelude::*, px};

use crate::colors::Colors;
use crate::tokens::{RADIUS_SM, TEXT_XS};

/// A cap's height, and its least width so a single letter makes a square.
const CAP_SIZE: f32 = 20.0;

/// The keys of a shortcut, in the order they are written.
#[derive(IntoElement)]
pub struct Kbd {
  keys: Vec<String>,
}

impl Kbd {
  pub fn new(keys: Vec<String>) -> Self {
    Self { keys }
  }
}

impl RenderOnce for Kbd {
  fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = Colors::active(cx);
    div()
      .flex()
      .flex_none()
      .items_center()
      .gap_1()
      .children(self.keys.into_iter().map(|key| {
        div()
          .h(px(CAP_SIZE))
          .min_w(px(CAP_SIZE))
          .px_1()
          .flex()
          .items_center()
          .justify_center()
          .rounded(px(RADIUS_SM))
          .border_1()
          // The thicker bottom edge is the side of the key, seen from above.
          .border_b_2()
          .border_color(colors.border_input)
          .bg(colors.surface_input)
          .text_size(px(TEXT_XS))
          .line_height(px(TEXT_XS))
          .font_weight(FontWeight::MEDIUM)
          .text_color(colors.text_muted)
          .child(key)
      }))
  }
}
