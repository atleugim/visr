//! The mark of a choice of which only one can be picked. The row around it takes the click.

use gpui::{Div, div, prelude::*, px};

use crate::colors::Colors;

/// The circle, and the dot inside the picked one.
const RADIO_SIZE: f32 = 16.0;
const RADIO_DOT_SIZE: f32 = 8.0;

pub fn radio(picked: bool, colors: Colors) -> Div {
  div()
    .size(px(RADIO_SIZE))
    .flex_none()
    .flex()
    .items_center()
    .justify_center()
    .rounded_full()
    .map(|circle| {
      if picked {
        circle.bg(colors.text).child(
          div()
            .size(px(RADIO_DOT_SIZE))
            .rounded_full()
            .bg(colors.surface),
        )
      } else {
        circle
          .border_1()
          .border_color(colors.border_input)
          .bg(colors.surface)
      }
    })
}
