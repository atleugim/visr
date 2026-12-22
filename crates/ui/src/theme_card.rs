//! A theme as a small picture of itself, to pick it from a list of them.

use gpui::{
  App, ClickEvent, Div, ElementId, FocusHandle, Hsla, IntoElement, MouseButton, RenderOnce,
  SharedString, Window, div, prelude::*, px,
};
use theme::Theme;

use crate::colors::{Colors, hsla};
use crate::motion;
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
/// The padding and gap inside the preview, before scaling.
const PREVIEW_SPACE: f32 = 8.0;
/// Reserve the full height so shrinking the preview does not move its label or neighbors.
const PREVIEW_HEIGHT: f32 = SAMPLE_HEIGHT + DOT_SIZE + 3.0 * PREVIEW_SPACE + 2.0;
const PRESSED_SCALE: f32 = 0.96;

/// What a card shows.
pub struct ThemeCard<'a> {
  pub name: SharedString,
  pub theme: &'a Theme,
  pub selected: bool,
}

/// The card with its theme's name under it. Holding it shrinks the preview, not its hitbox.
pub fn theme_card(
  id: impl Into<ElementId>,
  card: ThemeCard<'_>,
  handle: &FocusHandle,
  colors: Colors,
  on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
  let ThemeCard {
    name,
    theme,
    selected,
  } = card;
  let accent = hsla(theme.ui.button_primary);
  PressableCard {
    id: id.into(),
    handle: handle.clone(),
    name,
    accent,
    selected,
    colors,
    theme: theme.clone(),
    on_click,
  }
}

/// The rendered face and activation handler for a theme card.
#[derive(IntoElement)]
struct PressableCard<F: Fn(&ClickEvent, &mut Window, &mut App) + 'static> {
  id: ElementId,
  handle: FocusHandle,
  name: SharedString,
  accent: Hsla,
  selected: bool,
  colors: Colors,
  theme: Theme,
  on_click: F,
}

impl<F: Fn(&ClickEvent, &mut Window, &mut App) + 'static> RenderOnce for PressableCard<F> {
  fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let Self {
      id,
      handle,
      name,
      accent,
      selected,
      colors,
      theme,
      on_click,
    } = self;
    let state = window.use_keyed_state((id.clone(), "pressed"), cx, |_, _| false);
    if *state.read(cx) && !window.is_window_active() {
      state.update(cx, |pressed, _| *pressed = false);
    }
    let target = if *state.read(cx) && !motion::duration().is_zero() {
      PRESSED_SCALE
    } else {
      1.0
    };
    let scale = motion::animated((id.clone(), "scale"), target, window, cx);
    let mouse_down = state.clone();
    div()
      .id(id)
      .group("theme-card")
      .track_focus(&handle)
      .w(px(CARD_WIDTH))
      .flex_none()
      .flex()
      .flex_col()
      .gap_2()
      .cursor_pointer()
      .on_mouse_down(MouseButton::Left, move |_, window, cx| {
        mouse_down.update(cx, |pressed, _| *pressed = true);
        window.refresh();
      })
      .capture_any_mouse_up(move |event, window, cx| {
        if event.button == MouseButton::Left && *state.read(cx) {
          state.update(cx, |pressed, _| *pressed = false);
          window.refresh();
        }
      })
      .on_click(on_click)
      .child(
        div()
          .h(px(PREVIEW_HEIGHT))
          .flex()
          .items_center()
          .justify_center()
          .child(
            div()
              .relative()
              .child(preview(&theme, accent, scale))
              .children(selected_ring(selected, RADIUS_LG, accent))
              .children(control_ring(
                focus_visible(&handle, window),
                RADIUS_LG,
                FOCUS_OFFSET,
                colors,
              )),
          ),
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
}

/// The terminal's text, its selection and the accent over the terminal's background, then the
/// eight normal ANSI colors.
fn preview(theme: &Theme, accent: Hsla, scale: f32) -> Div {
  let scaled = |length| px(length * scale);
  let (ui, terminal) = (&theme.ui, &theme.terminal);
  let background = hsla(terminal.background);
  let sample = || {
    div()
      .h(scaled(SAMPLE_HEIGHT))
      .flex()
      .items_center()
      .justify_center()
      .rounded(scaled(RADIUS_SM))
  };
  let samples = div()
    .flex()
    .items_center()
    .justify_between()
    .text_color(hsla(terminal.foreground))
    .child(sample().text_size(scaled(TEXT_XL)).child("Aa"))
    .child(
      div()
        .flex()
        .gap(scaled(PREVIEW_SPACE))
        .child(
          sample()
            .px(scaled(PREVIEW_SPACE / 2.0))
            .bg(hsla(terminal.selection))
            .text_size(scaled(TEXT_BASE))
            .child("~/"),
        )
        .child(
          sample()
            .w(scaled(CURSOR_WIDTH))
            .items_end()
            .pb(scaled(PREVIEW_SPACE / 2.0))
            .bg(accent)
            .child(
              div()
                .w(scaled(CURSOR_WIDTH / 2.0))
                .h(scaled(2.0))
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
          .size(scaled(DOT_SIZE))
          .flex_none()
          .rounded_full()
          .border(scaled(2.0))
          .border_color(background)
          .bg(hsla(*color))
          .when(index > 0, |dot| dot.mr(scaled(-DOT_OVERLAP)))
      }),
  );
  div()
    .flex()
    .flex_col()
    .gap(scaled(PREVIEW_SPACE))
    .w(scaled(CARD_WIDTH))
    .h(scaled(PREVIEW_HEIGHT))
    .p(scaled(PREVIEW_SPACE))
    .rounded(scaled(RADIUS_LG))
    .border(scaled(1.0))
    .border_color(accent)
    .bg(background)
    .child(samples)
    .child(dots)
}
