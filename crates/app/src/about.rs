//! The About window: the app's icon and name, its version, the connected core's version and a
//! button to the repository.

use gpui::{
  App, Bounds, Context, FocusHandle, Global, KeyDownEvent, SharedString, Subscription,
  TitlebarOptions, Window, WindowBounds, WindowHandle, WindowOptions, div, img, point, prelude::*,
  px, size,
};
use ui::button::{Button, ButtonVariant};
use ui::colors::Colors;
use ui::icons::ICON_EXTERNAL;
use ui::text::{note, title};
use ui::tokens::{TITLEBAR_HEIGHT, TRAFFIC_LIGHTS_LEFT, TRAFFIC_LIGHTS_TOP};

use crate::assets::APP_ICON_PATH;

const NAME: &str = "Visr";
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const REPOSITORY_URL: &str = "https://github.com/atleugim/visr";
const REPOSITORY_LABEL: &str = "GitHub";
/// The icon's box. Its picture has a transparent margin of a tenth on every side.
const ICON_SIZE: f32 = 76.0;
/// The title bar inset (40), the icon (76), the title (about 33), a gap of 4, the two version
/// lines (about 42), a gap of 20, the button (36) and 24 of bottom padding, rounded up to the 4 px
/// scale.
const WINDOW_HEIGHT: f32 = 276.0;

/// The open About window, kept so a second request focuses it instead of opening another.
struct AboutWindow(WindowHandle<About>);

impl Global for AboutWindow {}

/// The version of the herdr-core the app last connected to. It is absent until the first
/// connection, and the window then says so in its place.
struct CoreVersion(SharedString);

impl Global for CoreVersion {}

/// Records the core's version, read from its handshake, for the next About window to show.
pub(crate) fn set_core_version(version: &str, cx: &mut App) {
  cx.set_global(CoreVersion(version.to_string().into()));
}

/// Opens the About window, or brings the one that is open to the front.
pub(crate) fn open(cx: &mut App) {
  let open = cx.try_global::<AboutWindow>().map(|about| about.0);
  // A closed window fails the update, and then a new one opens.
  if let Some(handle) = open
    && handle
      .update(cx, |_, window, _| window.activate_window())
      .is_ok()
  {
    return;
  }
  let bounds = Bounds::centered(None, size(px(300.0), px(WINDOW_HEIGHT)), cx);
  let options = WindowOptions {
    window_bounds: Some(WindowBounds::Windowed(bounds)),
    titlebar: Some(TitlebarOptions {
      title: Some(format!("About {NAME}").into()),
      // Same as the main window: Windows keeps its native title bar.
      appears_transparent: cfg!(target_os = "macos"),
      traffic_light_position: Some(point(px(TRAFFIC_LIGHTS_LEFT), px(TRAFFIC_LIGHTS_TOP))),
    }),
    is_resizable: false,
    is_minimizable: false,
    ..Default::default()
  };
  let core_version = cx.try_global::<CoreVersion>().map(|core| core.0.clone());
  // GPUI opens the window on the next tick, so it is recorded as it is built. Nothing waits for
  // the open, and a failed one leaves the running app as it was.
  cx.open_window(options, |window, cx| {
    if let Some(handle) = window.window_handle().downcast::<About>() {
      cx.set_global(AboutWindow(handle));
    }
    cx.new(|cx| About::new(core_version, window, cx))
  })
  .detach();
}

/// The About window's content.
struct About {
  core_version: Option<SharedString>,
  /// The button is the only thing to focus, so it holds focus from the start: Escape reaches the
  /// window through it and Enter opens the repository.
  button_focus: FocusHandle,
  /// Repaints the window when the theme changes.
  _theme: Subscription,
}

impl About {
  fn new(core_version: Option<SharedString>, window: &mut Window, cx: &mut Context<Self>) -> Self {
    let button_focus = cx.focus_handle().tab_stop(true);
    window.focus(&button_focus, cx);
    let theme = cx.observe_global::<Colors>(|_, cx| cx.notify());
    Self {
      core_version,
      button_focus,
      _theme: theme,
    }
  }

  /// Escape closes the window, and the system hands focus back to the window it came from.
  fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, _: &mut Context<Self>) {
    // A held key repeats, and must not act again on the window it just opened from the menu.
    // Ctrl or Cmd with Escape is some other shortcut, which the window must not take as its own.
    let modifiers = &event.keystroke.modifiers;
    if event.is_held || modifiers.control || modifiers.platform {
      return;
    }
    if event.keystroke.key == "escape" {
      window.remove_window();
    }
  }
}

impl Render for About {
  fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
    let colors = Colors::active(cx);
    let core_version = match &self.core_version {
      Some(version) => format!("herdr-core {version}"),
      None => "herdr-core not connected".into(),
    };
    div()
      .id("about")
      .when_some(crate::ui_font(cx), |root, family| root.font_family(family))
      .on_key_down(cx.listener(Self::on_key_down))
      .size_full()
      .flex()
      .flex_col()
      .items_center()
      .pt(px(TITLEBAR_HEIGHT))
      .pb_6()
      .bg(colors.surface)
      .text_color(colors.text)
      .child(img(APP_ICON_PATH).size(px(ICON_SIZE)).flex_none())
      .child(title(NAME).pb_1())
      .child(note(format!("visr {VERSION}"), colors))
      .child(note(core_version, colors).pb_5())
      .child(
        Button::new(
          "about-repository",
          REPOSITORY_LABEL,
          ButtonVariant::Secondary,
        )
        .trailing_icon(ICON_EXTERNAL)
        .track_focus(&self.button_focus)
        .on_click(|_, _, cx| cx.open_url(REPOSITORY_URL)),
      )
  }
}
