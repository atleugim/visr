//! The surfaces that hold things: cards, a pane's frame, a message and the output of a program.

use gpui::{
  Bounds, Div, Hsla, PathBuilder, Pixels, SharedString, Window, canvas, div, point, prelude::*, px,
};

use crate::colors::Colors;
use crate::tokens::{
  PANE_BORDER_WIDTH, PANE_HEADER_HEIGHT, PANE_INNER_RADIUS, PANE_RADIUS, RADIUS_LG, RADIUS_MD,
  TEXT_SM, TEXT_XS,
};

/// What is above or below a row of a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardEdge {
  /// Nothing more of the card: the row draws its rounded edge.
  Outer,
  /// Another row, with a line between the two.
  Divider,
  /// A row that belongs with this one, as a note under what it is about.
  Joined,
}

/// The two edges of a row of a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardEdges {
  pub top: CardEdge,
  pub bottom: CardEdge,
}

/// The height of the line between two rows of a card.
const DIVIDER: f32 = 1.0;
/// The room between a row of a card and the line or the edge beside it, so every row sits in the
/// middle of its part.
const ROW_GAP: f32 = 4.0;

/// One row's part of a card made of separate rows, for a list whose rows must stay direct children
/// of what scrolls them. The line between two rows is drawn by the lower one.
pub fn card_row(edges: CardEdges, colors: Colors) -> Div {
  let row = div()
    .flex_none()
    .relative()
    .px_2()
    .border_l_1()
    .border_r_1()
    .border_color(colors.border_input)
    .bg(colors.surface);
  let row = match edges.top {
    CardEdge::Outer => row.pt(px(ROW_GAP)).border_t_1().rounded_t(px(RADIUS_LG)),
    CardEdge::Divider => row.pt(px(ROW_GAP + DIVIDER)).child(
      div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(DIVIDER))
        // The same as the card's edge, so the card reads as one grid.
        .bg(colors.border_input),
    ),
    CardEdge::Joined => row,
  };
  match edges.bottom {
    CardEdge::Outer => row.pb(px(ROW_GAP)).border_b_1().rounded_b(px(RADIUS_LG)),
    CardEdge::Divider => row.pb(px(ROW_GAP)),
    CardEdge::Joined => row,
  }
}

/// The frame of a pane, with its edge in `border`.
pub fn pane_frame(border: Hsla) -> Div {
  div()
    .size_full()
    .rounded(px(PANE_RADIUS))
    .border(px(PANE_BORDER_WIDTH))
    .border_color(border)
}

/// The bar along the top of a pane, its content starting `left` pixels in.
pub fn pane_header(left: f32) -> Div {
  div()
    .h(px(PANE_HEADER_HEIGHT))
    .flex_none()
    .flex()
    .items_center()
    .gap_2()
    .pl(px(left))
    .pr_1()
    .text_size(px(TEXT_SM))
}

/// What holds a pane drawn over the others, so it reads as lifted off them.
pub fn lifted_pane() -> Div {
  div().rounded(px(PANE_RADIUS)).shadow_lg()
}

/// What surrounds the panes in a see-through window: `color` over the whole of the parent, except
/// where the panes are, so they show only what is behind it. `panes` gives the inside of each
/// pane's border, once the frame has laid them out; they must not overlap.
pub fn window_frame(
  color: Hsla,
  panes: impl FnOnce() -> Vec<Bounds<Pixels>> + 'static,
) -> impl IntoElement {
  canvas(
    |_, _, _| {},
    move |bounds, _, window, _| paint_frame(bounds, &panes(), color, window),
  )
  .absolute()
  .top_0()
  .left_0()
  .size_full()
}

fn paint_frame(bounds: Bounds<Pixels>, panes: &[Bounds<Pixels>], color: Hsla, window: &mut Window) {
  // Filled by the even-odd rule: what is inside two outlines is left out.
  let mut path = PathBuilder::fill();
  add_rounded(&mut path, bounds, px(0.0));
  for pane in panes {
    add_rounded(&mut path, *pane, px(PANE_INNER_RADIUS));
  }
  if let Ok(path) = path.build() {
    window.paint_path(path, color);
  }
}

/// Adds the outline of `bounds` with its corners rounded, less so when they wouldn't fit.
fn add_rounded(path: &mut PathBuilder, bounds: Bounds<Pixels>, radius: Pixels) {
  let radius = radius
    .min(bounds.size.width / 2.0)
    .min(bounds.size.height / 2.0);
  if radius < px(0.0) {
    return;
  }
  let (left, top, right, bottom) = (bounds.left(), bounds.top(), bounds.right(), bounds.bottom());
  let corner = |path: &mut PathBuilder, x, y| {
    path.arc_to(point(radius, radius), px(0.0), false, true, point(x, y));
  };
  path.move_to(point(left + radius, top));
  path.line_to(point(right - radius, top));
  corner(path, right, top + radius);
  path.line_to(point(right, bottom - radius));
  corner(path, right - radius, bottom);
  path.line_to(point(left + radius, bottom));
  corner(path, left, bottom - radius);
  path.line_to(point(left, top + radius));
  corner(path, left + radius, top);
  path.close();
}

/// A message that something went wrong. It says what failed and what to do next.
pub fn banner(message: impl Into<SharedString>, colors: Colors) -> Div {
  div()
    .flex_none()
    .px_3()
    .py_2()
    .rounded(px(RADIUS_MD))
    .bg(colors.surface_error)
    .text_size(px(TEXT_SM))
    .text_color(colors.status_blocked)
    .child(message.into())
}

/// The last lines a program printed.
pub fn log_box(lines: &[String], colors: Colors) -> Div {
  div()
    .p_3()
    .rounded(px(RADIUS_MD))
    .border_1()
    .border_color(colors.border)
    .bg(colors.surface_sunken)
    .text_size(px(TEXT_XS))
    .text_color(colors.text_muted)
    .children(lines.iter().map(|line| div().child(line.clone())))
}
