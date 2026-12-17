//! Quit and Settings as GPUI actions, so their keys work in every window, and the macOS app
//! menu that shows them.

use config::{Action, KeyPress, Keymap};
use gpui::{App, KeyBinding, Menu, MenuItem, actions};

use crate::workspace::open_settings;
use crate::{about, input};

actions!(visr, [About, OpenSettings, Quit]);

/// Registers the actions once and binds their keys. The setup screen is not under the workspace,
/// so on every platform this is what makes the Quit key work there.
pub(crate) fn install(keys: &Keymap, cx: &mut App) {
  cx.on_action(|_: &Quit, cx| cx.quit());
  if cfg!(target_os = "macos") {
    cx.on_action(|_: &About, cx| about::open(cx));
    // Deferred: while the action is dispatched its window is borrowed, and it may be Settings.
    cx.on_action(|_: &OpenSettings, cx| cx.defer(open_settings));
  }
  bind(keys, cx);
}

/// Binds the actions' keys and sets the macOS menu that shows them, replacing what was bound
/// before, so a config reload that changes the Settings key leaves no old key behind. Quit's key
/// is always the platform default.
pub(crate) fn bind(keys: &Keymap, cx: &mut App) {
  cx.clear_key_bindings();
  let press = keys
    .binding(Action::Quit)
    .expect("quit always has its platform key");
  cx.bind_keys([binding(press, Quit, cx)]);
  // The menu is set after the bindings because it reads the shortcuts from them.
  if cfg!(target_os = "macos") {
    if let Some(press) = keys.binding(Action::OpenSettings) {
      cx.bind_keys([binding(press, OpenSettings, cx)]);
    }
    cx.set_menus(vec![Menu {
      name: "Visr".into(),
      disabled: false,
      items: vec![
        MenuItem::action("About Visr", About),
        MenuItem::separator(),
        MenuItem::action("Settings…", OpenSettings),
        MenuItem::separator(),
        MenuItem::action("Quit Visr", Quit),
      ],
    }]);
  }
}

/// `press` as a GPUI binding for `action`. The config only accepts keys GPUI can parse.
fn binding(press: &KeyPress, action: impl gpui::Action, cx: &App) -> KeyBinding {
  let keystroke = input::gpui_keystroke(press);
  KeyBinding::load(&keystroke, Box::new(action), None, false, None, cx)
    .expect("the config only accepts keys GPUI can parse")
}
