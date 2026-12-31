//! News of a session in a card over the window: its status, what happened and where.

use gpui::{
  App, ClickEvent, Div, ElementId, FocusHandle, FontWeight, MouseButton, SharedString, Stateful,
  Window, div, prelude::*, px,
};

use crate::button::icon_button;
use crate::colors::Colors;
use crate::icons::{ICON_CLOSE, IconSize, icon};
use crate::states::{HoverFill, control_ring, focus_visible};
use crate::status::{StatusMark, status_icon};
use crate::tokens::{RADIUS_MD, RADIUS_XL, TEXT_BASE, TEXT_LG};
use crate::tooltip::tooltip;

const WIDTH: f32 = 340.0;
const STATUS_SIZE: f32 = 18.0;

/// What a card says.
#[derive(Debug, Clone)]
pub struct NoticeCard {
  pub mark: StatusMark,
  /// What happened, as in "Claude needs you".
  pub title: SharedString,
  /// Which session it is about, on a quieter second line.
  pub details: SharedString,
  /// The keyboard's place on the card, where Enter opens the session.
  pub focus: FocusHandle,
  /// Its place on the close button.
  pub close_focus: FocusHandle,
}

/// The card, with its close button. The caller places it and adds the click that opens the
/// session, which a click on the close button never reaches.
pub fn notice_card(
  id: impl Into<ElementId>,
  card: NoticeCard,
  colors: Colors,
  window: &Window,
  on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
  let border = if card.mark == StatusMark::NeedsYou {
    colors.status_blocked
  } else {
    colors.border_input
  };
  let text = div()
    .flex_1()
    .min_w_0()
    .child(
      div()
        .truncate()
        .text_size(px(TEXT_LG))
        .font_weight(FontWeight::SEMIBOLD)
        .child(card.title),
    )
    .child(
      // GPUI can't tell whether the line was cut, so the tooltip always has it in full.
      div()
        .id("details")
        .truncate()
        .text_size(px(TEXT_BASE))
        .text_color(colors.text_muted)
        .tooltip(tooltip(card.details.clone()))
        .child(card.details),
    );
  let close_ring = control_ring(
    focus_visible(&card.close_focus, window),
    RADIUS_MD,
    -2.0,
    colors,
  );
  let close = icon_button("dismiss", colors)
    .track_focus(&card.close_focus)
    .flex_none()
    .children(close_ring)
    .tooltip(tooltip("Dismiss"))
    .child(icon(ICON_CLOSE, colors.text_muted, IconSize::Small))
    .on_click(move |event, window, cx| {
      cx.stop_propagation();
      on_close(event, window, cx);
    });
  // The ring sits on the border, which is outside the box it is placed in.
  let ring = control_ring(
    focus_visible(&card.focus, window),
    RADIUS_XL - 1.0,
    0.0,
    colors,
  );
  div()
    .id(id)
    .track_focus(&card.focus)
    // A click leaves the keyboard with the terminal.
    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
    .relative()
    .w(px(WIDTH))
    .flex()
    .items_center()
    .gap_3()
    .pl_4()
    .pr_3()
    .py_3()
    .rounded(px(RADIUS_XL))
    .border_1()
    .border_color(border)
    .bg(colors.surface_raised)
    .shadow_lg()
    .text_color(colors.text)
    .occlude()
    .cursor_pointer()
    .child(HoverFill::color(
      colors.surface_raised_hover,
      colors.surface_active,
      px(RADIUS_XL - 1.0),
    ))
    .child(status_icon(card.mark, STATUS_SIZE, colors))
    .child(text)
    .child(close)
    .children(ring)
}
