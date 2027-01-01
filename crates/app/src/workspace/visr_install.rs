//! Installing a newer Visr from Settings, from the download to the restart. It belongs to the
//! workspace, so it goes on when the settings window closes.

use super::settings::{Section, open_settings_on};
use super::*;
use crate::about::VERSION;
use crate::self_update::{self, Scratch, Staged};
use crate::setup::install::{self, Cancel};

/// Where the install of a newer Visr is.
#[derive(Default)]
pub(super) enum Step {
  #[default]
  NotStarted,
  Downloading(Cancel),
  /// The download is being checked and unpacked.
  Checking,
  Ready(Staged),
  Replacing,
  Failed(String),
}

/// The install of a newer Visr.
#[derive(Default)]
pub(super) struct VisrInstall {
  /// What the new version takes the place of, once known to be possible.
  app: Option<PathBuf>,
  version: String,
  pub(super) step: Step,
  _look: Option<Task<()>>,
  _task: Option<Task<()>>,
}

impl VisrInstall {
  /// Whether this copy of Visr can install a newer one.
  pub(super) fn is_possible(&self) -> bool {
    self.app.is_some()
  }

  /// Whether an install has begun and hasn't failed. It goes on even if its version stops being the
  /// latest.
  pub(super) fn is_under_way(&self) -> bool {
    !matches!(self.step, Step::NotStarted | Step::Failed(_))
  }

  /// The version being installed.
  pub(super) fn version(&self) -> &str {
    &self.version
  }

  /// Ends a download that is running.
  fn stop(&mut self) {
    if let Step::Downloading(cancel) = std::mem::take(&mut self.step) {
      cancel.cancel();
    }
    self._task = None;
  }
}

impl Drop for VisrInstall {
  fn drop(&mut self) {
    self.stop();
  }
}

impl Workspace {
  /// Finds out, in the background, whether the running app can be replaced.
  pub(super) fn look_for_visr_app(&mut self, cx: &mut Context<Self>) {
    self.visr_install._look = Some(cx.spawn(async move |this, cx| {
      let app = cx
        .background_executor()
        .spawn(async { self_update::replaceable_app() })
        .await;
      let _ = this.update(cx, |workspace, cx| {
        workspace.visr_install.app = app;
        cx.notify();
      });
    }));
  }

  /// Says that the installer, which ran while Visr was closed, couldn't install `version`. It shows
  /// where the person asked for it, with the button to try again.
  pub(super) fn visr_install_failed(&mut self, version: String, cx: &mut Context<Self>) {
    let message =
      format!("Couldn't install Visr {version}, so this is still {VERSION}. Try again.");
    // Known without a look, which may be turned off or fail.
    self.latest_visr = Some(version);
    if self.visr_update().is_none() {
      return;
    }
    self.visr_install.step = Step::Failed(message);
    // Deferred: this window is still being made.
    cx.defer(|cx| open_settings_on(Section::Updates, cx));
  }

  /// Does what the button beside Visr says once there is a newer one: installs it, stops the
  /// download, or restarts into it.
  pub(super) fn visr_install_action(&mut self, cx: &mut Context<Self>) {
    match std::mem::take(&mut self.visr_install.step) {
      Step::NotStarted | Step::Failed(_) => self.download_visr(cx),
      Step::Ready(staged) => self.restart_into(staged, cx),
      Step::Downloading(cancel) => {
        self.visr_install.step = Step::Downloading(cancel);
        self.visr_install.stop();
      }
      // Checking can't be cancelled: a late click on Cancel would land on the restart.
      step @ (Step::Checking | Step::Replacing) => self.visr_install.step = step,
    }
    cx.notify();
  }

  fn download_visr(&mut self, cx: &mut Context<Self>) {
    let Some(version) = self.visr_update().map(str::to_string) else {
      return;
    };
    self.visr_install.version = version.clone();
    // Started here, in the foreground, so stopping always finds the program to stop.
    let started = Scratch::new().and_then(|scratch| {
      let command = self_update::download_command(&version, &scratch)
        .ok_or("This release has no Visr for this computer.")?;
      let (events, cancel) =
        install::run(command).map_err(|error| format!("Couldn't start the download: {error}."))?;
      Ok((scratch, events, cancel))
    });
    let (scratch, events, cancel) = match started {
      Ok(started) => started,
      Err(message) => {
        self.visr_install.step = Step::Failed(message);
        return;
      }
    };
    self.visr_install.step = Step::Downloading(cancel);
    self.visr_install._task = Some(cx.spawn(async move |this, cx| {
      let downloaded = cx
        .background_executor()
        .spawn(async move { self_update::finish_download(&events, scratch) })
        .await;
      let going_on = this.update(cx, |workspace, cx| {
        workspace.visr_install.step = if downloaded.is_some() {
          Step::Checking
        } else {
          Step::Failed(format!(
            "Couldn't download Visr {version}. Check your connection and try again."
          ))
        };
        cx.notify();
        downloaded
      });
      let Ok(Some(scratch)) = going_on else {
        return;
      };
      let staged = cx
        .background_executor()
        .spawn(async move { self_update::stage(&version, scratch) })
        .await;
      let _ = this.update(cx, |workspace, cx| {
        workspace.visr_install.step = staged.map_or_else(Step::Failed, Step::Ready);
        cx.notify();
      });
    }));
  }

  /// Puts the new version in place of this one and opens it. On Windows the installer does both
  /// once Visr has quit. The terminals run in the core, so they keep going.
  fn restart_into(&mut self, staged: Staged, cx: &mut Context<Self>) {
    let Some(app) = self.visr_install.app.clone() else {
      return;
    };
    self.visr_install.step = Step::Replacing;
    self.visr_install._task = Some(cx.spawn(async move |this, cx| {
      let replaced = cx
        .background_executor()
        .spawn({
          let app = app.clone();
          async move {
            let replaced = self_update::replace(staged, &app);
            // On Windows the installer does it, once it has installed.
            if replaced.is_ok() && !cfg!(windows) {
              self_update::register(&app);
            }
            replaced
          }
        })
        .await;
      let _ = this.update(cx, |workspace, cx| match replaced {
        Ok(()) if cfg!(windows) => cx.quit(),
        Ok(()) => {
          // Named, as the system may still know this process by the app that was moved away.
          cx.set_restart_path(app);
          cx.restart();
        }
        Err(message) => {
          workspace.visr_install.step = Step::Failed(message);
          cx.notify();
        }
      });
    }));
  }
}
