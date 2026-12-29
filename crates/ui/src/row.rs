//! The rows of lists: the sidebar's, the panels' and the settings'.

use gpui::{Div, ElementId, FocusHandle, FontWeight, Stateful, Window, div, prelude::*, px};

use crate::colors::Colors;
use crate::states::{INNER_RING, control_ring, focus_visible};
use crate::tokens::{
  COMPACT_ROW_HEIGHT, CONTROL_HEIGHT, RADIUS_LG, RADIUS_MD, ROW_HEIGHT, TEXT_BASE, TEXT_SM,
};

/// How much room a row takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowSize {
  /// A place to go to, as in the sidebar.
  Regular,
  /// One of many, as a file in a panel.
  Compact,
}

impl RowSize {
  fn radius(self) -> f32 {
    match self {
      RowSize::Regular => RADIUS_LG,
      RowSize::Compact => RADIUS_MD,
    }
  }
}

/// The shape of a row, for one that can't be clicked. The caller adds its content.
pub fn row_frame(size: RowSize) -> Div {
  let height = match size {
    RowSize::Regular => ROW_HEIGHT,
    RowSize::Compact => COMPACT_ROW_HEIGHT,
  };
  div()
    .h(px(height))
    .px_2()
    .flex()
    .items_center()
    .gap_2()
    .rounded(px(size.radius()))
    .text_size(px(TEXT_SM))
    .when(size == RowSize::Regular, |row| {
      row.font_weight(FontWeight::MEDIUM)
    })
}

/// A row that can be clicked. The caller adds its content and the click.
pub fn list_row(
  id: impl Into<ElementId>,
  size: RowSize,
  selected: bool,
  colors: Colors,
) -> Stateful<Div> {
  row_frame(size)
    .id(id)
    .relative()
    .cursor_pointer()
    .when(selected, |row| row.bg(colors.surface_active))
    // The row picked keeps its fill, so the pointer never makes it look less picked.
    .when(!selected, |row| {
      row.hover(move |row| row.bg(colors.surface_hover))
    })
    .active(move |row| row.bg(colors.surface_hover_strong))
}

/// A [`list_row`] the keyboard can reach: a ring shows where it is.
pub fn focusable_row(
  id: impl Into<ElementId>,
  handle: &FocusHandle,
  selected: bool,
  colors: Colors,
  window: &Window,
) -> Stateful<Div> {
  list_row(id, RowSize::Regular, selected, colors)
    .track_focus(handle)
    .children(row_ring(
      focus_visible(handle, window),
      RowSize::Regular,
      colors,
    ))
}

/// The ring of the row the keyboard is on. A list that draws only the rows in sight can't give each
/// one a focus handle: it holds the keyboard itself, and adds this to its picked row.
pub fn row_ring(focused: bool, size: RowSize, colors: Colors) -> Option<Div> {
  control_ring(focused, size.radius(), INNER_RING, colors)
}

/// The copy of a row that follows the pointer while it is dragged.
pub fn dragged_row(colors: Colors) -> Div {
  row_frame(RowSize::Regular)
    .border_1()
    .border_color(colors.border_input)
    .bg(colors.surface_raised)
    .shadow_lg()
    .text_color(colors.text)
}

/// One setting on one line: its name on the left and its control on the right.
pub fn setting_row(name: impl IntoElement, control: impl IntoElement) -> Div {
  div()
    .flex()
    .items_center()
    .justify_between()
    .gap_3()
    .min_h(px(CONTROL_HEIGHT))
    .px_2()
    .py_1()
    .text_size(px(TEXT_BASE))
    .child(
      div()
        .flex_none()
        .font_weight(FontWeight::MEDIUM)
        .child(name),
    )
    .child(
      div()
        .flex()
        .items_center()
        .justify_end()
        .min_w_0()
        .child(control),
    )
}
