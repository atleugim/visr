//! The parts every menu and list that opens over the window shares.

use gpui::{AnyElement, Div, Hsla, SharedString, Stateful, div, prelude::*, px};

use crate::colors::{Colors, glass};
use crate::states::HoverFill;
use crate::tokens::{MENU_ITEM_HEIGHT, RADIUS_LG, RADIUS_MD, TEXT_BASE};

/// Opacity of an item that can't be used now.
const DISABLED_OPACITY: f32 = 0.5;
/// How far a menu travels as it opens or closes.
const POPUP_TRAVEL: f32 = 4.0;
/// The room between a menu's edge and its items.
const PANEL_PADDING: f32 = 6.0;

/// The colors a menu's rows and separators draw with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuColors {
  /// The line between groups of items.
  pub separator: Hsla,
  /// The background of an enabled item under the pointer.
  pub hover_background: Hsla,
  /// The background of an enabled item while it is pressed.
  pub pressed_background: Hsla,
}

/// Which side of its opener a menu shows on, so it comes from there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupSide {
  Above,
  Below,
}

/// The raised card a menu's items sit on, its background `opacity` opaque: less than 1 in a
/// see-through window.
/// The caller sets its width.
pub fn menu_panel(opacity: f32, colors: Colors) -> Div {
  div()
    .p(px(PANEL_PADDING))
    .rounded(px(RADIUS_LG))
    .border_1()
    .border_color(colors.border_input)
    .bg(glass(colors.surface_raised, opacity))
    // A shadow is painted under the whole card too, so it would darken a see-through one.
    .when(opacity >= 1.0, |panel| panel.shadow_lg())
    .text_size(px(TEXT_BASE))
    .text_color(colors.text)
    .occlude()
}

/// Draws `panel` as far open as `shown` says, from 0 to 1. GPUI can't scale an element, so it
/// slides out of its opener as it fades. While it is `closing` it takes no more clicks.
pub fn popup(panel: impl IntoElement, shown: f32, closing: bool, side: PopupSide) -> Div {
  let away = POPUP_TRAVEL * (1.0 - shown);
  div()
    .relative()
    .top(px(match side {
      PopupSide::Above => away,
      PopupSide::Below => -away,
    }))
    .opacity(shown)
    .child(panel)
    .when(closing, |popup| {
      popup.child(div().absolute().inset_0().occlude())
    })
}

/// A thin line between groups of items.
pub fn menu_separator(colors: MenuColors) -> Div {
  div()
    .h(px(1.0))
    .flex_none()
    .mx_neg_1()
    .my_1()
    .bg(colors.separator)
}

fn menu_row(id: &str, enabled: bool, colors: MenuColors) -> Stateful<Div> {
  div()
    .id(SharedString::from(format!("menu-{id}")))
    .relative()
    .px_2()
    .h(px(MENU_ITEM_HEIGHT))
    .flex_none()
    .rounded(px(RADIUS_MD))
    .flex()
    .items_center()
    .justify_between()
    .gap_4()
    .when(enabled, |item| {
      item
        .cursor_pointer()
        // The keyboard moves through the items that can be used, and Enter clicks one.
        .tab_index(0)
        .focus_visible(move |item| item.bg(colors.hover_background))
        .child(HoverFill::color(
          colors.hover_background,
          colors.pressed_background,
          px(RADIUS_MD),
        ))
    })
    .when(!enabled, |item| item.opacity(DISABLED_OPACITY))
}

/// An item with a label, which ends in an ellipsis when it is too long for the menu. The caller adds
/// the click.
pub fn menu_item(id: &str, label: &str, enabled: bool, colors: MenuColors) -> Stateful<Div> {
  menu_row(id, enabled, colors).child(div().flex_1().min_w_0().truncate().child(label.to_string()))
}

/// A [`menu_item`] with an icon before its label.
pub fn menu_item_icon(
  id: &str,
  icon: AnyElement,
  label: &str,
  enabled: bool,
  colors: MenuColors,
) -> Stateful<Div> {
  menu_row(id, enabled, colors).child(
    div()
      .flex_1()
      .min_w_0()
      .flex()
      .items_center()
      .gap_2()
      .child(icon)
      .child(div().min_w_0().truncate().child(label.to_string())),
  )
}
