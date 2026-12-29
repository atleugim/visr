//! Looking for newer versions of Visr and herdr-core on its own, and the dot that says one waits.

use std::time::SystemTime;

use gpui::Div;
use hc_proto::PROTOCOL_GENERATION;

use super::settings::{Section, open_settings_on};
use super::*;
use crate::about::VERSION;
use crate::release;
use crate::setup::install;
use crate::setup::manifest::{self, Plan};

/// How long after a look the next one is due.
const LOOK_AGAIN: Duration = Duration::from_secs(24 * 60 * 60);
/// How often it is checked whether a look is due. Timers stop while the computer sleeps, so a single
/// one of a day could take many. A look that failed is tried again after this too.
const CHECK_DUE: Duration = Duration::from_secs(60 * 60);

fn latest_core() -> Result<Option<Plan>, String> {
  if install::running_as_root() {
    return Ok(None);
  }
  let manifest = install::fetch_manifest(&install::releases_url())?;
  let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
  Ok(manifest::check(&manifest, PROTOCOL_GENERATION, os, arch).ok())
}

/// Whether a look is due, `last` being when the last one that worked was. A clock set back makes it
/// due too.
fn is_due(last: Option<SystemTime>, now: SystemTime) -> bool {
  last.is_none_or(|last| {
    now
      .duration_since(last)
      .map_or(true, |past| past >= LOOK_AGAIN)
  })
}

/// A small dot in the accent color that says an update is waiting.
pub(super) fn update_dot(colors: Colors) -> Div {
  dot(Some(colors.button_primary))
}

impl Workspace {
  /// Looks for newer versions now and once a day, in the background, unless the person turned it
  /// off. A failed look stays quiet: Settings can look again by hand.
  pub(super) fn watch_updates(&mut self, cx: &mut Context<Self>) {
    if !self.config.check_for_updates {
      self._update_watch = None;
      return;
    }
    self._update_watch = Some(cx.spawn(async move |this, cx| {
      loop {
        // Two tasks, so turning the looks off during the first stops the second.
        let Ok(looked) = this.read_with(cx, |workspace, _| workspace.core_looked) else {
          return;
        };
        if is_due(looked, SystemTime::now()) {
          let found = cx
            .background_executor()
            .spawn(async { latest_core() })
            .await;
          if let Ok(plan) = found {
            let _ = this.update(cx, |workspace, cx| workspace.looked_at_core(plan, cx));
          }
        }
        let Ok(looked) = this.read_with(cx, |workspace, _| workspace.visr_looked) else {
          return;
        };
        if is_due(looked, SystemTime::now()) {
          let found = cx
            .background_executor()
            .spawn(async { release::latest_version() })
            .await;
          if let Ok(version) = found {
            let _ = this.update(cx, |workspace, cx| workspace.looked_at_visr(version, cx));
          }
        }
        cx.background_executor().timer(CHECK_DUE).await;
      }
    }));
  }

  /// Notes the latest herdr-core a look found, `None` when it can't be installed here. The next
  /// look for it is due in a day.
  pub(super) fn looked_at_core(&mut self, latest: Option<Plan>, cx: &mut Context<Self>) {
    self.latest_core = latest;
    self.core_looked = Some(SystemTime::now());
    cx.notify();
  }

  /// Notes the latest Visr a look found. The next look for it is due in a day.
  pub(super) fn looked_at_visr(&mut self, latest: String, cx: &mut Context<Self>) {
    self.latest_visr = Some(latest);
    self.visr_looked = Some(SystemTime::now());
    cx.notify();
  }

  /// The latest herdr-core, when it is newer than the one connected now.
  pub(super) fn core_update(&self) -> Option<&Plan> {
    self
      .latest_core
      .as_ref()
      .filter(|plan| manifest::is_newer(&plan.version, &self.client.hello().version))
  }

  /// The latest Visr, when it is newer than this one.
  pub(super) fn visr_update(&self) -> Option<&str> {
    self
      .latest_visr
      .as_deref()
      .filter(|version| manifest::is_newer(version, VERSION))
  }

  /// Whether to show the dot. Never with the looks turned off, even for an update found by hand.
  pub(super) fn shows_update_dot(&self) -> bool {
    self.config.check_for_updates && (self.core_update().is_some() || self.visr_update().is_some())
  }

  /// Opens Settings for a click on it in this window: on Updates while one is waiting, which is what
  /// the dot beside it is about.
  pub(super) fn open_settings_for_dot(&self, cx: &mut App) {
    let waiting = self.shows_update_dot();
    // Deferred: a window can't be opened or brought forward while this one is being updated.
    cx.defer(move |cx| {
      if waiting {
        open_settings_on(Section::Updates, cx);
      } else {
        open_settings(cx);
      }
    });
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_look_is_due_once_a_day() {
    let last = SystemTime::UNIX_EPOCH + LOOK_AGAIN;
    assert!(is_due(None, last));
    assert!(!is_due(Some(last), last + CHECK_DUE));
    assert!(is_due(Some(last), last + LOOK_AGAIN));
    assert!(is_due(Some(last), SystemTime::UNIX_EPOCH));
  }
}
