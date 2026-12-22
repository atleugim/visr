//! The color picker: saturation/value square, hue strip and hex field.

use std::rc::Rc;

use gpui::{
  App, Bounds, ElementId, Entity, Hsla, IntoElement, Pixels, Point, RenderOnce, Window, div, hsla,
  linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use theme::Rgba;

use crate::colors::{self, Colors};
use crate::drag::drag_surface;
use crate::text_field::{TextField, field_frame};
use crate::tokens::{CONTROL_HEIGHT, ControlSize, MIN_HIT_HEIGHT, RADIUS_LG, RADIUS_MD, RADIUS_SM};

/// The height of the saturation/value square; it takes the width of its parent.
const SQUARE_HEIGHT: f32 = 128.0;
/// The thickness of the hue strip. Its hit target is `MIN_HIT_HEIGHT` tall around it.
const HUE_STRIP_HEIGHT: f32 = 12.0;
/// The width of the hue bar marker.
const HUE_MARKER_WIDTH: f32 = 4.0;
/// The diameter of the circle marking the picked point of the square.
const SQUARE_MARKER_SIZE: f32 = 12.0;
/// The gap between the picker's parts.
const GAP: f32 = 8.0;
/// Hue stops of the strip, in degrees: red through the primaries and back to red.
const HUE_STOPS: [f32; 7] = [0.0, 60.0, 120.0, 180.0, 240.0, 300.0, 360.0];

/// The side of a swatch beside a name.
const SWATCH_SIZE: f32 = 12.0;

/// One color as a small square with a thin edge, so a color close to what is behind it still shows.
pub fn swatch(color: Rgba, theme_colors: Colors) -> gpui::Div {
  div()
    .size(px(SWATCH_SIZE))
    .flex_none()
    .rounded(px(RADIUS_SM))
    .border_1()
    .border_color(theme_colors.border_input)
    .bg(colors::hsla(color))
}

/// What the component calls with its new value.
type ChangeHandler = Rc<dyn Fn(Rgba, &mut Window, &mut App)>;

/// A color picker: a saturation/value square, a hue strip and a hex field with a swatch of the
/// color. Dragging either surface calls `on_change` with the new color, keeping the alpha of
/// `color`. It holds no state: the caller passes the color back in on every frame.
///
/// The hex field is the caller's [`TextField`] entity, because a text field is stateful and the
/// caller owns what outlives a frame. The caller subscribes to its `FieldEvent::Submit`, reads the
/// color with [`parse_hex_input`] and calls `TextField::set_text` when the color changes by other
/// means. The square and the strip are pointer-only: the hex field is the keyboard path.
///
/// The hue of a gray or black is not stored in its color, so a drag on the strip over a gray
/// gives it full saturation, and the strip marker rests at red for a gray until it is dragged.
#[derive(IntoElement)]
pub struct ColorPicker {
  id: ElementId,
  color: Rgba,
  hex_field: Entity<TextField>,
  on_change: ChangeHandler,
}

impl ColorPicker {
  pub fn new(
    id: impl Into<ElementId>,
    color: Rgba,
    hex_field: Entity<TextField>,
    on_change: impl Fn(Rgba, &mut Window, &mut App) + 'static,
  ) -> Self {
    Self {
      id: id.into(),
      color,
      hex_field,
      on_change: Rc::new(on_change),
    }
  }
}

impl RenderOnce for ColorPicker {
  fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let theme_colors = Colors::active(cx);
    let (hue, saturation, value) = rgba_to_hsv(self.color);
    let alpha = self.color.a;
    let hex_focused = self.hex_field.read(cx).is_focused(window);
    let square = {
      let on_change = self.on_change.clone();
      drag_surface(
        (self.id.clone(), "square"),
        window,
        cx,
        move |position, bounds, window, cx| {
          let (x, y) = fractions(position, bounds);
          // A gray has no hue of its own, so the square paints from red until the strip is used.
          on_change(hsv_to_rgba(hue, x, 1.0 - y, alpha), window, cx);
        },
      )
    };
    let strip = {
      let on_change = self.on_change.clone();
      drag_surface(
        (self.id.clone(), "hue"),
        window,
        cx,
        move |position, bounds, window, cx| {
          let (x, _) = fractions(position, bounds);
          let saturation = if saturation == 0.0 { 1.0 } else { saturation };
          let value = if value == 0.0 { 1.0 } else { value };
          on_change(hsv_to_rgba(x * 360.0, saturation, value, alpha), window, cx);
        },
      )
    };
    let hue_color = hsv_to_hsla(hue, 1.0, 1.0);
    let marker_edge = gpui::white();
    div()
      .id(self.id)
      .flex()
      .flex_col()
      .gap(px(GAP))
      .child(
        div()
          .relative()
          .w_full()
          .h(px(SQUARE_HEIGHT))
          .rounded(px(RADIUS_MD))
          .overflow_hidden()
          .bg(hue_color)
          // Each layer is rounded itself: GPUI clips children to a rectangle, not to the curve.
          .child(
            div()
              .absolute()
              .size_full()
              .rounded(px(RADIUS_MD))
              .bg(linear_gradient(
                90.0,
                linear_color_stop(gpui::white(), 0.0),
                linear_color_stop(hsla(0.0, 0.0, 1.0, 0.0), 1.0),
              )),
          )
          .child(
            div()
              .absolute()
              .size_full()
              .rounded(px(RADIUS_MD))
              .bg(linear_gradient(
                180.0,
                linear_color_stop(hsla(0.0, 0.0, 0.0, 0.0), 0.0),
                linear_color_stop(gpui::black(), 1.0),
              )),
          )
          .child(
            div()
              .absolute()
              .left(relative(saturation))
              .top(relative(1.0 - value))
              .ml(px(-SQUARE_MARKER_SIZE / 2.0))
              .mt(px(-SQUARE_MARKER_SIZE / 2.0))
              .size(px(SQUARE_MARKER_SIZE))
              .rounded_full()
              .border(px(2.0))
              .border_color(marker_edge)
              .bg(colors::hsla(self.color)),
          )
          .child(square),
      )
      .child(
        div()
          .relative()
          .w_full()
          .h(px(MIN_HIT_HEIGHT))
          .child(
            div()
              .absolute()
              .top(px((MIN_HIT_HEIGHT - HUE_STRIP_HEIGHT) / 2.0))
              .w_full()
              .h(px(HUE_STRIP_HEIGHT))
              .rounded(px(RADIUS_SM))
              .overflow_hidden()
              .flex()
              .children(HUE_STOPS.windows(2).enumerate().map(|(index, pair)| {
                div()
                  .flex_1()
                  .h_full()
                  .when(index == 0, |part| part.rounded_l(px(RADIUS_SM)))
                  .when(index == HUE_STOPS.len() - 2, |part| {
                    part.rounded_r(px(RADIUS_SM))
                  })
                  .bg(linear_gradient(
                    90.0,
                    linear_color_stop(hsv_to_hsla(pair[0], 1.0, 1.0), 0.0),
                    linear_color_stop(hsv_to_hsla(pair[1], 1.0, 1.0), 1.0),
                  ))
              })),
          )
          .child(
            div()
              .absolute()
              .top(px((MIN_HIT_HEIGHT - HUE_STRIP_HEIGHT) / 2.0 - 2.0))
              .left(relative(hue / 360.0))
              .ml(px(-HUE_MARKER_WIDTH / 2.0))
              .w(px(HUE_MARKER_WIDTH))
              .h(px(HUE_STRIP_HEIGHT + 4.0))
              .rounded(px(2.0))
              .border(px(1.0))
              .border_color(theme_colors.border)
              .bg(marker_edge),
          )
          .child(strip),
      )
      .child(
        div()
          .flex()
          .items_center()
          .gap(px(GAP))
          .child(
            div()
              .flex_none()
              .size(px(CONTROL_HEIGHT))
              .rounded(px(RADIUS_LG))
              .border(px(1.0))
              .border_color(theme_colors.border_input)
              .bg(colors::hsla(self.color)),
          )
          .child(
            field_frame("hex", ControlSize::Base, hex_focused, theme_colors)
              .flex_1()
              .child(div().flex_1().h_full().py_2().child(self.hex_field)),
          ),
      )
  }
}

/// Where `position` falls inside `bounds`, as fractions from 0 to 1 across and down.
fn fractions(position: Point<Pixels>, bounds: Bounds<Pixels>) -> (f32, f32) {
  let across = f32::from(position.x - bounds.origin.x) / f32::from(bounds.size.width);
  let down = f32::from(position.y - bounds.origin.y) / f32::from(bounds.size.height);
  (across.clamp(0.0, 1.0), down.clamp(0.0, 1.0))
}

/// The opaque color at hue `h`, saturation `s` and value `v` as a GPUI color.
fn hsv_to_hsla(h: f32, s: f32, v: f32) -> Hsla {
  colors::hsla(hsv_to_rgba(h, s, v, u8::MAX))
}

/// Splits `c` into hue (degrees, 0 to 360), saturation and value (both 0 to 1). The alpha is not
/// part of the result: the picker passes it through unchanged.
pub fn rgba_to_hsv(c: Rgba) -> (f32, f32, f32) {
  let (r, g, b) = (
    f32::from(c.r) / 255.0,
    f32::from(c.g) / 255.0,
    f32::from(c.b) / 255.0,
  );
  let max = r.max(g).max(b);
  let delta = max - r.min(g).min(b);
  let hue = if delta == 0.0 {
    0.0
  } else if max == r {
    60.0 * ((g - b) / delta).rem_euclid(6.0)
  } else if max == g {
    60.0 * ((b - r) / delta + 2.0)
  } else {
    60.0 * ((r - g) / delta + 4.0)
  };
  let saturation = if max == 0.0 { 0.0 } else { delta / max };
  (hue, saturation, max)
}

/// The color at hue `h` (degrees), saturation `s` and value `v` (0 to 1), with alpha `a`.
pub fn hsv_to_rgba(h: f32, s: f32, v: f32, a: u8) -> Rgba {
  let chroma = v * s;
  let sector = h.rem_euclid(360.0) / 60.0;
  let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
  let (r, g, b) = match sector as u8 {
    0 => (chroma, second, 0.0),
    1 => (second, chroma, 0.0),
    2 => (0.0, chroma, second),
    3 => (0.0, second, chroma),
    4 => (second, 0.0, chroma),
    _ => (chroma, 0.0, second),
  };
  let floor = v - chroma;
  let byte = |channel: f32| ((channel + floor) * 255.0).round().clamp(0.0, 255.0) as u8;
  Rgba {
    r: byte(r),
    g: byte(g),
    b: byte(b),
    a,
  }
}

/// A color typed as hex: `rrggbb` or `rrggbbaa`, with or without a leading `#`.
pub fn parse_hex_input(text: &str) -> Option<Rgba> {
  let text = text.trim();
  let hex = text.strip_prefix('#').unwrap_or(text);
  if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
    return None;
  }
  let value = u32::from_str_radix(hex, 16).ok()?;
  let [r, g, b, a] = if hex.len() == 6 {
    let [_, r, g, b] = value.to_be_bytes();
    [r, g, b, u8::MAX]
  } else {
    value.to_be_bytes()
  };
  Some(Rgba { r, g, b, a })
}

#[cfg(test)]
mod tests {
  use super::*;

  fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    Rgba { r, g, b, a: 255 }
  }

  #[test]
  fn hsv_round_trips_primary_and_gray_colors() {
    for color in [
      rgb(255, 0, 0),
      rgb(0, 255, 0),
      rgb(0, 0, 255),
      rgb(0x80, 0x80, 0x80),
      rgb(0x14, 0x15, 0x16),
    ] {
      let (h, s, v) = rgba_to_hsv(color);
      assert_eq!(hsv_to_rgba(h, s, v, color.a), color);
    }
  }

  #[test]
  fn parse_hex_input_accepts_with_and_without_hash() {
    assert_eq!(parse_hex_input("#141516"), Some(rgb(0x14, 0x15, 0x16)));
    assert_eq!(parse_hex_input("141516"), Some(rgb(0x14, 0x15, 0x16)));
    assert_eq!(
      parse_hex_input(" #14151680 "),
      Some(Rgba {
        r: 0x14,
        g: 0x15,
        b: 0x16,
        a: 0x80
      })
    );
  }

  #[test]
  fn parse_hex_input_rejects_bad_text() {
    assert_eq!(parse_hex_input("#12"), None);
    assert_eq!(parse_hex_input("zzzzzz"), None);
    assert_eq!(parse_hex_input("#+12345"), None);
  }
}
