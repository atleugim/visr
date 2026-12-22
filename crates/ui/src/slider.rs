//! The slider: a track that fills up to a thumb, set by dragging, clicking or the arrow keys.

use std::ops::RangeInclusive;
use std::rc::Rc;

use gpui::{
  App, ElementId, FocusHandle, IntoElement, KeyDownEvent, RenderOnce, Window, div, prelude::*, px,
  relative,
};

use crate::colors::Colors;
use crate::drag::drag_surface;
use crate::states::{control_ring, focus_visible};
use crate::tokens::{MIN_HIT_HEIGHT, RADIUS_MD, RADIUS_SM};

/// The width of the thumb at the end of the filled part, and of the grip drawn on it.
const THUMB_WIDTH: f32 = 16.0;
const GRIP_WIDTH: f32 = 2.0;
const GRIP_OPACITY: f32 = 0.25;
/// The width of the track's edge.
const TRACK_BORDER: f32 = 1.0;
/// The room between the track's edge and the filled part.
const TRACK_PADDING: f32 = 2.0;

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
      .is_some_and(|handle| focus_visible(handle, window));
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
          let (x, width) = on_thumb_way(x, f32::from(bounds.size.width));
          on_change(value_at(x, width, range.clone(), step), window, cx);
        },
      )
    };
    let (on_change, range, step, value) = (self.on_change, self.range, self.step, self.value);
    div()
      .id(self.id)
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
      .relative()
      .w_full()
      .h(px(MIN_HIT_HEIGHT))
      .child(
        div()
          .size_full()
          .p(px(TRACK_PADDING))
          .rounded(px(RADIUS_MD))
          .border(px(TRACK_BORDER))
          .border_color(colors.border_input)
          .bg(colors.surface_sunken)
          .child(
            // As wide as the thumb's way, so the fill's share of it is the value's.
            div().size_full().pr(px(THUMB_WIDTH)).child(
              div().h_full().w(relative(fraction)).relative().child(
                div()
                  .absolute()
                  .top_0()
                  .bottom_0()
                  .left_0()
                  .right(px(-THUMB_WIDTH))
                  .flex()
                  .items_center()
                  .justify_end()
                  .pr(px((THUMB_WIDTH - GRIP_WIDTH) / 2.0))
                  .rounded(px(RADIUS_SM))
                  .border_1()
                  .border_color(colors.border_input)
                  .bg(colors.surface_hover)
                  .shadow_sm()
                  .child(
                    div()
                      .w(px(GRIP_WIDTH))
                      .h(relative(0.5))
                      .rounded_full()
                      .bg(colors.text.opacity(GRIP_OPACITY)),
                  ),
              ),
            ),
          ),
      )
      .children(control_ring(focused, RADIUS_MD, -1.0, colors))
      .child(surface)
  }
}

/// Where the thumb's middle can go: turns `x` pixels along a slider `width` pixels wide into how far
/// along that way it is, and how long the way is.
fn on_thumb_way(x: f32, width: f32) -> (f32, f32) {
  let before = TRACK_BORDER + TRACK_PADDING + THUMB_WIDTH / 2.0;
  (x - before, width - 2.0 * before)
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

  #[test]
  fn pressing_the_thumbs_middle_keeps_the_value() {
    // The track's edge and padding, 3 px, then half of the 16 px thumb.
    let (width, first_middle, last_middle) = (160.0, 11.0, 149.0);
    for percent in 0..=100u8 {
      let value = f32::from(percent) / 100.0;
      let middle = first_middle + (last_middle - first_middle) * value;
      let (x, way) = on_thumb_way(middle, width);
      let pressed = value_at(x, way, 0.0..=1.0, 0.01);
      assert!((pressed - value).abs() < 1e-4, "{value} became {pressed}");
    }
  }
}
