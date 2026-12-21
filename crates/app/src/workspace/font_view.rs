//! The Font section of the settings window. The terminals' family and style are picked from
//! lists, and their size and line height are set each on its own, with the defaults to go back
//! to. The rest of the app has a family of its own.

use std::ops::RangeInclusive;

use config::{FontConfig, Weight};
use gpui::{FontWeight, font};
use ui::select::{Select, SelectOption};
use ui::slider::Slider;
use ui::tokens::MIN_HIT_HEIGHT;

use super::appearance::DEBOUNCE;
use super::appearance_view::{Row, section_title, setting_row, slider_with_value, text_button};
use super::settings::Settings;
use super::*;

/// The font sizes the slider covers, in logical pixels.
const SIZE_RANGE: RangeInclusive<f32> = 8.0..=32.0;
/// The line heights the slider covers, in logical pixels.
const LINE_HEIGHT_RANGE: RangeInclusive<f32> = 8.0..=64.0;
/// The size a font is measured at to tell whether it is monospaced.
const PROBE_SIZE: f32 = 16.0;
/// Wide enough for a long family name such as "Lilex Nerd Font Mono".
const SELECT_WIDTH: f32 = 220.0;
/// What the interface's Family list calls the system's own font.
const SYSTEM_FONT: &str = "System";

/// The installed families, once they have been looked up: all of them for the interface, and
/// the monospaced ones for the terminals.
pub(super) struct FontFamilies {
  all: Vec<SharedString>,
  monospaced: Vec<SharedString>,
}

/// What the Style list calls a weight.
fn weight_label(weight: Weight) -> &'static str {
  match weight {
    Weight::Thin => "Thin",
    Weight::ExtraLight => "Extra light",
    Weight::Light => "Light",
    Weight::Regular => "Regular",
    Weight::Medium => "Medium",
    Weight::Semibold => "Semibold",
    Weight::Bold => "Bold",
    Weight::ExtraBold => "Extra bold",
    Weight::Black => "Black",
  }
}

/// Whether `family` draws every letter the same width, as a terminal needs.
fn is_monospaced(text_system: &gpui::TextSystem, family: &str) -> bool {
  let id = text_system.resolve_font(&font(family.to_string()));
  let width = |letter| {
    text_system
      .advance(id, px(PROBE_SIZE), letter)
      .map(|advance| advance.width)
      .ok()
  };
  let narrow = width('i');
  narrow.is_some() && narrow == width('W') && narrow == width('m')
}

/// Each family as a choice drawn in its own letters.
fn family_options(families: &[SharedString]) -> Vec<SelectOption> {
  families
    .iter()
    .map(|family| SelectOption::new(family.clone()).font_family(family.clone()))
    .collect()
}

impl Settings {
  /// Looks up the installed families in the background, the first time the section opens.
  /// Hidden system families, whose names start with a dot, are left out.
  pub(super) fn load_font_families(&mut self, cx: &mut Context<Self>) {
    if self.font_families.is_some() || self._font_families_load.is_some() {
      return;
    }
    let text_system = cx.text_system().clone();
    self._font_families_load = Some(cx.spawn(async move |this, cx| {
      let families = cx
        .background_executor()
        .spawn(async move {
          let all: Vec<SharedString> = text_system
            .all_font_names()
            .into_iter()
            .filter(|name| !name.starts_with('.'))
            .map(SharedString::from)
            .collect();
          let monospaced = all
            .iter()
            .filter(|name| is_monospaced(&text_system, name))
            .cloned()
            .collect();
          FontFamilies { all, monospaced }
        })
        .await;
      let _ = this.update(cx, |settings, cx| {
        settings.font_families = Some(families);
        settings._font_families_load = None;
        cx.notify();
      });
    }));
  }

  /// Changes the terminals' font, and saves it after `delay`.
  fn set_font(&mut self, font: FontConfig, delay: Duration, cx: &mut Context<Self>) {
    let _ = self.workspace.update(cx, |workspace, window, cx| {
      workspace.set_font(font, delay, window, cx)
    });
    cx.notify();
  }

  /// The section's rows, flat, so the scrolling body can bring the focused one into view.
  pub(super) fn render_font(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    let font = &workspace.config.font;
    let mut rows = vec![Row::plain(section_title("Terminal", colors))];
    rows.extend(self.render_terminal_family(font, window, cx));
    rows.extend(self.render_sizes(font, colors, window, cx));
    rows.push(Row::plain(section_title("Interface", colors)));
    rows.push(self.render_ui_family(workspace.config.ui_font.as_deref(), window, cx));
    rows
  }

  /// The terminals' family and style, each picked from its list.
  fn render_terminal_family(
    &self,
    font: &FontConfig,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    let handles = &self.handles;
    let families = self
      .font_families
      .as_ref()
      .map_or(&[][..], |families| &families.monospaced[..]);
    let selected = families.iter().position(|name| **name == font.family);
    let family_this = cx.entity();
    let family_font = font.clone();
    let names = families.to_vec();
    let family = Select::new(
      "font-family",
      family_options(families),
      selected,
      px(SELECT_WIDTH),
      move |index, _, cx| {
        let Some(name) = names.get(index) else {
          return;
        };
        let font = FontConfig {
          family: name.to_string(),
          ..family_font.clone()
        };
        family_this.update(cx, |settings, cx| {
          settings.set_font(font, Duration::ZERO, cx)
        });
      },
    )
    // Until the list is read, and for a family that isn't monospaced, it shows the name.
    .placeholder(font.family.clone())
    .track_focus(&handles.font_family);

    let styles = Weight::ALL
      .into_iter()
      .map(|weight| {
        SelectOption::new(weight_label(weight))
          .font_family(font.family.clone())
          .font_weight(FontWeight(weight.value()))
      })
      .collect();
    let selected = Weight::ALL.iter().position(|weight| *weight == font.weight);
    let style_this = cx.entity();
    let style_font = font.clone();
    let style = Select::new(
      "font-style",
      styles,
      selected,
      px(SELECT_WIDTH),
      move |index, _, cx| {
        let Some(weight) = Weight::ALL.get(index).copied() else {
          return;
        };
        let font = FontConfig {
          weight,
          ..style_font.clone()
        };
        style_this.update(cx, |settings, cx| {
          settings.set_font(font, Duration::ZERO, cx)
        });
      },
    )
    .track_focus(&handles.font_style);
    vec![
      Row::new(
        setting_row("Family", family),
        handles.font_family.is_focused(window),
      ),
      Row::new(
        setting_row("Style", style),
        handles.font_style.is_focused(window),
      ),
    ]
  }

  /// The family for everything but the terminals: the system's, or any installed one.
  fn render_ui_family(&self, family: Option<&str>, window: &Window, cx: &Context<Self>) -> Row {
    let handle = &self.handles.ui_font;
    let families = self
      .font_families
      .as_ref()
      .map_or(&[][..], |families| &families.all[..]);
    let options = std::iter::once(SelectOption::new(SYSTEM_FONT))
      .chain(family_options(families))
      .collect();
    let selected = match family {
      None => Some(0),
      Some(family) => families
        .iter()
        .position(|name| **name == *family)
        .map(|index| index + 1),
    };
    let this = cx.entity();
    let names = families.to_vec();
    let select = Select::new(
      "ui-font-family",
      options,
      selected,
      px(SELECT_WIDTH),
      move |index, _, cx| {
        // The first choice is the system's font, then the families in order.
        let family = index
          .checked_sub(1)
          .and_then(|index| names.get(index))
          .map(|name| name.to_string());
        this.update(cx, |settings, cx| {
          settings.edit_workspace(cx, |workspace, cx| workspace.set_ui_font(family, cx));
        });
      },
    )
    .placeholder(family.unwrap_or(SYSTEM_FONT).to_string())
    .track_focus(handle);
    Row::new(setting_row("Family", select), handle.is_focused(window))
  }

  /// Size and line height, each on its own slider, then the defaults with Reset.
  fn render_sizes(
    &self,
    font: &FontConfig,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    let handles = &self.handles;
    let size_this = cx.entity();
    let size_font = font.clone();
    let size = Slider::new(
      "font-size",
      font.size,
      SIZE_RANGE,
      1.0,
      move |size, _, cx| {
        let font = FontConfig {
          size,
          ..size_font.clone()
        };
        size_this.update(cx, |settings, cx| settings.set_font(font, DEBOUNCE, cx));
      },
    )
    .track_focus(&handles.font_size);
    let size = Row::new(
      setting_row(
        "Size",
        slider_with_value(size, pixels_label(font.size), colors),
      ),
      handles.font_size.is_focused(window),
    );

    let height_this = cx.entity();
    let height_font = font.clone();
    let line_height = Slider::new(
      "font-line-height",
      font.line_height,
      LINE_HEIGHT_RANGE,
      1.0,
      move |line_height, _, cx| {
        let font = FontConfig {
          line_height,
          ..height_font.clone()
        };
        height_this.update(cx, |settings, cx| settings.set_font(font, DEBOUNCE, cx));
      },
    )
    .track_focus(&handles.line_height);
    let line_height = Row::new(
      setting_row(
        "Line height",
        slider_with_value(line_height, pixels_label(font.line_height), colors),
      ),
      handles.line_height.is_focused(window),
    );

    let default = &self.default_font;
    let reset = (font != default).then(|| {
      let default = default.clone();
      text_button("font-reset", "Reset", &handles.font_reset, colors, window).on_click(
        cx.listener(move |settings, _, _, cx| {
          settings.set_font(default.clone(), Duration::ZERO, cx)
        }),
      )
    });
    let defaults = Row::new(
      div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .min_h(px(MIN_HIT_HEIGHT))
        .px_2()
        .py_1()
        .text_size(px(12.0))
        .text_color(colors.text_muted)
        .child(format!(
          "Default: {} {}, {}, {} lines",
          default.family,
          weight_label(default.weight),
          pixels_label(default.size),
          pixels_label(default.line_height)
        ))
        .children(reset),
      handles.font_reset.is_focused(window),
    );
    vec![size, line_height, defaults]
  }
}

/// A size in whole pixels, as the sliders step: "14 px".
fn pixels_label(value: f32) -> String {
  format!("{} px", value.round())
}
