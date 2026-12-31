//! The buttons: a label that runs an action, and the quiet ones that sit in bars and headers.

use std::time::{Duration, Instant};

use gpui::{
  App, BoxShadow, ClickEvent, ClipboardItem, Div, ElementId, FocusHandle, FontWeight, Hsla,
  IntoElement, MouseButton, Pixels, RenderOnce, SharedString, Stateful, Task, Window, div,
  linear_color_stop, linear_gradient, prelude::*, px,
};

use crate::colors::Colors;
use crate::motion;
use crate::states::{HoverFill, control_ring, focus_visible};
use crate::tokens::{
  ControlSize, MIN_HIT_HEIGHT, RADIUS_MD, RADIUS_SM, SIDEBAR_ACTION_SIZE, TEXT_XS, TITLEBAR_BUTTON,
};

/// How much white the top of a primary button's gradient takes, at rest and under the pointer.
const GRADIENT_TOP: f32 = 0.15;
const GRADIENT_TOP_HOVER: f32 = 0.3;
/// How much black its edge takes.
const PRIMARY_EDGE: f32 = 0.1;
/// The gap between a primary button and its ring, which is the button's own color.
const PRIMARY_RING_OFFSET: f32 = 2.0;
/// What a copy button says once it has copied, and for how long.
const COPIED_LABEL: &str = "Copied";
const COPIED_HOLD: Duration = Duration::from_millis(1500);
/// How far a copy button's labels slide as they swap.
const COPIED_TRAVEL: f32 = 6.0;

/// How much a button stands out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
  /// The main action of a screen, one at most.
  Primary,
  /// Any other action.
  Secondary,
}

/// What the component calls when it is clicked, or on Enter or Space while it has focus.
type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A button with a text label. Give it the caller-owned [`FocusHandle`] with
/// [`Button::track_focus`] to make it reachable from the keyboard: it shows a ring while the
/// keyboard is on it.
#[derive(IntoElement)]
pub struct Button {
  id: ElementId,
  label: SharedString,
  widest_label: Option<SharedString>,
  variant: ButtonVariant,
  size: ControlSize,
  focus_handle: Option<FocusHandle>,
  on_click: Option<ClickHandler>,
  copies: Option<SharedString>,
}

/// When a copy button last copied, and the redraw that puts its label back.
struct Copied {
  at: Option<Instant>,
  _reset: Option<Task<()>>,
}

impl Button {
  pub fn new(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
  ) -> Self {
    Self {
      id: id.into(),
      label: label.into(),
      widest_label: None,
      variant,
      size: ControlSize::Base,
      focus_handle: None,
      on_click: None,
      copies: None,
    }
  }

  pub fn size(mut self, size: ControlSize) -> Self {
    self.size = size;
    self
  }

  /// Keeps the button as wide as `label` needs, for one whose label changes: pass the longest.
  pub fn sized_for(mut self, label: impl Into<SharedString>) -> Self {
    self.widest_label = Some(label.into());
    self
  }

  pub fn track_focus(mut self, focus_handle: &FocusHandle) -> Self {
    self.focus_handle = Some(focus_handle.clone());
    self
  }

  /// Puts `text` on the clipboard when clicked, and says so on the button for a moment.
  pub fn copies(mut self, text: impl Into<SharedString>) -> Self {
    self.copies = Some(text.into());
    self
  }

  pub fn on_click(
    mut self,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
  ) -> Self {
    self.on_click = Some(Box::new(on_click));
    self
  }
}

/// `color` with `amount` of white in it.
fn lighter(color: Hsla, amount: f32) -> Hsla {
  color.blend(gpui::white().opacity(amount))
}

/// The face of a primary button: a gradient that starts lighter under the pointer, with a bright
/// line along its top.
fn primary_face(radius: f32, colors: Colors) -> Stateful<Div> {
  let base = colors.button_primary;
  let gradient = move |top: f32| {
    linear_gradient(
      180.0,
      linear_color_stop(lighter(base, top), 0.0),
      linear_color_stop(base, 1.0),
    )
  };
  div()
    .id("face")
    .absolute()
    .inset_0()
    .rounded(px(radius))
    .border_1()
    .border_color(base.blend(gpui::black().opacity(PRIMARY_EDGE)))
    .bg(gradient(GRADIENT_TOP))
    .shadow(vec![
      BoxShadow::new(px(0.0), px(2.0), lighter(base, GRADIENT_TOP_HOVER)).inset(),
    ])
    .child(HoverFill::rising(
      gpui::white().opacity(GRADIENT_TOP_HOVER - GRADIENT_TOP),
      base,
      inner_radius(radius),
    ))
}

fn secondary_face(radius: f32, colors: Colors) -> Stateful<Div> {
  div()
    .id("face")
    .absolute()
    .inset_0()
    .rounded(px(radius))
    .border_1()
    .border_color(colors.border_input)
    .bg(colors.surface)
    .shadow_xs()
    .child(HoverFill::color(
      colors.surface_hover,
      colors.surface_hover_strong,
      inner_radius(radius),
    ))
}

/// The radius inside a face's one-pixel edge.
fn inner_radius(radius: f32) -> Pixels {
  px((radius - 1.0).max(0.0))
}

impl RenderOnce for Button {
  fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = Colors::active(cx);
    let radius = self.size.radius();
    let focused = self
      .focus_handle
      .as_ref()
      .is_some_and(|handle| focus_visible(handle, window));
    let (text, face, ring_offset) = match self.variant {
      ButtonVariant::Primary => (
        colors.button_primary_text,
        primary_face(radius, colors),
        PRIMARY_RING_OFFSET,
      ),
      ButtonVariant::Secondary => (colors.text, secondary_face(radius, colors), -1.0),
    };
    let mut on_click = self.on_click;
    // The longest label is laid out but not drawn, so the width is right in any font.
    let label = match (self.copies, self.widest_label) {
      (Some(copies), _) => {
        let state = window.use_keyed_state((self.id.clone(), "copied"), cx, |_, _| Copied {
          at: None,
          _reset: None,
        });
        let copied = state
          .read(cx)
          .at
          .is_some_and(|at| at.elapsed() < COPIED_HOLD);
        let target = if copied { 1.0 } else { 0.0 };
        let swap = motion::animated((self.id.clone(), "copied-swap"), target, window, cx);
        let then = on_click.take();
        on_click = Some(Box::new(move |event, window, cx| {
          cx.write_to_clipboard(ClipboardItem::new_string(copies.to_string()));
          let reset = window.spawn(cx, async move |cx| {
            cx.background_executor().timer(COPIED_HOLD).await;
            cx.update(|window, _| window.refresh()).ok();
          });
          state.update(cx, |state, _| {
            *state = Copied {
              at: Some(Instant::now()),
              _reset: Some(reset),
            }
          });
          window.refresh();
          if let Some(then) = &then {
            then(event, window, cx);
          }
        }));
        swapped_label(self.label, swap)
      }
      (None, Some(widest)) => div()
        .relative()
        .child(div().invisible().child(widest))
        .child(
          div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .child(self.label),
        ),
      (None, None) => div().relative().child(self.label),
    };
    div()
      .id(self.id)
      .when_some(self.focus_handle, |button, handle| {
        button.track_focus(&handle)
      })
      .relative()
      .flex()
      .flex_none()
      .items_center()
      .justify_center()
      .h(px(self.size.height()))
      .px(px(self.size.padding()))
      .cursor_pointer()
      .text_size(px(self.size.text()))
      .font_weight(FontWeight::MEDIUM)
      .text_color(text)
      .whitespace_nowrap()
      .child(face)
      .children(control_ring(focused, radius, ring_offset, colors))
      .child(label)
      .when_some(on_click, |button, on_click| button.on_click(on_click))
  }
}

/// A copy button's `label`, sliding up and out as "Copied" comes in with `swap`, from 0 to 1. It is
/// as wide as the longer of the two, so the button keeps its size.
fn swapped_label(label: SharedString, swap: f32) -> Div {
  let layer = |text: SharedString, offset: f32, opacity: f32| {
    div()
      .absolute()
      .left_0()
      .right_0()
      .top(px(offset))
      .flex()
      .justify_center()
      .opacity(opacity)
      .child(text)
  };
  div()
    .relative()
    .flex()
    .flex_col()
    .child(div().invisible().child(label.clone()))
    .child(
      div()
        .invisible()
        .h_0()
        .overflow_hidden()
        .child(COPIED_LABEL),
    )
    .child(layer(label, -COPIED_TRAVEL * swap, 1.0 - swap))
    .child(layer(
      COPIED_LABEL.into(),
      COPIED_TRAVEL * (1.0 - swap),
      swap,
    ))
}

/// A button with no edge or fill until the pointer is on it, for bars and headers. `selected`
/// keeps it filled, as while the panel it opens is open. The caller adds its icon and label, and
/// the click.
pub fn ghost_button(id: impl Into<ElementId>, selected: bool, colors: Colors) -> Stateful<Div> {
  interactive_ghost_button(ghost_button_face(id, colors, selected), colors)
}

/// The same layout even when a fading button is no longer interactive.
fn ghost_button_face(id: impl Into<ElementId>, colors: Colors, selected: bool) -> Stateful<Div> {
  div()
    .id(id)
    .relative()
    .h(px(TITLEBAR_BUTTON))
    .flex()
    .flex_none()
    .items_center()
    .justify_center()
    .gap_1()
    .rounded(px(RADIUS_MD))
    .text_size(px(TEXT_XS))
    .font_weight(FontWeight::MEDIUM)
    .text_color(colors.text_muted)
    .when(selected, |button| {
      button.bg(colors.surface_active).text_color(colors.text)
    })
}

fn interactive_ghost_button(button: Stateful<Div>, colors: Colors) -> Stateful<Div> {
  button
    .cursor_pointer()
    .hover(move |button| button.text_color(colors.text))
    .child(HoverFill::color(
      colors.surface_hover,
      colors.surface_hover_strong,
      px(RADIUS_MD),
    ))
    // A quick second click is the button's, not a double click on the title bar.
    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Where an icon button is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconButtonStyle {
  /// A title bar or header. Stop handling the mouse when its header fades away.
  Titlebar { interactive: bool },
  /// A sidebar row, with its graph open when selected.
  Sidebar { selected: bool },
}

/// A square [`ghost_button`] for one icon, which the caller adds.
pub fn icon_button(id: impl Into<ElementId>, colors: Colors) -> Stateful<Div> {
  icon_button_with_style(id, IconButtonStyle::Titlebar { interactive: true }, colors)
}

/// An icon button with the shape of its location. The caller adds the icon and click.
pub fn icon_button_with_style(
  id: impl Into<ElementId>,
  style: IconButtonStyle,
  colors: Colors,
) -> Stateful<Div> {
  match style {
    IconButtonStyle::Titlebar { interactive } => ghost_button_face(id, colors, false)
      .w(px(TITLEBAR_BUTTON))
      .when(interactive, |button| {
        interactive_ghost_button(button, colors)
      }),
    IconButtonStyle::Sidebar { selected } => div()
      .id(id)
      .relative()
      .w(px(SIDEBAR_ACTION_SIZE))
      .h(px(MIN_HIT_HEIGHT))
      .flex_none()
      .flex()
      .items_center()
      .justify_center()
      .cursor_pointer()
      .child(
        div()
          .id("face")
          .absolute()
          .left_0()
          .top(px((MIN_HIT_HEIGHT - SIDEBAR_ACTION_SIZE) / 2.0))
          .size(px(SIDEBAR_ACTION_SIZE))
          .rounded(px(RADIUS_SM))
          .when(selected, |face| face.bg(colors.surface_active)),
      )
      .child(
        HoverFill::color(
          colors.surface_hover_strong,
          colors.surface_active,
          px(RADIUS_SM),
        )
        .inset_y(px((MIN_HIT_HEIGHT - SIDEBAR_ACTION_SIZE) / 2.0)),
      ),
  }
}
