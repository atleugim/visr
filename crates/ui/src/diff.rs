//! A row of a changed file shown side by side: the line before on the left, the line after on the
//! right, tinted by what happened to it and marked with a sign, so it reads without color too.

use std::ops::Range;

use gpui::{
  Div, HighlightStyle, Hsla, Pixels, SharedString, StyledText, Window, div, prelude::*, px,
};

use crate::colors::Colors;

/// How strongly a changed line is tinted with its color.
const LINE_TINT: f32 = 0.12;
/// How strongly the part of a line that changed is tinted, over the line's own tint.
const PART_TINT: f32 = 0.3;
/// The space between a line's number and its sign, and after the sign.
const GUTTER_GAP: f32 = 8.0;

/// One line of one side.
#[derive(Debug, Clone, PartialEq)]
pub struct DiffLine {
  pub number: usize,
  pub text: SharedString,
  /// The bytes of `text` that differ from the line across from it.
  pub changed: Option<Range<usize>>,
}

/// A row of the diff. In a `changed` row the line before was taken out and the line after put in.
#[derive(Debug, Clone, PartialEq)]
pub struct DiffRow {
  pub before: Option<DiffLine>,
  pub after: Option<DiffLine>,
  pub changed: bool,
}

/// What every row of one diff shares.
#[derive(Clone)]
pub struct DiffStyle {
  pub colors: Colors,
  /// The font and size of the terminals, so code reads as it does there.
  pub font: SharedString,
  pub size: Pixels,
  pub line_height: Pixels,
  /// The width of the line numbers and the sign beside them, the same on every row.
  pub gutter: Pixels,
  /// How far each side, before and after, is scrolled sideways.
  pub scroll: [Pixels; 2],
}

/// Which side a line is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
  Before,
  After,
}

/// Draws a row of the diff. A side without a line is shaded as empty.
pub fn diff_row(row: DiffRow, style: &DiffStyle) -> Div {
  let DiffRow {
    before,
    after,
    changed,
  } = row;
  div()
    .flex()
    .w_full()
    .h(style.line_height)
    .font_family(style.font.clone())
    .text_size(style.size)
    .line_height(style.line_height)
    .child(half(Side::Before, before, changed, style))
    .child(
      half(Side::After, after, changed, style)
        .border_l_1()
        .border_color(style.colors.border),
    )
}

fn half(side: Side, line: Option<DiffLine>, changed: bool, style: &DiffStyle) -> Div {
  let colors = style.colors;
  let half = div()
    .flex_1()
    .flex_basis(px(0.0))
    .min_w_0()
    .h_full()
    .flex()
    .overflow_hidden();
  let Some(line) = line else {
    return half.bg(colors.surface_sunken);
  };
  let (color, sign, scroll) = match side {
    Side::Before => (colors.git_deleted, "-", style.scroll[0]),
    Side::After => (colors.git_added, "+", style.scroll[1]),
  };
  let text = line_text(line.text, line.changed.filter(|_| changed), color);
  half
    .when(changed, |half| half.bg(color.opacity(LINE_TINT)))
    .child(
      div()
        .flex_none()
        .w(style.gutter)
        .flex()
        .justify_end()
        .gap(px(GUTTER_GAP))
        .pr(px(GUTTER_GAP))
        .text_color(colors.text_muted)
        .child(line.number.to_string())
        .child(
          div()
            .w(style.size)
            .flex_none()
            .text_color(color)
            .child(if changed { sign } else { " " }),
        ),
    )
    .child(
      div().flex_1().min_w_0().overflow_hidden().child(
        div()
          .ml(-scroll)
          .whitespace_nowrap()
          .text_color(colors.text)
          .child(text),
      ),
    )
}

fn line_text(text: SharedString, changed: Option<Range<usize>>, color: Hsla) -> StyledText {
  let styled = StyledText::new(text);
  match changed {
    Some(part) if !part.is_empty() => styled.with_highlights([(
      part,
      HighlightStyle {
        background_color: Some(color.opacity(PART_TINT)),
        ..HighlightStyle::default()
      },
    )]),
    _ => styled,
  }
}

/// How wide the gutter is for numbers of `digits` digits, given the width of one character of the
/// diff's font.
pub fn gutter_width(digits: usize, char_width: Pixels, size: Pixels) -> Pixels {
  // The number, a gap, the sign and the space after it, as `half` lays them out.
  char_width * digits as f32 + size + px(GUTTER_GAP * 2.0)
}

/// The width of one character of a monospace font, for laying out its text.
pub fn char_width(font: SharedString, size: Pixels, window: &Window) -> Pixels {
  let font_id = window.text_system().resolve_font(&gpui::font(font));
  let advance = window.text_system().advance(font_id, size, 'm');
  advance.map_or(size * 0.6, |advance| advance.width)
}
