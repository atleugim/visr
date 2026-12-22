//! The text styles: every piece of text in the chrome that isn't inside a control uses one.

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};

use crate::colors::Colors;
use crate::tokens::{TEXT_BASE, TEXT_SM, TEXT_XL, TEXT_XS};

/// The one title of a window or a screen.
pub fn title(text: impl Into<SharedString>) -> Div {
  div()
    .text_size(px(TEXT_XL))
    .font_weight(FontWeight::SEMIBOLD)
    .child(text.into())
}

/// The name of a part of a screen.
pub fn heading(text: impl Into<SharedString>) -> Div {
  div()
    .text_size(px(TEXT_BASE))
    .font_weight(FontWeight::SEMIBOLD)
    .child(text.into())
}

/// The name over a list, as the sidebar's and the panels'.
pub fn group_label(text: impl Into<SharedString>, colors: Colors) -> Div {
  div()
    .text_size(px(TEXT_SM))
    .font_weight(FontWeight::MEDIUM)
    .text_color(colors.text_muted)
    .child(text.into())
}

/// A sentence that explains or reports something, quieter than what it is about.
pub fn note(text: impl Into<SharedString>, colors: Colors) -> Div {
  div()
    .text_size(px(TEXT_SM))
    .text_color(colors.text_muted)
    .child(text.into())
}

/// A small detail beside something, such as a folder or a version.
pub fn caption(text: impl Into<SharedString>, colors: Colors) -> Div {
  div()
    .text_size(px(TEXT_XS))
    .text_color(colors.text_muted)
    .child(text.into())
}
