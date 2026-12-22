//! A theme as a small picture of itself, to pick it from a list of them.

use gpui::{Div, ElementId, FocusHandle, SharedString, Stateful, Window, div, prelude::*, px};
use theme::Theme;

use crate::colors::{Colors, hsla};
use crate::states::{control_ring, focus_visible, selected_ring};
use crate::tokens::{RADIUS_LG, RADIUS_SM, TEXT_BASE, TEXT_XL, TEXT_XS};

/// The width of a card, wide enough for the longest built-in name.
const CARD_WIDTH: f32 = 120.0;
/// The height of the samples of text and accent.
const SAMPLE_HEIGHT: f32 = 24.0;
const CURSOR_WIDTH: f32 = 12.0;
/// An ANSI color's circle, with the edge that parts it from the one under it.
const DOT_SIZE: f32 = 16.0;
/// How much of a circle the one before it covers.
const DOT_OVERLAP: f32 = 4.0;
/// How far the keyboard's ring is from the card, so it shows around the picked one's.
const FOCUS_OFFSET: f32 = 5.0;
const PRESSED_OPACITY: f32 = 0.7;

/// What a card shows.
pub struct ThemeCard<'a> {
  pub name: SharedString,
  pub theme: &'a Theme,
  pub selected: bool,
}

/// The card with its theme's name under it. The caller adds the click.
pub fn theme_card(
  id: impl Into<ElementId>,
  card: ThemeCard<'_>,
  handle: &FocusHandle,
  colors: Colors,
  window: &Window,
) -> Stateful<Div> {
  let ThemeCard {
    name,
    theme,
    selected,
  } = card;
  div()
    .id(id)
    .group("theme-card")
    .track_focus(handle)
    .w(px(CARD_WIDTH))
    .flex_none()
    .flex()
    .flex_col()
    .gap_2()
    .cursor_pointer()
    .active(|card| card.opacity(PRESSED_OPACITY))
    .child(
      div()
        .relative()
        .child(preview(theme, colors))
        .children(selected_ring(selected, RADIUS_LG, colors))
        .children(control_ring(
          focus_visible(handle, window),
          RADIUS_LG,
          FOCUS_OFFSET,
          colors,
        )),
    )
    .child(
      div()
        .truncate()
        .text_center()
        .text_size(px(TEXT_XS))
        .text_color(if selected {
          colors.text
        } else {
          colors.text_muted
        })
        .group_hover("theme-card", move |name| name.text_color(colors.text))
        .child(name),
    )
}

/// The terminal's text, its selection and the accent over the terminal's background, then the
/// eight normal ANSI colors.
fn preview(theme: &Theme, colors: Colors) -> Div {
  let (ui, terminal) = (&theme.ui, &theme.terminal);
  let background = hsla(terminal.background);
  let sample = || {
    div()
      .h(px(SAMPLE_HEIGHT))
      .flex()
      .items_center()
      .justify_center()
      .rounded(px(RADIUS_SM))
  };
  let samples = div()
    .flex()
    .items_center()
    .justify_between()
    .text_color(hsla(terminal.foreground))
    .child(sample().text_size(px(TEXT_XL)).child("Aa"))
    .child(
      div()
        .flex()
        .gap_2()
        .child(
          sample()
            .px_1()
            .bg(hsla(terminal.selection))
            .text_size(px(TEXT_BASE))
            .child("~/"),
        )
        .child(
          sample()
            .w(px(CURSOR_WIDTH))
            .items_end()
            .pb_1()
            .bg(hsla(ui.button_primary))
            .child(
              div()
                .w(px(CURSOR_WIDTH / 2.0))
                .h(px(2.0))
                .bg(hsla(ui.button_primary_text)),
            ),
        ),
    );
  // Laid out from the right, as what is drawn later covers what came before: each circle ends up
  // over the one to its right.
  let dots = div().flex().flex_row_reverse().justify_center().children(
    terminal.ansi[..8]
      .iter()
      .rev()
      .enumerate()
      .map(|(index, color)| {
        div()
          .size(px(DOT_SIZE))
          .flex_none()
          .rounded_full()
          .border_2()
          .border_color(background)
          .bg(hsla(*color))
          .when(index > 0, |dot| dot.mr(px(-DOT_OVERLAP)))
      }),
  );
  div()
    .flex()
    .flex_col()
    .gap_2()
    .p_2()
    .rounded(px(RADIUS_LG))
    .border_1()
    .border_color(colors.border_input)
    .group_hover("theme-card", move |card| {
      card.border_color(colors.border_focused)
    })
    .bg(background)
    .child(samples)
    .child(dots)
}
