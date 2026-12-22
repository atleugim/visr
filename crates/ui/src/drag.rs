//! The invisible layer that turns a press and a drag inside an element into pointer positions.

use std::rc::Rc;

use gpui::{
  AnyElement, App, Bounds, CursorStyle, DispatchPhase, ElementId, HitboxBehavior, IntoElement,
  MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window, canvas,
  prelude::*,
};

/// Fills its parent (which must be positioned) and calls `on_point` with the pointer position and
/// the layer's bounds on a left press inside it, then on every move while the button stays down,
/// even outside the bounds. `id` keys the one flag it keeps between frames: whether a drag that
/// started inside is running.
pub(crate) fn drag_surface(
  id: impl Into<ElementId>,
  window: &mut Window,
  cx: &mut App,
  on_point: impl Fn(Point<Pixels>, Bounds<Pixels>, &mut Window, &mut App) + 'static,
) -> AnyElement {
  let dragging = window.use_keyed_state(id, cx, |_, _| false);
  let on_point = Rc::new(on_point);
  canvas(
    |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
    move |bounds, hitbox, window, cx| {
      let cursor = if *dragging.read(cx) {
        CursorStyle::ClosedHand
      } else {
        CursorStyle::OpenHand
      };
      window.set_cursor_style(cursor, &hitbox);
      window.on_mouse_event({
        let (dragging, on_point) = (dragging.clone(), on_point.clone());
        move |event: &MouseDownEvent, phase, window, cx| {
          if phase != DispatchPhase::Bubble
            || event.button != MouseButton::Left
            || !hitbox.is_hovered(window)
          {
            return;
          }
          dragging.update(cx, |dragging, cx| {
            *dragging = true;
            cx.notify();
          });
          on_point(event.position, bounds, window, cx);
          cx.stop_propagation();
        }
      });
      window.on_mouse_event({
        let (dragging, on_point) = (dragging.clone(), on_point.clone());
        move |event: &MouseMoveEvent, phase, window, cx| {
          if phase != DispatchPhase::Bubble || !*dragging.read(cx) {
            return;
          }
          if event.pressed_button == Some(MouseButton::Left) {
            on_point(event.position, bounds, window, cx);
          } else {
            dragging.update(cx, |dragging, cx| {
              *dragging = false;
              cx.notify();
            });
          }
        }
      });
      window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble && *dragging.read(cx) {
          dragging.update(cx, |dragging, cx| {
            *dragging = false;
            cx.notify();
          });
        }
      });
    },
  )
  // Pinned to the corner: without it, the layer would sit after the siblings drawn before it.
  .absolute()
  .top_0()
  .left_0()
  .size_full()
  .into_any_element()
}
