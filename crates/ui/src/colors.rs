//! The active theme as GPUI colors: the bridge from `theme` to what components draw with.

use std::ops::Range;

use gpui::{App, Global, Hsla, Rgba};

/// Every `[ui]` role of the active theme, named as in the theme file. Set once before the first
/// frame with [`install`] and read with [`Colors::active`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
  pub surface: Hsla,
  pub surface_hover: Hsla,
  pub surface_active: Hsla,
  pub surface_hover_strong: Hsla,
  pub surface_raised: Hsla,
  pub surface_raised_hover: Hsla,
  pub surface_sunken: Hsla,
  pub surface_input: Hsla,
  pub surface_error: Hsla,
  pub border: Hsla,
  pub border_input: Hsla,
  pub border_focused: Hsla,
  pub border_snapped: Hsla,
  pub text: Hsla,
  pub text_muted: Hsla,
  pub text_secondary: Hsla,
  pub text_link: Hsla,
  pub text_warning: Hsla,
  pub selection: Hsla,
  pub button_primary: Hsla,
  pub button_primary_text: Hsla,
  pub git_modified: Hsla,
  pub git_added: Hsla,
  pub git_deleted: Hsla,
  pub git_untracked: Hsla,
  pub git_conflict: Hsla,
  pub status_quiet: Hsla,
  pub status_working: Hsla,
  pub status_blocked: Hsla,
  pub status_done: Hsla,
  pub status_exited: Hsla,
}

impl Global for Colors {}

impl Colors {
  /// The installed colors. Panics if [`install`] has not run, which `main` does before any window.
  pub fn active(cx: &App) -> Self {
    *cx.global::<Self>()
  }

  /// The same colors for a see-through window: what marks a row or a button under the pointer or
  /// active is a faint tint, so it lets through as much as the surface it is on.
  pub fn see_through(self) -> Self {
    Self {
      surface_hover: tint(self.surface_hover, self.surface),
      surface_active: tint(self.surface_active, self.surface),
      surface_hover_strong: tint(self.surface_hover_strong, self.surface),
      surface_raised_hover: tint(self.surface_raised_hover, self.surface_raised),
      ..self
    }
  }

  fn from_theme(ui: &theme::UiColors) -> Self {
    Self {
      surface: hsla(ui.surface),
      surface_hover: hsla(ui.surface_hover),
      surface_active: hsla(ui.surface_active),
      surface_hover_strong: hsla(ui.surface_hover_strong),
      surface_raised: hsla(ui.surface_raised),
      surface_raised_hover: hsla(ui.surface_raised_hover),
      surface_sunken: hsla(ui.surface_sunken),
      surface_input: hsla(ui.surface_input),
      surface_error: hsla(ui.surface_error),
      border: hsla(ui.border),
      border_input: hsla(ui.border_input),
      border_focused: hsla(ui.border_focused),
      border_snapped: hsla(ui.border_snapped),
      text: hsla(ui.text),
      text_muted: hsla(ui.text_muted),
      text_secondary: hsla(ui.text_secondary),
      text_link: hsla(ui.text_link),
      text_warning: hsla(ui.text_warning),
      selection: hsla(ui.selection),
      button_primary: hsla(ui.button_primary),
      button_primary_text: hsla(ui.button_primary_text),
      git_modified: hsla(ui.git_modified),
      git_added: hsla(ui.git_added),
      git_deleted: hsla(ui.git_deleted),
      git_untracked: hsla(ui.git_untracked),
      git_conflict: hsla(ui.git_conflict),
      status_quiet: hsla(ui.status_quiet),
      status_working: hsla(ui.status_working),
      status_blocked: hsla(ui.status_blocked),
      status_done: hsla(ui.status_done),
      status_exited: hsla(ui.status_exited),
    }
  }
}

/// Makes `ui` the colors every component draws with. Call it before opening the first window.
pub fn install(ui: &theme::UiColors, cx: &mut App) {
  cx.set_global(Colors::from_theme(ui));
}

/// `color` made see-through enough to show a wallpaper or the desktop behind it: no more opaque
/// than `opacity`, nor than it already was. Used on the large surfaces that would otherwise hide
/// The color `t` of the way across `colors`, mixed in RGB so it never passes through a third hue.
pub(crate) fn mix(colors: Range<Hsla>, t: f32) -> Hsla {
  let (from, to) = (Rgba::from(colors.start), Rgba::from(colors.end));
  let lerp = |a: f32, b: f32| a + (b - a) * t;
  Hsla::from(Rgba {
    r: lerp(from.r, to.r),
    g: lerp(from.g, to.g),
    b: lerp(from.b, to.b),
    a: lerp(from.a, to.a),
  })
}

/// them; `GLASS_ALPHA` is the opacity over a wallpaper when the person sets none.
pub fn glass(color: Hsla, opacity: f32) -> Hsla {
  Hsla {
    a: color.a.min(opacity),
    ..color
  }
}

/// The most see-through color that looks like `color` over an opaque `surface`. When either is
/// already see-through `color` stays as it is, as what is behind them decides how they look.
fn tint(color: Hsla, surface: Hsla) -> Hsla {
  if color.a < 1.0 || surface.a < 1.0 {
    return color;
  }
  let (color, surface) = (Rgba::from(color), Rgba::from(surface));
  // How far a channel is from the surface, out of all it could move that way.
  let reach = |to: f32, from: f32| {
    if to > from {
      (to - from) / (1.0 - from)
    } else if to < from {
      (from - to) / from
    } else {
      0.0
    }
  };
  let a = reach(color.r, surface.r)
    .max(reach(color.g, surface.g))
    .max(reach(color.b, surface.b));
  if a == 0.0 {
    return gpui::transparent_black();
  }
  let channel = |to: f32, from: f32| (from + (to - from) / a).clamp(0.0, 1.0);
  Rgba {
    r: channel(color.r, surface.r),
    g: channel(color.g, surface.g),
    b: channel(color.b, surface.b),
    a,
  }
  .into()
}

/// How opaque the chrome (sidebar and side panel) is when the terminals are `terminal` opaque:
/// half way from them to fully opaque, so the chrome always reads as more solid than the panes.
pub fn chrome_opacity(terminal: f32) -> f32 {
  terminal + (1.0 - terminal) / 2.0
}

/// The opacity a layer needs over one of opacity `below` for the two together to show as `total`.
pub fn layer_opacity(below: f32, total: f32) -> f32 {
  if below >= 1.0 {
    return 0.0;
  }
  ((total - below) / (1.0 - below)).clamp(0.0, 1.0)
}

/// The layer that makes the wallpaper darker (`dim` above 0) or lighter (below 0), from -1 to 1.
/// It is a brightness shift on an image, not a theme role, so black and white live here and
/// nowhere else.
pub fn dim_overlay(dim: f32) -> Hsla {
  let lightness = if dim < 0.0 { 1.0 } else { 0.0 };
  Hsla {
    h: 0.0,
    s: 0.0,
    l: lightness,
    a: dim.abs(),
  }
}

/// A theme color as a GPUI color.
pub fn hsla(color: theme::Rgba) -> Hsla {
  Rgba {
    r: f32::from(color.r) / 255.0,
    g: f32::from(color.g) / 255.0,
    b: f32::from(color.b) / 255.0,
    a: f32::from(color.a) / 255.0,
  }
  .into()
}

#[cfg(test)]
mod tests {
  use gpui::hsla;

  use super::*;
  use crate::tokens::GLASS_ALPHA;

  #[test]
  fn glass_caps_alpha() {
    assert_eq!(glass(hsla(0., 0., 0., 1.), GLASS_ALPHA).a, GLASS_ALPHA);
  }

  #[test]
  fn glass_keeps_lower_alpha() {
    assert_eq!(glass(hsla(0., 0., 0., 0.3), GLASS_ALPHA).a, 0.3);
  }

  #[test]
  fn a_tint_looks_the_same_on_its_surface_and_lets_more_through() {
    for name in theme::builtin_names() {
      let ui = theme::builtin(name).expect("built-in exists").theme.ui;
      let solid = Colors::from_theme(&ui);
      let glass = solid.see_through();
      for (color, tint, surface) in [
        (solid.surface_hover, glass.surface_hover, solid.surface),
        (solid.surface_active, glass.surface_active, solid.surface),
        (
          solid.surface_hover_strong,
          glass.surface_hover_strong,
          solid.surface,
        ),
        (
          solid.surface_raised_hover,
          glass.surface_raised_hover,
          solid.surface_raised,
        ),
      ] {
        let (color, tint, surface) = (Rgba::from(color), Rgba::from(tint), Rgba::from(surface));
        assert!(tint.a < 0.4, "{name}: {}", tint.a);
        for (color, tint_channel, surface) in [
          (color.r, tint.r, surface.r),
          (color.g, tint.g, surface.g),
          (color.b, tint.b, surface.b),
        ] {
          let shown = surface * (1.0 - tint.a) + tint_channel * tint.a;
          assert!((shown - color).abs() < 0.005, "{name}: {shown} {color}");
        }
      }
    }
  }

  #[test]
  fn a_highlight_over_a_see_through_surface_stays_as_it_is() {
    let highlight = hsla(0., 0., 0.2, 1.);
    assert_eq!(tint(highlight, hsla(0., 0., 0., 0.5)), highlight);
  }

  #[test]
  fn chrome_is_always_more_opaque_than_the_terminals() {
    for terminal in [0.0, 0.3, 0.6, 0.99] {
      assert!(chrome_opacity(terminal) > terminal, "{terminal}");
    }
    assert_eq!(chrome_opacity(0.6), 0.8);
    assert_eq!(chrome_opacity(1.0), 1.0);
  }

  #[test]
  fn a_layer_over_another_adds_up_to_the_total() {
    let (below, total) = (0.6, 0.8);
    let layer = layer_opacity(below, total);
    let shown = 1.0 - (1.0 - below) * (1.0 - layer);
    assert!((shown - total).abs() < 1e-6, "{shown}");
    assert_eq!(layer_opacity(1.0, 1.0), 0.0);
  }

  #[test]
  fn dim_overlay_darkens_and_lightens() {
    assert_eq!(dim_overlay(0.4).l, 0.0);
    assert_eq!(dim_overlay(0.4).a, 0.4);
    assert_eq!(dim_overlay(-0.5).l, 1.0);
    assert_eq!(dim_overlay(-0.5).a, 0.5);
    assert_eq!(dim_overlay(0.0).a, 0.0);
  }
}
