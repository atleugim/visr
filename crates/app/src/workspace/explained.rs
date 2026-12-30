//! What the settings whose name doesn't say it all do, in the words their (i) shows.

use ui::info_tip::{InfoTip, explained};
use ui::row::setting_row;

use super::appearance_view::Row;
use super::settings::Settings;
use super::*;

/// A setting with an explanation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Explained {
  GraphView,
  CopyOnSelect,
  UpdateChecks,
  CustomBase,
  Dim,
}

impl Explained {
  /// How many there are, for one focus handle each.
  pub(super) const COUNT: usize = Explained::Dim as usize + 1;

  fn text(self) -> &'static str {
    match self {
      Explained::GraphView => {
        "Shows a session and the agents it started as a map. Turn it off to see them as a list in \
         the sidebar."
      }
      Explained::CopyOnSelect => {
        "Copies the text you select in a terminal as soon as you let go of the mouse. In programs \
         that use the mouse themselves, hold Shift while you select."
      }
      Explained::UpdateChecks => {
        "Looks for new versions of Visr and herdr-core when Visr opens and once a day. A dot beside \
         Settings says there is one. Nothing is installed without you."
      }
      Explained::CustomBase => {
        "Pick a theme to start from, then change the colors you want. Picking another one starts \
         over."
      }
      Explained::Dim => "Makes your image darker or lighter, so text is easier to read.",
    }
  }
}

impl Settings {
  /// A setting's row with its explanation beside its name. `focused` is whether the keyboard is on
  /// its control.
  pub(super) fn explained_row(
    &self,
    name: &'static str,
    setting: Explained,
    control: impl IntoElement,
    focused: bool,
    window: &Window,
  ) -> Row {
    let handle = &self.handles.explained[setting as usize];
    let tip = InfoTip::new(("explained", setting as usize), setting.text(), handle);
    Row::new(
      setting_row(explained(name, tip), control),
      focused || handle.is_focused(window),
    )
  }
}
