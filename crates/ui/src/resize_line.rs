//! The line that shows where a size can be dragged: a pane's divider, a side column's edge and a
//! card's edge.

use gpui::{Axis, Div, Hsla, SharedString, div, prelude::*, px};

use crate::colors::Colors;

const LINE_WIDTH: f32 = 2.0;

/// The line in the middle of a resize handle, which takes the pointer and is the hover group
/// `group`. `axis` is the way the handle is dragged. The line shows under the pointer, and in
/// `held` for as long as that is given, as during a drag the pointer may leave.
pub fn resize_line(
  group: impl Into<SharedString>,
  axis: Axis,
  held: Option<Hsla>,
  colors: Colors,
) -> Div {
  div()
    .map(|line| match axis {
      Axis::Horizontal => line.w(px(LINE_WIDTH)).h_full(),
      Axis::Vertical => line.h(px(LINE_WIDTH)).w_full(),
    })
    .rounded_full()
    .when_some(held, |line, color| line.bg(color))
    .when(held.is_none(), |line| {
      line.group_hover(group, move |line| line.bg(colors.border_focused))
    })
}
