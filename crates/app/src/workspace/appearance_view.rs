//! Drawing the Appearance section of the settings window: the themes, the colors and the
//! wallpaper.

use config::WindowLook;
use gpui::Div;
use theme::Appearance;
use ui::button::{Button, ButtonVariant};
use ui::card::{CardEdges, card_row};
use ui::color_picker::{ColorPicker, swatch};
use ui::row::{focusable_row, setting_row};
use ui::select::{Select, SelectOption};
use ui::slider::Slider;
use ui::switch::Switch;
use ui::text::{group_label, heading, warning};
use ui::theme_card::{ThemeCard, theme_card};
use ui::tokens::ControlSize;

use super::appearance::{
  DEBOUNCE, DIM_RANGE, DIM_STEP, OPACITY_RANGE, OPACITY_STEP, Role, dim_label, opacity_label,
  theme_label,
};
use super::font_view::SELECT_WIDTH;
use super::settings::{Settings, ThemeList};
use super::*;

/// The width of a slider in a setting's row.
const SLIDER_WIDTH: f32 = 160.0;
/// Room for a slider's value in words, wide enough for the longest, "100% lighter".
const VALUE_WIDTH: f32 = 88.0;
/// The most a chosen file or folder's name takes beside its buttons before it is cut short.
const CHOSEN_NAME_WIDTH: f32 = 120.0;

/// A secondary button the keyboard can reach.
pub(super) fn text_button(
  id: impl Into<ElementId>,
  label: &'static str,
  handle: &FocusHandle,
) -> Button {
  Button::new(id, label, ButtonVariant::Secondary)
    .size(ControlSize::Small)
    .track_focus(handle)
}

/// A slider with its value in words after it, as a setting's control. The value has room for its
/// longest text, so the slider stays put as the value changes.
pub(super) fn slider_with_value(slider: Slider, value: String, colors: Colors) -> Div {
  div()
    .flex()
    .items_center()
    .gap_3()
    .child(div().w(px(SLIDER_WIDTH)).child(slider))
    .child(
      div()
        .w(px(VALUE_WIDTH))
        .flex_none()
        .text_right()
        .text_color(colors.text_muted)
        .child(value),
    )
}

/// The title over a card. It sits on the page itself.
pub(super) fn section_title(title: &'static str) -> Row {
  Row::plain(heading(title).pt_5().pb_2()).on_page()
}

/// A note in line with the settings it is about.
pub(super) fn setting_note(text: impl Into<SharedString>, colors: Colors) -> Div {
  note(text, colors).px_2().py_1()
}

/// A [`setting_note`] about something the person should look at.
pub(super) fn setting_warning(text: impl Into<SharedString>, colors: Colors) -> Div {
  warning(text, colors).px_2().py_1()
}

/// One direct child of the scrolling body, and whether the keyboard is in it. GPUI scrolls a
/// focused element into view only as a child of the scroll container, so the sections hand over
/// their rows flat instead of nested in a div each, and each row draws its part of the card.
pub(super) struct Row {
  pub(super) element: AnyElement,
  pub(super) focused: bool,
  /// Whether it is part of a card. The neighbors that are too share it.
  in_card: bool,
}

impl Row {
  pub(super) fn new(element: impl IntoElement, focused: bool) -> Self {
    Self {
      element: element.into_any_element(),
      focused,
      in_card: true,
    }
  }

  /// Takes the row out of the cards, onto the page behind them.
  pub(super) fn on_page(mut self) -> Self {
    self.in_card = false;
    self
  }

  pub(super) fn plain(element: impl IntoElement) -> Self {
    Self::new(element, false)
  }
}

/// Draws each run of card rows as one card: its first row has the top edge and its last the bottom.
pub(super) fn in_cards(rows: Vec<Row>, colors: Colors) -> Vec<AnyElement> {
  let in_card: Vec<bool> = rows.iter().map(|row| row.in_card).collect();
  rows
    .into_iter()
    .enumerate()
    .map(|(index, row)| {
      if !row.in_card {
        return row.element;
      }
      let edges = CardEdges {
        top: index == 0 || !in_card[index - 1],
        bottom: in_card.get(index + 1).is_none_or(|next| !next),
      };
      card_row(edges, colors)
        .child(row.element)
        .into_any_element()
    })
    .collect()
}

/// The themes for one system appearance, as cards in a strip that scrolls sideways.
fn render_strip(
  list: &ThemeList,
  appearance: Appearance,
  workspace: &Workspace,
  colors: Colors,
  window: &Window,
  cx: &Context<Settings>,
) -> Row {
  let label = match appearance {
    Appearance::Dark => "Dark",
    Appearance::Light => "Light",
  };
  let strip = list.strip(appearance);
  let focused = strip
    .entries
    .iter()
    .position(|entry| entry.handle.is_focused(window));
  if strip.scrolled_to.replace(focused) != focused
    && let Some(index) = focused
  {
    strip.scroll.scroll_to_item(index);
  }
  let picked = strip.picked(workspace.config.theme.name(appearance));
  let custom = strip.entries.len() - 1;
  let refreshed = workspace.custom_colors.get(&appearance);
  let cards = strip.entries.iter().enumerate().map(|(index, entry)| {
    let is_custom = index == custom;
    let name = entry.name.clone();
    let card = ThemeCard {
      name: if is_custom {
        "Custom".into()
      } else {
        theme_label(&name).into()
      },
      theme: refreshed
        .filter(|(loaded, _)| is_custom && loaded == &name)
        .map_or(&entry.theme, |(_, theme)| theme),
      selected: index == picked,
    };
    let card = theme_card(
      (label, index),
      card,
      &entry.handle,
      colors,
      cx.listener(move |settings, _, _, cx| {
        // Custom has its own pick: the first time, it has to be made.
        if is_custom {
          settings.pick_custom(appearance, cx);
        } else {
          settings.pick_theme(appearance, &name, cx);
        }
      }),
    );
    // The padding is room for the card's rings, which the strip would cut off.
    div().flex_none().p_2().child(card)
  });
  let cards = div()
    .id(label)
    .flex()
    .overflow_x_scroll()
    // The wheel keeps scrolling the page while the pointer is over the strip.
    .restrict_scroll_to_axis()
    .track_scroll(&strip.scroll)
    .children(cards);
  let element = div()
    .flex()
    .flex_col()
    .gap_1()
    .py_2()
    .child(group_label(label, colors).px_2())
    .child(cards);
  Row::new(element, focused.is_some())
}

impl Settings {
  /// The section's rows, flat, so the scrolling body can bring the focused one into view.
  pub(super) fn render_appearance(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    let mut rows = self.render_themes(workspace, colors, window, cx);
    rows.extend(self.render_colors(colors, window, cx));
    rows.extend(self.render_wallpaper(workspace, colors, window, cx));
    rows.extend(self.render_window(workspace, colors, window, cx));
    rows.extend(self.render_sessions(workspace, colors, window, cx));
    rows
  }

  /// How sessions and their subagents are shown, and where new ones start.
  fn render_sessions(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    let handle = &self.handles.graph_view;
    let this = cx.entity();
    let graph_view = Switch::new(
      "appearance-graph-view",
      workspace.config.graph_view,
      move |on, _, cx| this.update(cx, |settings, cx| settings.set_graph_view(on, cx)),
    )
    .track_focus(handle);
    vec![
      section_title("Sessions"),
      Row::new(
        setting_row("Graph view", graph_view),
        handle.is_focused(window),
      ),
      self.render_new_terminal_folder(workspace, colors, window, cx),
    ]
  }

  /// The folder new terminals start in, by its name with the whole path on hover.
  fn render_new_terminal_folder(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Row {
    let handles = &self.handles;
    let folder = workspace.config.new_terminal_folder.as_ref();
    let name = div()
      .id("new-terminal-folder")
      .min_w_0()
      .max_w(px(CHOSEN_NAME_WIDTH))
      .truncate()
      .text_color(colors.text_muted)
      .map(|label| match folder {
        Some(folder) => {
          let path = folder.to_string_lossy().into_owned();
          // A drive or the root has no name of its own.
          let name = folder
            .file_name()
            .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned());
          label.child(name).tooltip(tooltip(path))
        }
        None => label.child("Home folder"),
      });
    let choose = text_button(
      "new-terminal-folder-choose",
      "Choose folder",
      &handles.choose_folder,
    )
    .on_click(cx.listener(|settings, _, _, cx| {
      settings.edit_workspace(cx, |workspace, cx| workspace.choose_new_terminal_folder(cx));
    }));
    let use_home = folder.map(|_| {
      text_button("new-terminal-folder-home", "Use home", &handles.use_home).on_click(cx.listener(
        |settings, _, _, cx| {
          settings.edit_workspace(cx, |workspace, cx| {
            workspace.set_new_terminal_folder(None, cx);
          });
        },
      ))
    });
    Row::new(
      setting_row(
        "New terminals open in",
        div()
          .flex()
          .items_center()
          .gap_2()
          .min_w_0()
          .child(name)
          .child(choose)
          .children(use_home),
      ),
      handles.choose_folder.is_focused(window) || handles.use_home.is_focused(window),
    )
  }

  /// How see-through Visr's window is: the opacity of its backgrounds, the terminals' and through
  /// them the sidebar's, and whether what shows through is blurred. Blur has no effect on an opaque
  /// window, so it is shown disabled then.
  fn render_window(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    let look = workspace.config.window;
    let see_through = look.see_through();
    let opacity = see_through.unwrap_or(1.0);
    let handles = &self.handles;
    let opacity_this = cx.entity();
    let blur_this = cx.entity();
    let slider = Slider::new(
      "appearance-opacity",
      opacity,
      OPACITY_RANGE,
      OPACITY_STEP,
      move |opacity, _, cx| {
        let look = WindowLook {
          opacity: Some(opacity),
          ..look
        };
        opacity_this.update(cx, |settings, cx| {
          settings.set_window_look(look, DEBOUNCE, cx)
        });
      },
    )
    .track_focus(&handles.opacity);
    let blur = Switch::new("appearance-blur", look.blur, move |blur, _, cx| {
      let look = WindowLook { blur, ..look };
      blur_this.update(cx, |settings, cx| {
        settings.set_window_look(look, Duration::ZERO, cx)
      });
    })
    .track_focus(&handles.blur)
    .disabled(see_through.is_none());
    vec![
      section_title("Window"),
      Row::new(
        setting_row(
          "Opacity",
          slider_with_value(slider, opacity_label(opacity), colors),
        ),
        handles.opacity.is_focused(window),
      ),
      Row::new(setting_row("Blur", blur), handles.blur.is_focused(window)),
    ]
  }

  /// The themes for a dark and for a light system, a strip each.
  fn render_themes(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    let title = section_title("Theme");
    let Some(list) = &self.themes else {
      return vec![title, Row::plain(setting_note("Loading themes…", colors))];
    };
    let strip = |appearance| render_strip(list, appearance, workspace, colors, window, cx);
    vec![title, strip(Appearance::Dark), strip(Appearance::Light)]
  }

  fn render_colors(&self, colors: Colors, window: &Window, cx: &Context<Self>) -> Vec<Row> {
    // Colors are Custom's own: the other themes are only picked.
    let Some(theme) = self.theme(cx) else {
      return Vec::new();
    };
    let title = match theme.appearance {
      Appearance::Dark => "Dark Custom colors",
      Appearance::Light => "Light Custom colors",
    };
    let this = cx.entity();
    let bases: Vec<_> = self
      .themes
      .iter()
      .flat_map(|list| &list.bases)
      .filter(|(_, base)| base.appearance == theme.appearance)
      .map(|(name, _)| *name)
      .collect();
    let base = self.base_name(cx);
    let options = bases
      .iter()
      .map(|name| SelectOption::new(theme_label(name)))
      .collect();
    let selected = bases.iter().position(|name| base == Some(*name));
    let base_this = this.clone();
    let based_on = Select::new(
      ("appearance-base", theme.appearance as usize),
      options,
      selected,
      px(SELECT_WIDTH),
      move |index, window, cx| {
        let Some(name) = bases.get(index) else {
          return;
        };
        base_this.update(cx, |settings, cx| {
          settings.start_custom_from(name, window, cx)
        });
      },
    )
    .placeholder("Edited")
    .track_focus(&self.handles.base);
    let based_on = Row::new(
      setting_row("Based on", based_on),
      self.handles.base.is_focused(window),
    );
    let rows = Role::ALL.into_iter().map(|role| {
      let color = role.color(theme);
      let editing = self.editing.as_ref().filter(|edit| edit.role == role);
      let row = focusable_row(
        ("appearance-color", role.index()),
        &self.handles.colors[role.index()],
        editing.is_some(),
        colors,
        window,
      )
      .child(swatch(color, colors))
      .child(div().flex_1().child(role.label()))
      .child(caption(theme::hex(color), colors))
      .on_click(cx.listener(move |settings, _, window, cx| {
        settings.toggle_color(role, window, cx);
      }));
      let this = this.clone();
      let focused = self.handles.colors[role.index()].is_focused(window)
        || editing.is_some_and(|edit| edit.field.read(cx).is_focused(window));
      let element = div().child(row).children(editing.map(|edit| {
        div().px_2().py_2().child(ColorPicker::new(
          ("appearance-picker", role.index()),
          color,
          edit.field.clone(),
          move |color, _, cx| this.update(cx, |settings, cx| settings.set_color(role, color, cx)),
        ))
      }));
      Row::new(element, focused)
    });
    std::iter::once(section_title(title))
      .chain(std::iter::once(based_on))
      .chain(rows)
      .collect()
  }

  fn render_wallpaper(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    let handles = &self.handles;
    let wallpaper = workspace.config.wallpaper.as_ref();
    let choose = text_button("appearance-choose", "Choose image", &handles.choose).on_click(
      cx.listener(|settings, _, _, cx| {
        settings.edit_workspace(cx, |workspace, cx| workspace.choose_wallpaper(cx));
      }),
    );
    let remove = wallpaper.map(|_| {
      text_button("appearance-remove", "Remove", &handles.remove).on_click(cx.listener(
        |settings, _, _, cx| {
          settings.edit_workspace(cx, |workspace, cx| workspace.remove_wallpaper(cx));
        },
      ))
    });
    let name = wallpaper
      .and_then(|wallpaper| wallpaper.image.file_name()?.to_str())
      .map(|name| {
        div()
          .min_w_0()
          .max_w(px(CHOSEN_NAME_WIDTH))
          .truncate()
          .text_color(colors.text_muted)
          .child(name.to_string())
      });
    let image = Row::new(
      setting_row(
        "Background image",
        div()
          .flex()
          .items_center()
          .gap_2()
          .min_w_0()
          .children(name)
          .child(choose)
          .children(remove),
      ),
      handles.choose.is_focused(window) || handles.remove.is_focused(window),
    );
    let dim = wallpaper.map(|wallpaper| {
      let dim_this = cx.entity();
      let slider = Slider::new(
        "appearance-dim",
        wallpaper.dim,
        DIM_RANGE,
        DIM_STEP,
        move |dim, _, cx| {
          dim_this.update(cx, |settings, cx| {
            settings.edit_workspace(cx, |workspace, cx| workspace.set_dim(dim, cx));
          })
        },
      )
      .track_focus(&handles.dim);
      Row::new(
        setting_row(
          "Dim",
          slider_with_value(slider, dim_label(wallpaper.dim), colors),
        ),
        handles.dim.is_focused(window),
      )
    });
    [section_title("Wallpaper"), image]
      .into_iter()
      .chain(dim)
      .collect()
  }
}
