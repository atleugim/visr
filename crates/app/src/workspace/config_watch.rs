//! Watches `config.toml` so edits apply as they are saved.

use super::file_watch::FileWatch;
use super::*;

/// The running watch. Dropping it stops the watcher and cancels the task that reacts to it.
pub(super) struct ConfigWatch {
  _task: Task<()>,
}

impl Workspace {
  /// Starts watching `config.toml`; each change looks at the file the way a window activation does.
  /// `None` when the system can't watch the folder: the window activation check still applies edits.
  pub(super) fn watch_config(window: &Window, cx: &mut Context<Self>) -> Option<ConfigWatch> {
    let watch = FileWatch::new(&[config::config_path()])?;
    let task = cx.spawn_in(window, async move |this, cx| {
      loop {
        watch.changed().await;
        let updated = this.update_in(cx, |workspace, window, cx| {
          workspace.check_config(window, cx)
        });
        if updated.is_err() {
          break;
        }
      }
    });
    Some(ConfigWatch { _task: task })
  }
}
