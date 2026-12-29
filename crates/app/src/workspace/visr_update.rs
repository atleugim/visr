//! Visr's own rows in the Updates section of the settings window: its version, looking for a newer
//! one, and where to get it.

use ui::link::Link;
use ui::row::setting_row;
use ui::switch::Switch;

use super::appearance_view::{Row, setting_note, setting_warning, text_button};
use super::explained::Explained;
use super::settings::Settings;
use super::updates::CHECK_LABEL;
use super::*;
use crate::about::{REPOSITORY_URL, VERSION};
use crate::release;

/// Where looking for a newer Visr by hand is. The version found is the workspace's to know.
#[derive(Default)]
enum State {
  #[default]
  Idle,
  Checking,
  UpToDate,
  Failed {
    message: String,
    /// The last look that worked, as of this failure.
    looked: Option<Looked>,
  },
}

/// The look for a newer Visr made from the settings window.
#[derive(Default)]
pub(super) struct VisrUpdate {
  state: State,
  _task: Option<Task<()>>,
}

impl VisrUpdate {
  /// Why the last look failed, until a later one works. `last_looked` is the last that worked.
  fn failure(&self, last_looked: Option<Looked>) -> Option<&str> {
    match &self.state {
      State::Failed { message, looked } if *looked == last_looked => Some(message),
      _ => None,
    }
  }
}

impl Settings {
  fn check_visr_update(&mut self, cx: &mut Context<Self>) {
    if matches!(self.visr_update.state, State::Checking) {
      return;
    }
    self.visr_update.state = State::Checking;
    let started = Instant::now();
    self.visr_update._task = Some(cx.spawn(async move |this, cx| {
      let latest = cx
        .background_executor()
        .spawn(async { release::latest_version() })
        .await;
      let _ = this.update(cx, |settings, cx| {
        settings.visr_update.state = match latest {
          Ok(version) => {
            settings.edit_workspace(cx, |workspace, cx| {
              workspace.looked_at_visr(version, started, cx)
            });
            State::UpToDate
          }
          Err(message) => State::Failed {
            message,
            looked: settings
              .workspace
              .read(cx)
              .ok()
              .and_then(|workspace| workspace.visr_looked),
          },
        };
        cx.notify();
      });
    }));
    cx.notify();
  }

  /// Whether Visr looks for updates on its own.
  pub(super) fn render_update_checks(
    &self,
    workspace: &Workspace,
    window: &Window,
    cx: &Context<Self>,
  ) -> Row {
    let handle = &self.handles.check_for_updates;
    let this = cx.entity();
    let switch = Switch::new(
      "updates-automatic",
      workspace.config.check_for_updates,
      move |on, _, cx| {
        this.update(cx, |settings, cx| {
          settings.edit_workspace(cx, |workspace, cx| workspace.set_check_for_updates(on, cx));
        });
      },
    )
    .track_focus(handle);
    self.explained_row(
      "Check for updates automatically",
      Explained::UpdateChecks,
      switch,
      handle.is_focused(window),
      window,
    )
  }

  /// Visr's version with what can be done about it, and how that is going.
  pub(super) fn render_visr_update(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    let handles = &self.handles;
    let newer = workspace.visr_update();
    let failure = self.visr_update.failure(workspace.visr_looked);
    let is_checking = matches!(self.visr_update.state, State::Checking);
    let label = if is_checking {
      "Checking…"
    } else if failure.is_some() {
      "Try again"
    } else {
      CHECK_LABEL
    };
    let (link, url) = match newer {
      Some(version) => ("What's new", release::page(version)),
      None => ("View releases", format!("{REPOSITORY_URL}/releases")),
    };
    let check = text_button("updates-visr", label, &handles.visr_update)
      .sized_for(CHECK_LABEL)
      .on_click(cx.listener(|settings, _, _, cx| settings.check_visr_update(cx)));
    let row = Row::new(
      setting_row(
        "Visr",
        div()
          .flex()
          .items_center()
          .gap_3()
          .child(Link::new("updates-releases", link, url).track_focus(&handles.releases))
          .child(
            div()
              .flex()
              .items_center()
              .gap_2()
              .child(div().text_color(colors.text_muted).child(VERSION))
              .child(check),
          ),
      ),
      handles.releases.is_focused(window) || handles.visr_update.is_focused(window),
    );
    let status = match newer {
      Some(version) => Some(available(version)),
      None if is_checking => Some("Looking for a newer Visr…".to_string()),
      None if failure.is_some() => None,
      None if matches!(self.visr_update.state, State::UpToDate) => {
        Some("Visr is up to date.".to_string())
      }
      None => Some("New versions are downloaded from GitHub.".to_string()),
    };
    let status = status.map(|text| Row::plain(setting_note(text, colors)).under_previous());
    let failure =
      failure.map(|text| Row::plain(setting_warning(text.to_string(), colors)).under_previous());
    std::iter::once(row).chain(status).chain(failure).collect()
  }
}

/// How to get a newer Visr, as it doesn't install it itself.
fn available(version: &str) -> String {
  let how = if cfg!(target_os = "macos") {
    "Download it from GitHub, or run brew upgrade if you installed Visr with Homebrew."
  } else {
    "Download it from GitHub."
  };
  format!("Visr {version} is available. {how}")
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_failure_shows_until_a_later_look_works() {
    let looked = Looked {
      started: Instant::now(),
      at: SystemTime::now(),
    };
    let update = VisrUpdate {
      state: State::Failed {
        message: "No network.".into(),
        looked: Some(looked),
      },
      _task: None,
    };
    assert_eq!(update.failure(Some(looked)), Some("No network."));
    let later = Looked {
      started: looked.started + Duration::from_secs(1),
      ..looked
    };
    assert_eq!(update.failure(Some(later)), None);
  }
}
