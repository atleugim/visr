//! Drawing the Appearance section of the settings window: the themes, the colors and the
//! wallpaper.

use gpui::{Div, ElementId, Stateful};
use ui::color_picker::ColorPicker;
use ui::slider::Slider;
use ui::tokens::MIN_HIT_HEIGHT;

use super::appearance::{DIM_RANGE, DIM_STEP, Role, dim_label, theme_label};
use super::appearance_write::CUSTOM_THEME;
use super::settings::Settings;
use super::*;

/// The size of a color's swatch and of the dot that marks the chosen theme.
const MARK_SIZE: f32 = 12.0;

/// A row that can be clicked and reached with the keyboard: a ring shows where the keyboard is.
pub(super) fn option_row(
  id: impl Into<ElementId>,
  handle: &FocusHandle,
  selected: bool,
  colors: Colors,
  window: &Window,
) -> Stateful<Div> {
  focus_row(id, handle, selected, colors, window).hover(|row| row.bg(colors.surface_hover))
}

/// The row's shape and focus ring without a hover style, which GPUI allows only once per element.
fn focus_row(
  id: impl Into<ElementId>,
  handle: &FocusHandle,
  selected: bool,
  colors: Colors,
  window: &Window,
) -> Stateful<Div> {
  let ring = if handle.is_focused(window) {
    colors.border_focused
  } else {
    gpui::transparent_black()
  };
  div()
    .id(id)
    .track_focus(handle)
    .flex()
    .items_center()
    .gap_2()
    .min_h(px(MIN_HIT_HEIGHT))
    .px_2()
    .rounded_md()
    .border_1()
    .border_color(ring)
    .cursor_pointer()
    .text_size(px(ROW_TEXT_SIZE))
    .when(selected, |row| row.bg(colors.surface_active))
}

/// A button with a text label, in the same keyboard-reachable form as a row.
fn text_button(
  id: &'static str,
  label: &'static str,
  handle: &FocusHandle,
  colors: Colors,
  window: &Window,
) -> Stateful<Div> {
  focus_row(id, handle, false, colors, window)
    .justify_center()
    .px_3()
    .bg(colors.surface_hover)
    .hover(|button| button.bg(colors.surface_hover_strong))
    .child(label)
}

/// A theme's main colors in a row of small squares, so themes can be told apart before picking:
/// the window, the terminal's background and text, the accent, then red, green and blue.
fn swatches(theme: &theme::Theme, colors: Colors) -> Div {
  let (ui, terminal) = (&theme.ui, &theme.terminal);
  let shown = [
    ui.surface,
    terminal.background,
    terminal.foreground,
    ui.button_primary,
    terminal.ansi[1],
    terminal.ansi[2],
    terminal.ansi[4],
  ];
  div()
    .flex()
    .flex_none()
    .gap_1()
    .children(shown.map(|color| swatch(color, colors)))
}

/// One color as a small square with a thin edge, so a color close to the window's still shows.
fn swatch(color: theme::Rgba, colors: Colors) -> Div {
  div()
    .size(px(MARK_SIZE))
    .flex_none()
    .rounded_sm()
    .border_1()
    .border_color(colors.border)
    .bg(ui::colors::hsla(color))
}

pub(super) fn section_title(title: &'static str, colors: Colors) -> Div {
  div()
    .px_2()
    .pt_3()
    .pb_1()
    .text_size(px(12.0))
    .text_color(colors.text_muted)
    .child(title)
}

fn note(text: &'static str, colors: Colors) -> Div {
  div()
    .px_2()
    .py_1()
    .text_size(px(12.0))
    .text_color(colors.text_muted)
    .child(text)
}

/// One direct child of the scrolling body, and whether the keyboard is in it. GPUI scrolls a
/// focused element into view only as a child of the scroll container, so the sections hand over
/// their rows flat instead of nested in a div each.
pub(super) struct Row {
  pub(super) element: AnyElement,
  pub(super) focused: bool,
}

impl Row {
  fn new(element: impl IntoElement, focused: bool) -> Self {
    Self {
      element: element.into_any_element(),
      focused,
    }
  }

  fn plain(element: impl IntoElement) -> Self {
    Self::new(element, false)
  }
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
    rows.extend(self.render_colors(workspace, colors, window, cx));
    rows.extend(self.render_wallpaper(workspace, colors, window, cx));
    rows
  }

  fn render_themes(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    let title = Row::plain(section_title("Theme", colors));
    let Some(list) = &self.themes else {
      return vec![title, Row::plain(note("Loading themes…", colors))];
    };
    let base = |name: &str| {
      list
        .bases
        .iter()
        .find(|(base, _)| *base == name)
        .map(|(_, colors)| colors)
    };
    let system = match system_appearance(window.appearance()) {
      theme::Appearance::Dark => "default",
      theme::Appearance::Light => "default_light",
    };
    let custom = ThemeChoice::Named(CUSTOM_THEME.to_string());
    // Custom shows Default's colors until it exists, as that is what picking it makes.
    let custom_colors = list.custom.as_ref().or_else(|| base("default"));
    let choices = std::iter::once((
      "Match system".to_string(),
      ThemeChoice::System,
      base(system),
    ))
    .chain(list.named.iter().map(|(name, theme)| {
      (
        theme_label(name),
        ThemeChoice::Named(name.clone()),
        Some(theme),
      )
    }))
    .chain(std::iter::once((
      "Custom".to_string(),
      custom.clone(),
      custom_colors,
    )));
    let choices =
      choices
        .zip(&list.handles)
        .enumerate()
        .map(|(index, ((label, choice, theme), handle))| {
          let selected = workspace.config.theme == choice;
          let row = option_row(
            ("appearance-theme", index),
            handle,
            selected,
            colors,
            window,
          )
          .child(
            div()
              .size(px(MARK_SIZE / 2.0))
              .flex_none()
              .rounded_full()
              .when(selected, |dot| dot.bg(colors.button_primary)),
          )
          .child(div().flex_1().child(label))
          .children(theme.map(|theme| swatches(theme, colors)));
          // Custom has its own pick: the first time, it has to be made.
          let is_custom = choice == custom;
          let row = row.on_click(cx.listener(move |settings, _, _, cx| {
            if is_custom {
              settings.pick_custom(cx);
            } else {
              settings.pick_theme(choice.clone(), cx);
            }
          }));
          Row::new(row, handle.is_focused(window))
        });
    std::iter::once(title).chain(choices).collect()
  }

  fn render_colors(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    // Colors are Custom's own: the other themes are only picked.
    let custom =
      matches!(&workspace.config.theme, ThemeChoice::Named(name) if name == CUSTOM_THEME);
    let Some(theme) = workspace.theme.as_ref().filter(|_| custom) else {
      return Vec::new();
    };
    let this = cx.entity();
    let base = self.base_name(cx);
    let based_on = option_row(
      "appearance-base",
      &self.handles.base,
      self.choosing_base,
      colors,
      window,
    )
    .child(div().flex_1().child("Based on"))
    .child(
      div()
        .text_size(px(12.0))
        .text_color(colors.text_muted)
        .child(base.map_or_else(|| "Edited".to_string(), theme_label)),
    )
    .on_click(cx.listener(|settings, _, _, cx| {
      settings.choosing_base = !settings.choosing_base;
      cx.notify();
    }));
    let based_on = Row::new(based_on, self.handles.base.is_focused(window));
    let bases = self
      .themes
      .as_ref()
      .filter(|_| self.choosing_base)
      .into_iter()
      .flat_map(|list| list.bases.iter().zip(&list.base_handles).enumerate())
      .map(|(index, ((name, _), handle))| {
        let selected = base == Some(*name);
        let row = option_row(
          ("appearance-base-option", index),
          handle,
          selected,
          colors,
          window,
        )
        // Indented under "Based on", the row it opened from.
        .ml(px(MARK_SIZE + 8.0))
        .child(theme_label(name))
        .on_click(cx.listener(move |settings, _, window, cx| {
          settings.start_custom_from(index, window, cx);
        }));
        Row::new(row, handle.is_focused(window))
      });
    let rows = Role::ALL.into_iter().map(|role| {
      let color = role.color(theme);
      let editing = self.editing.as_ref().filter(|edit| edit.role == role);
      let row = option_row(
        ("appearance-color", role.index()),
        &self.handles.colors[role.index()],
        editing.is_some(),
        colors,
        window,
      )
      .child(swatch(color, colors))
      .child(div().flex_1().child(role.label()))
      .child(
        div()
          .text_size(px(12.0))
          .text_color(colors.text_muted)
          .child(theme::hex(color)),
      )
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
    std::iter::once(Row::plain(section_title("Colors", colors)))
      .chain(std::iter::once(based_on))
      .chain(bases)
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
    let this = cx.entity();
    let choose = text_button(
      "appearance-choose",
      "Choose image",
      &handles.choose,
      colors,
      window,
    )
    .on_click(cx.listener(|settings, _, _, cx| {
      settings.edit_workspace(cx, |workspace, cx| workspace.choose_wallpaper(cx));
    }));
    let remove = wallpaper.map(|_| {
      text_button(
        "appearance-remove",
        "Remove",
        &handles.remove,
        colors,
        window,
      )
      .on_click(cx.listener(|settings, _, _, cx| {
        settings.edit_workspace(cx, |workspace, cx| workspace.remove_wallpaper(cx));
      }))
    });
    let name = wallpaper.and_then(|wallpaper| wallpaper.image.file_name()?.to_str());
    let controls = wallpaper.map(|wallpaper| {
      let dim_this = this.clone();
      [
        Row::plain(
          div()
            .px_2()
            .pt_2()
            .flex()
            .justify_between()
            .text_size(px(ROW_TEXT_SIZE))
            .child("Dim")
            .child(
              div()
                .text_color(colors.text_muted)
                .child(dim_label(wallpaper.dim)),
            ),
        ),
        Row::new(
          div().px_2().child(
            Slider::new(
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
            .track_focus(&handles.dim),
          ),
          handles.dim.is_focused(window),
        ),
        Row::plain(
          div()
            .px_2()
            .flex()
            .justify_between()
            .text_size(px(12.0))
            .text_color(colors.text_muted)
            .child("Lighter")
            .child("Darker"),
        ),
      ]
    });
    let buttons = Row::new(
      div().px_2().flex().gap_2().child(choose).children(remove),
      handles.choose.is_focused(window) || handles.remove.is_focused(window),
    );
    let name = name.map(|name| {
      Row::plain(
        div()
          .px_2()
          .pt_2()
          .truncate()
          .text_size(px(12.0))
          .text_color(colors.text_muted)
          .child(name.to_string()),
      )
    });
    let hint = wallpaper.is_none().then(|| {
      Row::plain(note(
        "Pick an image from your computer to draw behind the terminals.",
        colors,
      ))
    });
    std::iter::once(Row::plain(section_title("Wallpaper", colors)))
      .chain([buttons])
      .chain(name)
      .chain(controls.into_iter().flatten())
      .chain(hint)
      .collect()
  }
}
