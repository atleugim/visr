//! News of a session in a card over the window: its status, what happened and where.

use gpui::{
  App, ClickEvent, Div, ElementId, FontWeight, SharedString, Stateful, Window, div, prelude::*, px,
};

use crate::button::icon_button;
use crate::colors::Colors;
use crate::icons::{ICON_CLOSE, IconSize, icon};
use crate::status::{StatusMark, status_icon};
use crate::tokens::{RADIUS_LG, TEXT_SM, TEXT_XS};
use crate::tooltip::tooltip;

const WIDTH: f32 = 320.0;
const STATUS_SIZE: f32 = 18.0;

/// What a card says.
#[derive(Debug, Clone)]
pub struct NoticeCard {
  pub mark: StatusMark,
  /// What happened, as in "Claude needs you".
  pub title: SharedString,
  /// Which session it is about, on a quieter second line.
  pub details: SharedString,
}

/// The card, with its close button. The caller places it and adds the click that opens the
/// session, which a click on the close button never reaches.
pub fn notice_card(
  id: impl Into<ElementId>,
  card: NoticeCard,
  colors: Colors,
  on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
  let border = if card.mark == StatusMark::NeedsYou {
    colors.status_blocked
  } else {
    colors.border
  };
  let text = div()
    .flex_1()
    .min_w_0()
    .child(
      div()
        .truncate()
        .text_size(px(TEXT_SM))
        .font_weight(FontWeight::MEDIUM)
        .child(card.title),
    )
    .child(
      // GPUI can't tell whether the line was cut, so the tooltip always has it in full.
      div()
        .id("details")
        .truncate()
        .text_size(px(TEXT_XS))
        .text_color(colors.text_muted)
        .tooltip(tooltip(card.details.clone(), None))
        .child(card.details),
    );
  let close = icon_button("dismiss", colors)
    .flex_none()
    .tooltip(tooltip("Dismiss", None))
    .child(icon(ICON_CLOSE, colors.text_muted, IconSize::Small))
    .on_click(move |event, window, cx| {
      cx.stop_propagation();
      on_close(event, window, cx);
    });
  div()
    .id(id)
    .w(px(WIDTH))
    .flex()
    .items_center()
    .gap_3()
    .pl_3()
    .pr_2()
    .py_2()
    .rounded(px(RADIUS_LG))
    .border_1()
    .border_color(border)
    .bg(colors.surface_raised)
    .shadow_lg()
    .text_color(colors.text)
    .occlude()
    .cursor_pointer()
    .hover(move |card| card.bg(colors.surface_raised_hover))
    .active(move |card| card.bg(colors.surface_active))
    .child(status_icon(card.mark, STATUS_SIZE, colors))
    .child(text)
    .child(close)
}
