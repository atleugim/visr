//! The select: a field that shows the value picked and opens its list of choices over the rest of
//! the window, as a select does on a web page.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
  App, Bounds, Div, ElementId, FocusHandle, FontWeight, IntoElement, KeyDownEvent, MouseDownEvent,
  Pixels, RenderOnce, ScrollHandle, SharedString, Window, anchored, canvas, deferred, div,
  prelude::*, px,
};

use crate::colors::Colors;
use crate::icons::{ICON_CHECK, ICON_SELECT, IconSize, icon};
use crate::menu::{PopupSide, menu_panel, popup};
use crate::motion;
use crate::states::{HoverFill, field_ring};
use crate::tokens::{CONTROL_HEIGHT, MENU_ITEM_HEIGHT, RADIUS_LG, RADIUS_MD, TEXT_BASE};

/// The tallest the open list grows before it scrolls.
const LIST_MAX_HEIGHT: f32 = 300.0;
/// How far the open list keeps from the window's edges, and from the field.
const LIST_MARGIN: f32 = 4.0;

/// What the component calls with the index of the choice picked.
type ChangeHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// One choice in the list. A choice can be drawn in its own font, so a list of fonts or weights
/// shows each one before it is picked.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectOption {
  pub label: SharedString,
  /// The path of an icon drawn before the label.
  pub icon: Option<SharedString>,
  pub font_family: Option<SharedString>,
  pub font_weight: Option<FontWeight>,
}

impl SelectOption {
  pub fn new(label: impl Into<SharedString>) -> Self {
    Self {
      label: label.into(),
      icon: None,
      font_family: None,
      font_weight: None,
    }
  }

  /// Draws the icon at `path` before the label.
  pub fn icon(mut self, path: impl Into<SharedString>) -> Self {
    self.icon = Some(path.into());
    self
  }

  /// Draws the choice in `family`.
  pub fn font_family(mut self, family: impl Into<SharedString>) -> Self {
    self.font_family = Some(family.into());
    self
  }

  /// Draws the choice at `weight`.
  pub fn font_weight(mut self, weight: FontWeight) -> Self {
    self.font_weight = Some(weight);
    self
  }
}

/// Whether the list is open and where the field was drawn, kept between frames under the
/// select's id.
struct SelectState {
  open: bool,
  /// The field's bounds, so a press on it while the list is open is the field's own.
  field: Rc<Cell<Option<Bounds<Pixels>>>>,
  scroll: ScrollHandle,
}

/// A field showing the choice at `selected`, or `placeholder` while there are none. A click, or
/// Enter or Space while it has focus, opens the list over the rest of the window; picking a
/// choice calls `on_change` with its index and closes it. Up and Down pick the choice before or
/// after without opening the list, and Escape or a press outside closes it.
///
/// The caller owns the value and passes the new one back in. Give it a [`FocusHandle`] with
/// [`Select::track_focus`] to make it reachable from the keyboard.
#[derive(IntoElement)]
pub struct Select {
  id: ElementId,
  options: Vec<SelectOption>,
  selected: Option<usize>,
  placeholder: SharedString,
  width: Pixels,
  on_change: ChangeHandler,
  focus_handle: Option<FocusHandle>,
}

impl Select {
  pub fn new(
    id: impl Into<ElementId>,
    options: Vec<SelectOption>,
    selected: Option<usize>,
    width: Pixels,
    on_change: impl Fn(usize, &mut Window, &mut App) + 'static,
  ) -> Self {
    Self {
      id: id.into(),
      options,
      selected,
      placeholder: SharedString::default(),
      width,
      on_change: Rc::new(on_change),
      focus_handle: None,
    }
  }

  /// What the field shows while no choice is selected, as while the choices are loading.
  pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
    self.placeholder = placeholder.into();
    self
  }

  pub fn track_focus(mut self, focus_handle: &FocusHandle) -> Self {
    self.focus_handle = Some(focus_handle.clone());
    self
  }
}

/// The choice's icon, when it has one, and its label in its own font. A long label truncates.
fn choice(option: &SelectOption, colors: Colors) -> Div {
  let label = div()
    .min_w_0()
    .truncate()
    .when_some(option.font_family.clone(), |element, family| {
      element.font_family(family)
    })
    .when_some(option.font_weight, |element, weight| {
      element.font_weight(weight)
    })
    .child(option.label.clone());
  let mark = option
    .icon
    .clone()
    .map(|path| icon(path, colors.text_muted, IconSize::Base));
  div()
    .flex_1()
    .min_w_0()
    .flex()
    .items_center()
    .gap_2()
    .children(mark)
    .child(label)
}

impl RenderOnce for Select {
  fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = Colors::active(cx);
    let state = window.use_keyed_state((self.id.clone(), "state"), cx, |_, _| SelectState {
      open: false,
      field: Rc::default(),
      scroll: ScrollHandle::new(),
    });
    let (open, field_bounds, scroll) = {
      let state = state.read(cx);
      (
        state.open && !self.options.is_empty(),
        state.field.clone(),
        state.scroll.clone(),
      )
    };
    let focused = self
      .focus_handle
      .as_ref()
      .is_some_and(|handle| handle.is_focused(window));
    let current = self.selected.and_then(|index| self.options.get(index));
    let set_open = {
      let state = state.clone();
      move |open: bool, window: &mut Window, cx: &mut App| {
        state.update(cx, |state, _| state.open = open);
        window.refresh();
      }
    };

    let target = if open { 1.0 } else { 0.0 };
    let shown = motion::animated((self.id.clone(), "shown"), target, window, cx);

    let label = match current {
      Some(option) => choice(option, colors),
      None => div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_color(colors.text_muted)
        .child(self.placeholder.clone()),
    };
    let measure = {
      let field_bounds = field_bounds.clone();
      canvas(
        move |bounds, _, _| field_bounds.set(Some(bounds)),
        |_, _, _, _| {},
      )
      .absolute()
      .top_0()
      .left_0()
      .size_full()
    };
    let (count, selected) = (self.options.len(), self.selected);
    let field = div()
      .id(self.id.clone())
      .when_some(self.focus_handle.clone(), |field, handle| {
        field.track_focus(&handle)
      })
      .relative()
      .w(self.width)
      .h(px(CONTROL_HEIGHT))
      .flex()
      .items_center()
      .justify_between()
      .gap_2()
      .pl_3()
      .pr_2()
      .text_size(px(TEXT_BASE))
      .cursor_pointer()
      .child(
        div()
          .id("face")
          .absolute()
          .inset_0()
          .rounded(px(RADIUS_LG))
          .border_1()
          .border_color(colors.border_input)
          .bg(colors.surface_input)
          .shadow_xs()
          .child(HoverFill::color(
            colors.surface_hover,
            colors.surface_hover,
            px(RADIUS_LG - 1.0),
          )),
      )
      .children(field_ring(focused || open, RADIUS_LG, colors))
      .child(label)
      .child(icon(ICON_SELECT, colors.text_muted, IconSize::Small))
      .child(measure)
      .on_click({
        let (set_open, scroll) = (set_open.clone(), scroll.clone());
        move |_, window, cx| {
          if !open && let Some(index) = selected {
            scroll.scroll_to_item(index);
          }
          set_open(!open, window, cx);
        }
      })
      .on_key_down({
        let (set_open, on_change, scroll) =
          (set_open.clone(), self.on_change.clone(), scroll.clone());
        move |event: &KeyDownEvent, window, cx| {
          if event.keystroke.modifiers.modified() {
            return;
          }
          let step: isize = match event.keystroke.key.as_str() {
            "escape" if open => {
              cx.stop_propagation();
              set_open(false, window, cx);
              return;
            }
            "up" => -1,
            "down" => 1,
            _ => return,
          };
          cx.stop_propagation();
          let last = count.saturating_sub(1) as isize;
          let index = selected.map_or(0, |index| (index as isize + step).clamp(0, last)) as usize;
          if count > 0 && Some(index) != selected {
            scroll.scroll_to_item(index);
            on_change(index, window, cx);
          }
        }
      });

    let list = (open || shown > 0.0).then(|| {
      let rows = self.options.iter().enumerate().map(|(index, option)| {
        let (set_open, on_change) = (set_open.clone(), self.on_change.clone());
        div()
          .id(index)
          .relative()
          .px_2()
          .h(px(MENU_ITEM_HEIGHT))
          .flex_none()
          .rounded(px(RADIUS_MD))
          .flex()
          .items_center()
          .gap_2()
          .cursor_pointer()
          .child(HoverFill::color(
            colors.surface_raised_hover,
            colors.surface_active,
            px(RADIUS_MD),
          ))
          .child(choice(option, colors))
          .when(Some(index) == selected, |row| {
            row.child(icon(ICON_CHECK, colors.text, IconSize::Small))
          })
          .on_click(move |_, window, cx| {
            set_open(false, window, cx);
            on_change(index, window, cx);
          })
      });
      let close = set_open.clone();
      let panel = menu_panel(1.0, colors)
        .id((self.id.clone(), "list"))
        .w(self.width)
        .max_h(px(LIST_MAX_HEIGHT))
        .mt(px(LIST_MARGIN))
        .flex()
        .flex_col()
        .overflow_y_scroll()
        .track_scroll(&scroll)
        // A press on the field is the field's: its click closes the list.
        .on_mouse_down_out(move |event: &MouseDownEvent, window, cx| {
          let on_field = field_bounds
            .get()
            .is_some_and(|bounds| bounds.contains(&event.position));
          if !on_field {
            close(false, window, cx);
          }
        })
        .children(rows);
      div().absolute().top_full().left_0().child(
        deferred(
          anchored()
            .snap_to_window_with_margin(px(LIST_MARGIN))
            .child(popup(panel, shown, !open, PopupSide::Below)),
        )
        .with_priority(1),
      )
    });
    div().relative().child(field).children(list)
  }
}
