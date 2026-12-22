//! Drawing the Appearance section of the settings window: the themes, the colors and the
//! wallpaper.

use config::WindowLook;
use gpui::Div;
use ui::button::{Button, ButtonVariant};
use ui::card::{CardEdges, card_row};
use ui::color_picker::{ColorPicker, swatch};
use ui::radio::radio;
use ui::row::{focusable_row, setting_row};
use ui::slider::Slider;
use ui::switch::Switch;
use ui::text::heading;
use ui::tokens::ControlSize;

use super::appearance::{
  DEBOUNCE, DIM_RANGE, DIM_STEP, OPACITY_RANGE, OPACITY_STEP, Role, dim_label, opacity_label,
  theme_label,
};
use super::appearance_write::CUSTOM_THEME;
use super::settings::Settings;
use super::*;

/// The width of a slider in a setting's row.
const SLIDER_WIDTH: f32 = 160.0;
/// Room for a slider's value in words, wide enough for the longest, "100% lighter".
const VALUE_WIDTH: f32 = 88.0;
/// The most a wallpaper's file name takes beside its buttons before it is cut short.
const WALLPAPER_NAME_WIDTH: f32 = 120.0;
/// How far the choices under "Based on" are indented.
const BASE_INDENT: f32 = 20.0;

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
    rows.extend(self.render_window(workspace, colors, window, cx));
    rows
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
    // Blur is disabled while the window is opaque, so the note says why, and that a wallpaper
    // keeps its own glass then.
    let hint = match (see_through, workspace.config.wallpaper.is_some()) {
      (Some(_), _) => "The sidebar stays more opaque than the terminals.",
      (None, true) => {
        "Lower the opacity to see the desktop and use blur. The wallpaper still shows through \
         the terminals."
      }
      (None, false) => "Lower the opacity to see the desktop and use blur.",
    };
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
      Row::plain(setting_note(hint, colors)),
    ]
  }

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
          let row = focusable_row(("appearance-theme", index), handle, false, colors, window)
            .child(radio(selected, colors))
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
    let based_on = focusable_row(
      "appearance-base",
      &self.handles.base,
      self.choosing_base,
      colors,
      window,
    )
    .child(div().flex_1().child("Based on"))
    .child(caption(
      base.map_or_else(|| "Edited".to_string(), theme_label),
      colors,
    ))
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
        let row = focusable_row(
          ("appearance-base-option", index),
          handle,
          false,
          colors,
          window,
        )
        // Indented under "Based on", the row it opened from.
        .ml(px(BASE_INDENT))
        .child(radio(selected, colors))
        .child(theme_label(name))
        .on_click(cx.listener(move |settings, _, window, cx| {
          settings.start_custom_from(index, window, cx);
        }));
        Row::new(row, handle.is_focused(window))
      });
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
    std::iter::once(section_title("Colors"))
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
          .max_w(px(WALLPAPER_NAME_WIDTH))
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
