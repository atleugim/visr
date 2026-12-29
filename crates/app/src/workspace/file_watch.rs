//! Tells when a file, or any of a few, changes, whoever changes it, with no polling.

use std::ffi::OsString;
use std::future::poll_fn;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

/// Whether the file changed since the last time someone was told, and who waits to be told. A
/// burst of events (an editor writing, renaming) sets the flag once.
#[derive(Default)]
struct Signal {
  changed: bool,
  waker: Option<Waker>,
}

/// The running watch on some files. Dropping it stops it.
pub(super) struct FileWatch {
  _watcher: RecommendedWatcher,
  signal: Arc<Mutex<Signal>>,
}

impl FileWatch {
  /// `None` when the system can't watch the folder of one of them.
  pub(super) fn new(paths: &[PathBuf]) -> Option<Self> {
    let mut folders: Vec<&Path> = paths.iter().filter_map(|path| path.parent()).collect();
    folders.dedup();
    let signal = Arc::new(Mutex::new(Signal::default()));
    let mut watcher = notify::recommended_watcher({
      let signal = Arc::clone(&signal);
      let names: Vec<OsString> = paths
        .iter()
        .filter_map(|path| Some(path.file_name()?.to_owned()))
        .collect();
      move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        let touches_file = event
          .paths
          .iter()
          .filter_map(|path| path.file_name())
          .any(|changed| names.iter().any(|name| name == changed));
        if event.kind.is_access() || !touches_file {
          return;
        }
        let waker = {
          let mut signal = signal.lock().unwrap();
          signal.changed = true;
          signal.waker.take()
        };
        if let Some(waker) = waker {
          waker.wake();
        }
      }
    })
    .ok()?;
    // The folder, not the file: editors save by replacing the file, which ends a watch on it.
    for folder in folders {
      watcher.watch(folder, RecursiveMode::NonRecursive).ok()?;
    }
    Some(Self {
      _watcher: watcher,
      signal,
    })
  }

  /// Waits for the next change, or returns at once when there was one since the last wait.
  pub(super) async fn changed(&self) {
    poll_fn(|context| {
      let mut signal = self.signal.lock().unwrap();
      if std::mem::take(&mut signal.changed) {
        return Poll::Ready(());
      }
      signal.waker = Some(context.waker().clone());
      Poll::Pending
    })
    .await;
  }
}
