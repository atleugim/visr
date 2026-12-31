//! The Updates section of the settings window, and herdr-core's part of it: looking for a newer one
//! and installing it with its official installer. The installer restarts the core with the terminals
//! still running, and the workspace reconnects on its own.

use std::path::PathBuf;

use gpui::ClipboardItem;
use hc_proto::PROTOCOL_GENERATION;
use ui::card::log_box;
use ui::row::setting_row;

use super::appearance_view::{Row, setting_note, setting_warning, text_button};
use super::settings::Settings;
use super::*;
use crate::setup::install::{self, Cancel, Event};
use crate::setup::manifest::{self, Manifest, Plan};
use crate::setup::{override_warning, refusal_message};

/// The section's buttons at rest: the longest of their labels, so they keep this one's width.
pub(super) const CHECK_LABEL: &str = "Check for updates";
/// How much of the installer's output the section shows.
const LOG_LINES: usize = 8;
/// What is kept of the installer's output, for Copy log.
const LOG_KEPT: usize = 5000;
/// How often the installer's output is read while it runs.
const LOG_POLL: Duration = Duration::from_millis(100);

/// Where looking for and installing an update is.
enum State {
  Idle,
  Checking,
  UpToDate,
  Available(Plan),
  Installing(Plan),
  Installed(String),
  Failed { message: String, retry: Retry },
  Unsupported(String),
}

/// What Try again does after a failure.
#[derive(Clone)]
enum Retry {
  Check,
  Install(Plan),
}

/// The update of herdr-core, from the check to the end of the install. Dropping it, as when the
/// settings window closes, stops a running installer.
pub(super) struct Updates {
  state: State,
  /// What the installer said, as it said it.
  log: Vec<String>,
  cancel: Option<Cancel>,
  /// Where the installer was saved, removed when it is over.
  scratch: Option<PathBuf>,
  _task: Option<Task<()>>,
}

impl Updates {
  pub(super) fn new() -> Self {
    Self {
      state: State::Idle,
      log: Vec::new(),
      cancel: None,
      scratch: None,
      _task: None,
    }
  }

  /// Forgets the installer's copy and its running program.
  fn cleanup(&mut self) {
    self.cancel = None;
    if let Some(dir) = self.scratch.take() {
      let _ = std::fs::remove_dir_all(dir);
    }
  }

  /// Ends the program and what it started, then forgets it.
  fn stop(&mut self) {
    if let Some(cancel) = &self.cancel {
      cancel.cancel();
    }
    self.cleanup();
  }
}

impl Drop for Updates {
  fn drop(&mut self) {
    self.stop();
  }
}

/// What the list of releases says about the core at `current`.
fn judge(listed: Result<Manifest, String>, current: &str) -> State {
  let manifest = match listed {
    Ok(manifest) => manifest,
    Err(message) => {
      return State::Failed {
        message,
        retry: Retry::Check,
      };
    }
  };
  let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
  match manifest::check(&manifest, PROTOCOL_GENERATION, os, arch) {
    Ok(plan) if manifest::is_newer(&plan.version, current) => State::Available(plan),
    Ok(_) => State::UpToDate,
    Err(refusal) => State::Unsupported(refusal_message(refusal)),
  }
}

/// Whether what the section shows gives way to a known update to `version`. One that was just
/// installed is still known until the workspace connects to it.
fn gives_way(state: &State, version: &str) -> bool {
  match state {
    State::Idle
    | State::UpToDate
    | State::Available(_)
    | State::Failed {
      retry: Retry::Check,
      ..
    } => true,
    State::Installed(installed) => installed != version,
    State::Checking
    | State::Installing(_)
    | State::Unsupported(_)
    | State::Failed {
      retry: Retry::Install(_),
      ..
    } => false,
  }
}

impl Settings {
  /// Shows the update the workspace knows of, unless the section is busy with one.
  pub(super) fn note_core_update(&mut self, cx: &App) {
    let found = self
      .workspace
      .read(cx)
      .ok()
      .and_then(|workspace| workspace.core_update().cloned());
    if let Some(plan) = found
      && gives_way(&self.updates.state, &plan.version)
    {
      self.updates.state = State::Available(plan);
    }
  }

  /// The version of the core the workspace is connected to.
  fn core_version(&self, cx: &App) -> Option<String> {
    let workspace = self.workspace.read(cx).ok()?;
    Some(workspace.client.hello().version.clone())
  }

  /// Does what the section's button says for the state it is in.
  fn update_action(&mut self, cx: &mut Context<Self>) {
    match &self.updates.state {
      State::Checking => {}
      State::Available(plan) => {
        let plan = plan.clone();
        self.install_update(plan, cx);
      }
      State::Installing(plan) => {
        let plan = plan.clone();
        self.cancel_update(plan, cx);
      }
      State::Failed {
        retry: Retry::Install(plan),
        ..
      } => {
        let plan = plan.clone();
        self.install_update(plan, cx);
      }
      _ => self.check_update(cx),
    }
  }

  fn check_update(&mut self, cx: &mut Context<Self>) {
    if install::running_as_root() {
      self.updates.state = State::Unsupported(
        "Open Visr as yourself, not as an administrator: herdr-core installs for one person."
          .into(),
      );
      cx.notify();
      return;
    }
    let current = self.core_version(cx).unwrap_or_default();
    self.updates.state = State::Checking;
    self.updates.log.clear();
    let started = Instant::now();
    self.updates._task = Some(cx.spawn(async move |this, cx| {
      let listed = cx
        .background_executor()
        .spawn(async move { install::fetch_manifest(&install::releases_url()) })
        .await;
      let _ = this.update(cx, |settings, cx| {
        settings.updates.state = judge(listed, &current);
        let latest = match &settings.updates.state {
          State::Available(plan) => Some(Some(plan.clone())),
          State::UpToDate | State::Unsupported(_) => Some(None),
          _ => None,
        };
        // The rest of the app shows it too.
        if let Some(latest) = latest {
          settings.edit_workspace(cx, |workspace, cx| {
            workspace.looked_at_core(latest, started, cx);
          });
        }
        // What the app knows still stands after a failed look, or one that a later look overtook.
        settings.note_core_update(cx);
        cx.notify();
      });
    }));
    cx.notify();
  }

  fn install_update(&mut self, plan: Plan, cx: &mut Context<Self>) {
    self.updates.state = State::Installing(plan.clone());
    self.updates.log.clear();
    self.updates.cancel = None;
    self.updates._task = Some(cx.spawn(async move |this, cx| {
      let prepared = cx
        .background_executor()
        .spawn({
          let plan = plan.clone();
          async move { install::prepare(&plan) }
        })
        .await;
      // Started here, in the foreground, so a task dropped while downloading leaves nothing
      // running.
      let started = prepared.and_then(|(dir, command)| match install::run(command) {
        Ok(started) => Ok((dir, started)),
        Err(error) => {
          let _ = std::fs::remove_dir_all(&dir);
          Err(format!("Couldn't run the installer: {error}"))
        }
      });
      let (dir, (events, cancel)) = match started {
        Ok(started) => started,
        Err(message) => {
          let _ = this.update(cx, |settings, cx| {
            settings.fail_update(message, Retry::Install(plan), cx);
          });
          return;
        }
      };
      let _ = this.update(cx, |settings, _| {
        settings.updates.scratch = Some(dir);
        settings.updates.cancel = Some(cancel);
      });
      loop {
        let mut lines = Vec::new();
        let mut finished = None;
        while let Ok(event) = events.try_recv() {
          match event {
            Event::Line(line) => lines.push(line),
            Event::Finished(status) => {
              finished = Some(status);
              break;
            }
          }
        }
        let done = finished.is_some();
        let plan = plan.clone();
        let updated = this.update(cx, |settings, cx| {
          let log = &mut settings.updates.log;
          log.extend(lines);
          log.drain(..log.len().saturating_sub(LOG_KEPT));
          let Some(status) = finished else {
            cx.notify();
            return;
          };
          settings.updates.cleanup();
          match install::install_outcome(status) {
            Ok(()) => {
              settings.updates.state = State::Installed(plan.version);
              cx.notify();
            }
            Err(message) => settings.fail_update(message, Retry::Install(plan), cx),
          }
        });
        if done || updated.is_err() {
          return;
        }
        cx.background_executor().timer(LOG_POLL).await;
      }
    }));
    cx.notify();
  }

  fn cancel_update(&mut self, plan: Plan, cx: &mut Context<Self>) {
    self.updates._task = None;
    self.updates.stop();
    self.fail_update(
      "Stopped. The installer may have got part of the way, and running it again picks up \
       from there."
        .into(),
      Retry::Install(plan),
      cx,
    );
  }

  fn fail_update(&mut self, message: String, retry: Retry, cx: &mut Context<Self>) {
    self.updates.state = State::Failed { message, retry };
    cx.notify();
  }

  /// The section's rows, flat, so the scrolling body can bring the focused one into view.
  pub(super) fn render_updates(
    &self,
    workspace: &Workspace,
    colors: Colors,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    let handles = &self.handles;
    let updates = &self.updates;
    let label = match &updates.state {
      State::Checking => "Checking…",
      State::Available(_) => "Update",
      State::Installing(_) => "Cancel",
      State::Failed { .. } => "Try again",
      _ => CHECK_LABEL,
    };
    let (status, warning) = match &updates.state {
      State::Idle => (
        "Your terminals keep running through an update.".into(),
        false,
      ),
      State::Checking => ("Looking for a newer herdr-core…".into(), false),
      State::UpToDate => ("herdr-core is up to date.".into(), false),
      State::Available(plan) => (format!("herdr-core {} is available.", plan.version), false),
      State::Installing(plan) => (format!("Installing herdr-core {}…", plan.version), false),
      State::Installed(version) => (
        format!("herdr-core {version} is installed. Your terminals kept running."),
        false,
      ),
      State::Failed { message, .. } => (message.clone(), true),
      State::Unsupported(message) => (message.clone(), true),
    };
    let version = self.core_version(cx).unwrap_or_default();
    let action = text_button("updates-action", label, &handles.update)
      .sized_for(CHECK_LABEL)
      .on_click(cx.listener(|settings, _, _, cx| settings.update_action(cx)));
    let core = Row::new(
      setting_row(
        "herdr-core",
        div()
          .flex()
          .items_center()
          .gap_2()
          .child(div().text_color(colors.text_muted).child(version))
          .child(action),
      ),
      handles.update.is_focused(window),
    );
    let status = Row::plain(if warning {
      setting_warning(status, colors)
    } else {
      setting_note(status, colors)
    })
    .under_previous();
    let releases = install::releases_url();
    let source = matches!(updates.state, State::Available(_))
      .then(|| override_warning(&releases))
      .flatten()
      .map(|text| Row::plain(setting_warning(text, colors)).under_previous());
    let shown_log = matches!(updates.state, State::Installing(_) | State::Failed { .. })
      && !updates.log.is_empty();
    let log = shown_log.then(|| {
      let lines = &updates.log[updates.log.len().saturating_sub(LOG_LINES)..];
      Row::plain(log_box(lines, colors).mx_2()).under_previous()
    });
    let copy = (shown_log && matches!(updates.state, State::Failed { .. })).then(|| {
      let text = updates.log.join("\n");
      let button = text_button("updates-copy", "Copy log", &handles.copy)
        .confirms_copy()
        .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.clone())));
      Row::new(
        div().flex().px_2().py_1().child(button),
        handles.copy.is_focused(window),
      )
      .under_previous()
    });
    std::iter::once(self.render_update_checks(workspace, window, cx))
      .chain(self.render_visr_update(workspace, colors, window, cx))
      .chain([core, status])
      .chain(source)
      .chain(log)
      .chain(copy)
      .collect()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_known_update_replaces_only_what_it_makes_old() {
    let failed_check = State::Failed {
      message: String::new(),
      retry: Retry::Check,
    };
    for state in [State::Idle, State::UpToDate, failed_check] {
      assert!(gives_way(&state, "0.2.0"));
    }
    assert!(!gives_way(&State::Checking, "0.2.0"));
    assert!(!gives_way(&State::Installed("0.2.0".into()), "0.2.0"));
    assert!(gives_way(&State::Installed("0.2.0".into()), "0.3.0"));
  }
}
