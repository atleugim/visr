//! The switch: a track with a knob that turns a setting on or off.

use std::rc::Rc;

use gpui::{App, ElementId, FocusHandle, IntoElement, RenderOnce, Window, div, prelude::*, px};

use crate::colors::Colors;
use crate::motion;
use crate::states::{control_ring, focus_visible};
use crate::tokens::MIN_HIT_HEIGHT;

/// The track's size. The knob is as tall as it.
const TRACK_WIDTH: f32 = 36.0;
const TRACK_HEIGHT: f32 = 18.0;
const KNOB_SIZE: f32 = TRACK_HEIGHT;
/// How far the knob slides from off to on.
const KNOB_TRAVEL: f32 = TRACK_WIDTH - KNOB_SIZE;
/// The corners of the track and the knob, which are not a pill.
const RADIUS: f32 = 5.0;
/// The gap between the track and its ring while it is focused.
const FOCUS_RING_OFFSET: f32 = 2.0;
/// Opacity of a disabled switch, which keeps its on and off colors so its value still reads.
const DISABLED_OPACITY: f32 = 0.5;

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
      .is_some_and(|handle| focus_visible(handle, window));
    let target = if on { 1.0 } else { 0.0 };
    let turned = motion::animated((self.id.clone(), "turned"), target, window, cx);
    div()
      .id(self.id)
      .when_some(focus_handle, |switch, handle| switch.track_focus(&handle))
      // The hit target is taller than the track.
      .flex()
      .flex_none()
      .items_center()
      .h(px(MIN_HIT_HEIGHT))
      .child(
        div()
          .relative()
          .w(px(TRACK_WIDTH))
          .h(px(TRACK_HEIGHT))
          .rounded(px(RADIUS))
          .bg(colors.surface_hover_strong)
          // The on color comes in over the off one as the knob slides.
          .child(
            div()
              .absolute()
              .inset_0()
              .rounded(px(RADIUS))
              .bg(colors.button_primary.opacity(turned)),
          )
          .children(control_ring(focused, RADIUS, FOCUS_RING_OFFSET, colors))
          .child(
            div()
              .absolute()
              .top_0()
              .left(px(KNOB_TRAVEL * turned))
              .size(px(KNOB_SIZE))
              .rounded(px(RADIUS))
              .border_1()
              .border_color(colors.border_input)
              .bg(if on {
                colors.button_primary_text
              } else {
                colors.surface_raised
              })
              .shadow_xs(),
          ),
      )
      .when(disabled, |switch| switch.opacity(DISABLED_OPACITY))
      .when(!disabled, |switch| {
        switch
          .cursor_pointer()
          .on_click(move |_, window, cx| on_toggle(!on, window, cx))
      })
  }
}
