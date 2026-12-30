//! Solar Linear icons for Visr's controls, bundled as SVGs so drawing never needs disk I/O.

use gpui::{
  AnyElement, Axis, Div, Hsla, IntoElement, SharedString, Svg, Transformation, div, img,
  prelude::*, px, size, svg,
};

use crate::colors::Colors;
use crate::tokens::{ICON_BOX, RADIUS_SM};

/// The transparent margin around an app icon's tile and the radius of the tile's corners, as parts
/// of the picture's side. Both are Apple's icon grid, which `scripts/icons.sh` draws on.
const APP_ICON_MARGIN: f32 = 100.0 / 1024.0;
const APP_ICON_RADIUS: f32 = 185.0 / 1024.0;

macro_rules! solar_icons {
  ($($icon:ident => $name:literal),+ $(,)?) => {
    $(pub const $icon: &str = concat!("icons/solar/", $name, ".svg");)+
    const SOLAR: &[(&str, &[u8])] = &[$((
      $icon,
      include_bytes!(concat!("../assets/icons/solar/", $name, ".svg")),
    )),+];
  };
}

solar_icons! {
  ICON_ADD => "add",
  ICON_APPEARANCE => "palette",
  ICON_BLOCKED => "danger-circle",
  ICON_CHEVRON_DOWN => "alt-arrow-down",
  ICON_CHEVRON_RIGHT => "alt-arrow-right",
  ICON_CHECK => "check",
  ICON_CLOSE => "close",
  ICON_DONE => "check-circle",
  ICON_ELLIPSIS => "menu-dots",
  ICON_ENDED => "stop-circle",
  ICON_EXPAND => "full-screen",
  ICON_FOLDER => "folder",
  ICON_FOLDER_OPENED => "folder-open",
  ICON_GRAPH => "workflow",
  ICON_IDLE => "pause-circle",
  ICON_INFO => "info-circle",
  ICON_KEYBOARD => "keyboard",
  ICON_NOTIFICATIONS => "bell",
  ICON_REMOVE => "minus",
  ICON_RESTORE => "quit-full-screen",
  ICON_SELECT => "chevrons-up-down",
  ICON_SETTINGS => "settings",
  ICON_SIDEBAR => "panel-left",
  ICON_SOURCE_CONTROL => "git-branch",
  ICON_SPLIT_HORIZONTAL => "columns-2",
  ICON_SPLIT_VERTICAL => "rows-2",
  ICON_TERMINAL => "programming",
  ICON_UPDATES => "refresh",
  ICON_WORKING => "loader",
}

/// A filled circle. A status dot that moves is drawn with it, as only an SVG can move without
/// drawing its view again.
pub const ICON_DOT: &str = "icons/dot.svg";
const DOT_SVG: &[u8] =
  br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="8"/></svg>"#;

/// Loads one of Visr's own shapes, such as [`ICON_DOT`], by the path GPUI uses to cache it.
pub fn shape(path: &str) -> Option<&'static [u8]> {
  (path == ICON_DOT).then_some(DOT_SVG)
}

/// Loads a Solar icon by the path GPUI uses to cache it.
pub fn solar(path: &str) -> Option<&'static [u8]> {
  SOLAR
    .iter()
    .find(|(known, _)| *known == path)
    .map(|(_, svg)| *svg)
}

/// The sizes of interface icons. Their hit targets and shared boxes stay the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconSize {
  Tiny,
  Small,
  Base,
}

impl IconSize {
  pub(crate) fn pixels(self) -> f32 {
    match self {
      Self::Tiny => 12.0,
      Self::Small => 14.0,
      Self::Base => 16.0,
    }
  }
}

/// Draws a Solar icon in the shared icon box, tinted for the control's state.
pub fn icon(path: impl Into<SharedString>, color: Hsla, size: IconSize) -> Div {
  icon_box().child(small_icon(path, color, size))
}

fn icon_box() -> Div {
  div()
    .size(px(ICON_BOX))
    .flex_none()
    .flex()
    .items_center()
    .justify_center()
}

/// Draws a Solar icon in a smaller spot, such as a sidebar tile or a tree chevron.
pub fn small_icon(path: impl Into<SharedString>, color: Hsla, size: IconSize) -> Svg {
  svg()
    .path(path.into())
    .size(px(size.pixels()))
    .flex_none()
    .text_color(color)
}

/// An app's own icon in a square of `size`, with an edge around its tile so a white one shows on a
/// white surface.
pub fn app_icon(path: &'static str, size: f32, colors: Colors) -> Div {
  div()
    .relative()
    .flex_none()
    .size(px(size))
    .child(img(path).size_full())
    .child(
      div()
        .absolute()
        .inset(px(size * APP_ICON_MARGIN))
        .rounded(px(size * APP_ICON_RADIUS))
        .border_1()
        .border_color(colors.border_input),
    )
}

/// Shows the two panes a split will make.
pub fn split_icon(axis: Axis, color: Hsla) -> AnyElement {
  let path = match axis {
    Axis::Horizontal => ICON_SPLIT_HORIZONTAL,
    Axis::Vertical => ICON_SPLIT_VERTICAL,
  };
  icon(path, color, IconSize::Small).into_any_element()
}

/// The panel on the window's right: the sidebar's icon, mirrored.
pub fn panel_icon(color: Hsla) -> AnyElement {
  let mirrored = small_icon(ICON_SIDEBAR, color, IconSize::Small)
    .with_transformation(Transformation::scale(size(-1.0, 1.0)));
  icon_box().child(mirrored).into_any_element()
}

/// The colors of a shell's icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellColors {
  pub background: Hsla,
  pub text: Hsla,
}

/// The terminal icon on a small tile.
pub fn shell_icon(colors: ShellColors) -> impl IntoElement {
  div()
    .size(px(ICON_BOX))
    .flex_none()
    .flex()
    .items_center()
    .justify_center()
    .rounded(px(RADIUS_SM))
    .bg(colors.background)
    .child(small_icon(ICON_TERMINAL, colors.text, IconSize::Small))
}

/// The colors of a stack icon: the shell in front, the accent of the one behind it, and the
/// outline that separates them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackColors {
  pub shell: ShellColors,
  pub behind: Hsla,
  pub outline: Hsla,
}

/// Two shells, one behind the other: a tab split into several panes.
pub fn stack_icon(colors: StackColors) -> AnyElement {
  let layer = || {
    div()
      .absolute()
      .size(px(15.0))
      .rounded(px(RADIUS_SM))
      .border_1()
      .border_color(colors.outline)
  };
  div()
    .relative()
    .size(px(ICON_BOX))
    .flex_none()
    .child(layer().top_0().right_0().bg(colors.behind))
    .child(
      layer()
        .bottom_0()
        .left_0()
        .bg(colors.shell.background)
        .flex()
        .items_center()
        .justify_center()
        .child(small_icon(ICON_TERMINAL, colors.shell.text, IconSize::Tiny)),
    )
    .into_any_element()
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn icon_sizes_fit_the_shared_box() {
    assert_eq!(IconSize::Tiny.pixels(), 12.0);
    assert_eq!(IconSize::Small.pixels(), 14.0);
    assert_eq!(IconSize::Base.pixels(), 16.0);
    assert!(IconSize::Base.pixels() <= ICON_BOX);
  }

  #[test]
  fn every_bundled_solar_icon_rasterizes_to_visible_pixels() {
    let renderer = gpui::SvgRenderer::new(std::sync::Arc::new(()));
    for (path, bytes) in SOLAR {
      let image = renderer.render_single_frame(bytes, 1.0).expect(path);
      let pixels = image.as_bytes(0).expect("first frame");
      assert!(
        pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0),
        "{path}"
      );
    }
  }
}
