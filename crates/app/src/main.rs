//! The `visr` binary: opens the window and wires the app together.

// Release builds on Windows open no console window next to the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod about;
mod agents;
mod assets;
mod connection;
#[cfg(test)]
mod design_rules;
#[cfg(target_os = "macos")]
mod dock;
mod editors;
mod git;
mod html;
mod input;
mod instructions;
mod markdown;
mod menu;
mod opening;
mod release;
mod selection;
mod self_update;
mod setup;
mod sounds;
mod startup;
mod stay_above;
mod terminal_view;
mod tree;
mod unshifted;
mod wallpaper;
mod workspace;

use std::borrow::Cow;

use config::{Config, LoadedTheme};
use connection::Connection;
use gpui::{
  App, Bounds, Global, SharedString, Task, TitlebarOptions, WindowAppearance,
  WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowOptions, point, prelude::*, px,
  size,
};
use opening::{Opening, file_url_path};
use setup::{Launch, Setup};
use startup::{StartupError, startup_message};
use terminal_view::TerminalColors;
use theme::Appearance;
use ui::tokens::{TRAFFIC_LIGHTS_LEFT, TRAFFIC_LIGHTS_TOP};
use workspace::Workspace;

/// How Windows knows Visr, for its notifications and its place in the taskbar. The installer's
/// shortcut names the same one (`scripts/windows/visr.iss`), and it is also the macOS bundle's.
const APP_ID: &str = "dev.visr.app";

/// How wide the sidebar opens, and the right panel too, so the columns beside the panes match.
const SIDEBAR_WIDTH: f32 = 280.0;

/// The default font ships inside the binary, so every machine renders the same without installing
/// anything. Licensed under the SIL OFL 1.1: see assets/fonts/LICENSE.txt, and NOTICE.txt for the
/// Nerd Fonts glyphs.
const FONTS: [&[u8]; 4] = [
  include_bytes!("../assets/fonts/LilexNerdFontMono-Regular.ttf"),
  include_bytes!("../assets/fonts/LilexNerdFontMono-Bold.ttf"),
  include_bytes!("../assets/fonts/LilexNerdFontMono-Italic.ttf"),
  include_bytes!("../assets/fonts/LilexNerdFontMono-BoldItalic.ttf"),
];

fn main() {
  ui::motion::check_reduce_motion();
  let connection = Connection::open();
  let (opening, folders) = Opening::from_args(std::env::args().skip(1));
  let (config, config_error) = match Config::load(&config::config_path()) {
    Ok(config) => (config, None),
    Err(error) => (Config::defaults(), Some(error.to_string())),
  };

  let app = gpui_platform::application().with_assets(assets::Assets);
  ui::motion::start_clock();
  // macOS hands over the folders dropped on the icon, also the ones Visr was started with. Set
  // before the app runs, as those come before its first window.
  app.on_open_urls(move |urls| {
    for path in urls.iter().filter_map(|url| file_url_path(url)) {
      folders.send(path);
    }
  });
  app.run(move |cx: &mut App| {
    cx.set_app_identity(APP_ID, "Visr");
    let fonts = FONTS.iter().map(|font| Cow::Borrowed(*font)).collect();
    cx.text_system()
      .add_fonts(fonts)
      .expect("load the bundled fonts");
    menu::install(&config.keys, cx);
    set_ui_font(&config, cx);
    #[cfg(target_os = "macos")]
    dock::show_icon_outside_bundle();
    cx.on_window_closed(|cx, _| {
      if cx.windows().is_empty() {
        cx.quit();
      }
    })
    .detach();
    // The theme is in place before any window exists, so the first frame already draws with it.
    let loaded = LoadedTheme::load(
      &config.theme,
      system_appearance(cx.window_appearance()),
      &config::themes_dir(),
    );
    install_theme(&loaded.theme, cx);
    // Shown once, when the window opens.
    let theme_notice = notice(&config.messages, &loaded.messages);
    let bounds = Bounds::centered(None, size(px(1100.0), px(700.0)), cx);
    let options = WindowOptions {
      window_bounds: Some(WindowBounds::Windowed(bounds)),
      titlebar: Some(TitlebarOptions {
        title: Some("Visr".into()),
        // Windows keeps its native title bar: drawing our own needs the caption buttons too.
        appears_transparent: cfg!(target_os = "macos"),
        traffic_light_position: Some(point(px(TRAFFIC_LIGHTS_LEFT), px(TRAFFIC_LIGHTS_TOP))),
      }),
      window_background: window_background(&config.window),
      ..Default::default()
    };
    match connection {
      Ok(connection) => expect_opened(
        cx.open_window(options, move |window, cx| {
          cx.new(|cx| {
            Workspace::new(
              connection,
              opening,
              config,
              config_error,
              theme_notice,
              window,
              cx,
            )
          })
        }),
        cx,
      ),
      // Missing or out of date, herdr-core is something Visr can install.
      Err(error) => match setup::reason(&error) {
        Some(reason) => {
          let launch = Launch {
            opening,
            config,
            config_error,
            theme_notice,
          };
          expect_opened(
            cx.open_window(options, move |window, cx| {
              cx.new(|cx| Setup::new(reason, launch, window, cx))
            }),
            cx,
          );
        }
        None => {
          let message = startup_message(&error);
          expect_opened(
            cx.open_window(options, move |_, cx| cx.new(|_| StartupError { message })),
            cx,
          );
        }
      },
    }
    cx.activate(true);
  });
}

/// Makes `theme` the one every window draws with.
pub(crate) fn install_theme(theme: &theme::Theme, cx: &mut App) {
  ui::colors::install(&theme.ui, cx);
  cx.set_global(TerminalColors::new(&theme.terminal));
}

/// Waits for the first window, which GPUI opens on the next tick, and stops the app when it can't
/// be opened, as there is nothing else to show. Detached: nothing owns the app's first window.
fn expect_opened<V: 'static, E: std::fmt::Debug + 'static>(
  opened: Task<Result<WindowHandle<V>, E>>,
  cx: &App,
) {
  cx.spawn(async move |_| {
    opened.await.expect("open the window");
  })
  .detach();
}

/// The window's background for `look`: opaque unless the terminals are see-through. macOS blurs
/// what shows through by a radius set on the window itself (see `stay_above::set_blur`); Windows
/// uses the system's blur.
pub(crate) fn window_background(look: &config::WindowLook) -> WindowBackgroundAppearance {
  let system_blur = cfg!(windows) && look.blur;
  match (look.see_through().is_some(), system_blur) {
    (false, _) => WindowBackgroundAppearance::Opaque,
    (true, false) => WindowBackgroundAppearance::Transparent,
    (true, true) => WindowBackgroundAppearance::Blurred,
  }
}

/// The family the app's own text is drawn in, from `ui_font`; `None` draws it in the system's.
struct UiFont(Option<SharedString>);

impl Global for UiFont {}

/// Uses `config`'s `ui_font` in every window from the next frame. Does nothing when it is the
/// family already in use.
pub(crate) fn set_ui_font(config: &Config, cx: &mut App) {
  let family = config.ui_font.clone().map(SharedString::from);
  if cx
    .try_global::<UiFont>()
    .is_some_and(|font| font.0 == family)
  {
    return;
  }
  cx.set_global(UiFont(family));
  cx.refresh_windows();
}

/// The family set by `ui_font`, which each window's root applies to the text inside it.
pub(crate) fn ui_font(cx: &App) -> Option<SharedString> {
  cx.try_global::<UiFont>()?.0.clone()
}

/// The family a text field outside the window's text style draws in: the app's own.
pub(crate) fn ui_font_family(window: &gpui::Window, cx: &App) -> SharedString {
  ui_font(cx).unwrap_or_else(|| window.text_style().font_family)
}

/// Which built-in theme the system appearance asks for.
pub(crate) fn system_appearance(appearance: WindowAppearance) -> Appearance {
  match appearance {
    WindowAppearance::Light | WindowAppearance::VibrantLight => Appearance::Light,
    WindowAppearance::Dark | WindowAppearance::VibrantDark => Appearance::Dark,
  }
}

/// The banner text for what the config file and the theme left out, or `None` when all applied.
pub(crate) fn notice(config: &[String], theme: &[String]) -> Option<SharedString> {
  let messages: Vec<&str> = config.iter().chain(theme).map(String::as_str).collect();
  (!messages.is_empty()).then(|| messages.join("\n").into())
}

#[cfg(test)]
mod tests {
  use config::WindowLook;
  use gpui::WindowBackgroundAppearance;

  use super::window_background;

  #[test]
  fn the_window_is_see_through_only_below_full_opacity() {
    let look = |opacity, blur| WindowLook { opacity, blur };
    let blurred = if cfg!(windows) {
      WindowBackgroundAppearance::Blurred
    } else {
      WindowBackgroundAppearance::Transparent
    };
    assert_eq!(
      window_background(&look(None, true)),
      WindowBackgroundAppearance::Opaque
    );
    assert_eq!(
      window_background(&look(Some(1.0), true)),
      WindowBackgroundAppearance::Opaque
    );
    assert_eq!(
      window_background(&look(Some(0.5), false)),
      WindowBackgroundAppearance::Transparent
    );
    assert_eq!(window_background(&look(Some(0.5), true)), blurred);
  }
}
