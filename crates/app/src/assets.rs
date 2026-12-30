//! The assets the window serves: Visr's icon, Solar controls, Symbols file icons, the logos of
//! agents and models, and the editors' logos (Simple Icons, CC0) with their own notice in `assets/icons/editors`.

use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

macro_rules! editors {
  ($($name:literal),* $(,)?) => {
    &[$((
      concat!("icons/editors/", $name, ".svg"),
      include_bytes!(concat!("../assets/icons/editors/", $name, ".svg")) as &[u8],
    )),*]
  };
}

const EDITORS: &[(&str, &[u8])] =
  editors!["cursor", "sublime", "vscode", "vscodium", "windsurf", "zed"];

/// Where the window finds Visr's own icon.
pub(crate) const APP_ICON_PATH: &str = "icons/visr.png";
/// Visr's icon, rounded, at 512 px, made by `scripts/icons.sh`.
pub(crate) const APP_ICON: &[u8] = include_bytes!("../../../packaging/macos/dock.png");

/// Serves the bundled icons to the window, with a different namespace for each set.
pub(crate) struct Assets;

impl AssetSource for Assets {
  fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
    let bytes = ui::icons::solar(path)
      .or_else(|| ui::icons::shape(path))
      .or_else(|| ui::file_icons::symbol(path))
      .or_else(|| ui::logos::logo(path))
      .or_else(|| {
        EDITORS
          .iter()
          .find(|(known, _)| *known == path)
          .map(|(_, bytes)| *bytes)
      })
      .or_else(|| (path == APP_ICON_PATH).then_some(APP_ICON));
    Ok(bytes.map(Cow::Borrowed))
  }

  fn list(&self, _path: &str) -> gpui::Result<Vec<SharedString>> {
    Ok(Vec::new())
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn solar_assets_are_served_alongside_file_icons_and_editor_logos() {
    for path in [
      "icons/solar/folder.svg",
      "icons/solar/settings.svg",
      ui::icons::ICON_DOT,
      "icons/editors/vscode.svg",
      "icons/editors/zed.svg",
      ui::logos::Logo::Claude.path(),
      APP_ICON_PATH,
      ui::file_icons::file("main.rs").as_ref(),
    ] {
      assert!(Assets.load(path).expect("asset lookup").is_some(), "{path}");
    }
    assert!(
      Assets
        .load("icons/solar/missing.svg")
        .expect("lookup")
        .is_none()
    );
  }
}
