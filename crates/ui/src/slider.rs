//! The slider: a track with a thumb, set by dragging, clicking or the arrow keys.

use std::ops::RangeInclusive;
use std::rc::Rc;

use gpui::{
  App, ElementId, FocusHandle, IntoElement, KeyDownEvent, RenderOnce, Window, div, prelude::*, px,
  relative,
};

use crate::colors::Colors;
use crate::drag::drag_surface;
use crate::tokens::MIN_HIT_HEIGHT;

/// How thick the bar is.
const TRACK_HEIGHT: f32 = 4.0;
/// The thumb's diameter.
const THUMB_SIZE: f32 = 14.0;
/// The thumb's edge while the slider is focused.
const FOCUS_RING_WIDTH: f32 = 2.0;

/// What the component calls with its new value.
type ChangeHandler = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// A horizontal slider over `range`, in multiples of `step`. Dragging or clicking the track and
/// the left and right (or down and up) arrow keys call `on_change` with the new value. It holds no
/// state: the caller passes the current `value` back in on every frame.
///
/// Give it the caller-owned [`FocusHandle`] with [`Slider::track_focus`] to make it reachable from
/// the keyboard: it shows a ring around the thumb while focused, and pressing the track focuses it.
#[derive(IntoElement)]
pub struct Slider {
  id: ElementId,
  value: f32,
  range: RangeInclusive<f32>,
  step: f32,
  on_change: ChangeHandler,
  focus_handle: Option<FocusHandle>,
}

impl Slider {
  pub fn new(
    id: impl Into<ElementId>,
    value: f32,
    range: RangeInclusive<f32>,
    step: f32,
    on_change: impl Fn(f32, &mut Window, &mut App) + 'static,
  ) -> Self {
    Self {
      id: id.into(),
      value,
      range,
      step,
      on_change: Rc::new(on_change),
      focus_handle: None,
    }
  }

  pub fn track_focus(mut self, focus_handle: &FocusHandle) -> Self {
    self.focus_handle = Some(focus_handle.clone());
    self
  }
}

impl RenderOnce for Slider {
  fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = Colors::active(cx);
    let (start, end) = (*self.range.start(), *self.range.end());
    let fraction = if end > start {
      ((self.value - start) / (end - start)).clamp(0.0, 1.0)
    } else {
      0.0
    };
    let focused = self
      .focus_handle
      .as_ref()
      .is_some_and(|handle| handle.is_focused(window));
    let surface = {
      let (on_change, range, step) = (self.on_change.clone(), self.range.clone(), self.step);
      let focus_handle = self.focus_handle.clone();
      drag_surface(
        (self.id.clone(), "drag"),
        window,
        cx,
        move |position, bounds, window, cx| {
          if let Some(handle) = focus_handle
            .as_ref()
            .filter(|handle| !handle.is_focused(window))
          {
            window.focus(handle, cx);
          }
          let x = f32::from(position.x - bounds.origin.x);
          on_change(
            value_at(x, f32::from(bounds.size.width), range.clone(), step),
            window,
            cx,
          );
        },
      )
    };
    let (on_change, range, step, value) = (self.on_change, self.range, self.step, self.value);
    let centered = |size: f32| px((MIN_HIT_HEIGHT - size) / 2.0);
    div()
      .id(self.id)
      .group("slider")
      .when_some(self.focus_handle, |slider, handle| {
        slider.track_focus(&handle)
      })
      .on_key_down(move |event: &KeyDownEvent, window, cx| {
        let direction = match event.keystroke.key.as_str() {
          "left" | "down" => -1.0,
          "right" | "up" => 1.0,
          _ => return,
        };
        cx.stop_propagation();
        let moved = (value + direction * step).clamp(*range.start(), *range.end());
        on_change(moved, window, cx);
      })
      .w_full()
      .h(px(MIN_HIT_HEIGHT))
      .px(px(THUMB_SIZE / 2.0))
      .child(
        div()
          .relative()
          .size_full()
          .child(
            div()
              .absolute()
              .top(centered(TRACK_HEIGHT))
              .w_full()
              .h(px(TRACK_HEIGHT))
              .rounded_full()
              .bg(colors.surface_active),
          )
          .child(
            div()
              .absolute()
              .top(centered(TRACK_HEIGHT))
              .w(relative(fraction))
              .h(px(TRACK_HEIGHT))
              .rounded_full()
              .bg(colors.button_primary),
          )
          .child(
            div()
              .absolute()
              .top(centered(THUMB_SIZE))
              .left(relative(fraction))
              .ml(px(-THUMB_SIZE / 2.0))
              .size(px(THUMB_SIZE))
              .rounded_full()
              .border(px(FOCUS_RING_WIDTH))
              .border_color(if focused {
                colors.border_focused
              } else {
                colors.text
              })
              .bg(colors.text)
              .id("thumb")
              .group_hover("slider", |thumb| thumb.bg(colors.text_secondary))
              .active(|thumb| thumb.bg(colors.text_muted)),
          )
          .child(surface),
      )
  }
}

/// The value `x` pixels along a track `width` pixels wide, clamped to `range` and snapped to
/// multiples of `step` from its start.
pub fn value_at(x: f32, width: f32, range: RangeInclusive<f32>, step: f32) -> f32 {
  let (start, end) = (*range.start(), *range.end());
  if width <= 0.0 || step <= 0.0 {
    return start;
  }
  let raw = start + (x / width).clamp(0.0, 1.0) * (end - start);
  let snapped = start + ((raw - start) / step).round() * step;
  snapped.clamp(start, end)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn value_at_clamps_and_snaps() {
    assert_eq!(value_at(-5., 100., -1.0..=1.0, 0.05), -1.0);
    assert_eq!(value_at(500., 100., -1.0..=1.0, 0.05), 1.0);
    assert_eq!(value_at(50., 100., -1.0..=1.0, 0.05), 0.0);
    assert_eq!(value_at(51., 100., -1.0..=1.0, 0.05), 0.0);
  }
}
