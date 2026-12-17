//! The switch: a pill with a knob that turns a setting on or off.

use std::rc::Rc;

use gpui::{App, ElementId, FocusHandle, IntoElement, RenderOnce, Window, div, prelude::*, px};

use crate::colors::Colors;
use crate::tokens::MIN_HIT_HEIGHT;

/// The pill's size.
const TRACK_WIDTH: f32 = 36.0;
const TRACK_HEIGHT: f32 = 20.0;
/// The knob's diameter, inset by the same margin on every side of the pill.
const KNOB_SIZE: f32 = 16.0;
const KNOB_INSET: f32 = (TRACK_HEIGHT - KNOB_SIZE) / 2.0;
/// The ring around the pill while it is focused.
const FOCUS_RING_WIDTH: f32 = 2.0;
/// Opacity of the switch under the pointer, and while it is pressed.
const HOVER_OPACITY: f32 = 0.9;
const PRESSED_OPACITY: f32 = 0.7;
/// Opacity of a disabled switch, which keeps its on and off colors so its value still reads.
const DISABLED_OPACITY: f32 = 0.4;

/// What the component calls with its new value.
type ToggleHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// A switch that is on or off. A click, or Enter or Space while it has focus, calls `on_toggle`
/// with the opposite of `on`. It holds no state: the caller passes the new value back in.
///
/// Give it the caller-owned [`FocusHandle`] with [`Switch::track_focus`] to make it reachable from
/// the keyboard: it shows a ring while focused. [`Switch::disabled`] shows it faded, ignores
/// presses and leaves the keyboard's tab order, for a setting that has no effect right now.
#[derive(IntoElement)]
pub struct Switch {
  id: ElementId,
  on: bool,
  on_toggle: ToggleHandler,
  focus_handle: Option<FocusHandle>,
  disabled: bool,
}

impl Switch {
  pub fn new(
    id: impl Into<ElementId>,
    on: bool,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
  ) -> Self {
    Self {
      id: id.into(),
      on,
      on_toggle: Rc::new(on_toggle),
      focus_handle: None,
      disabled: false,
    }
  }

  pub fn track_focus(mut self, focus_handle: &FocusHandle) -> Self {
    self.focus_handle = Some(focus_handle.clone());
    self
  }

  pub fn disabled(mut self, disabled: bool) -> Self {
    self.disabled = disabled;
    self
  }
}

impl RenderOnce for Switch {
  fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = Colors::active(cx);
    let (on, disabled, on_toggle) = (self.on, self.disabled, self.on_toggle);
    // A disabled switch takes no focus, so Tab never stops on a control that does nothing.
    let focus_handle = self.focus_handle.filter(|_| !disabled);
    let focused = focus_handle
      .as_ref()
      .is_some_and(|handle| handle.is_focused(window));
    let (track, knob) = if on {
      (colors.button_primary, colors.text)
    } else {
      (colors.surface_active, colors.text_secondary)
    };
    let ring = if focused {
      colors.border_focused
    } else {
      gpui::transparent_black()
    };
    let knob_left = if on {
      TRACK_WIDTH - KNOB_SIZE - KNOB_INSET
    } else {
      KNOB_INSET
    };
    // The hit target is a full row tall even though the pill is shorter.
    div()
      .id(self.id)
      .when_some(focus_handle, |switch, handle| switch.track_focus(&handle))
      .flex()
      .flex_none()
      .items_center()
      .h(px(MIN_HIT_HEIGHT))
      .child(
        div()
          .relative()
          .w(px(TRACK_WIDTH))
          .h(px(TRACK_HEIGHT))
          .rounded_full()
          .bg(track)
          .border(px(FOCUS_RING_WIDTH))
          .border_color(ring)
          .child(
            div()
              .absolute()
              // Placed from the pill's inner edge, inside the ring.
              .top(px(KNOB_INSET - FOCUS_RING_WIDTH))
              .left(px(knob_left - FOCUS_RING_WIDTH))
              .size(px(KNOB_SIZE))
              .rounded_full()
              .bg(knob),
          ),
      )
      .when(disabled, |switch| switch.opacity(DISABLED_OPACITY))
      .when(!disabled, |switch| {
        switch
          .cursor_pointer()
          .hover(|switch| switch.opacity(HOVER_OPACITY))
          .active(|switch| switch.opacity(PRESSED_OPACITY))
          .on_click(move |_, window, cx| on_toggle(!on, window, cx))
      })
  }
}
