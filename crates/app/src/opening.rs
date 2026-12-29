//! What the system asks Visr to open: a terminal named when it starts, and folders, dropped on its
//! icon or opened with it. Also what the installer has to say when it opens Visr again.

use std::path::PathBuf;

use hc_client::chan::{Receiver, Sender, channel};

use crate::release::is_plain_version;
use crate::self_update::FAILED_ARGUMENT;

/// What to open once the workspace is there, and the folders that come later.
pub(crate) struct Opening {
  /// The address of the terminal to show first.
  pub(crate) terminal: Option<String>,
  pub(crate) folders: Receiver<PathBuf>,
  /// The version of Visr that the Windows installer has just failed to install.
  pub(crate) failed_update: Option<String>,
}

impl Opening {
  /// Reads the program's arguments. Windows starts Visr with the full path of each folder dropped
  /// on its icon, so a full path is never a terminal's address. The sender is for the folders
  /// macOS hands over while Visr runs.
  pub(crate) fn from_args(args: impl Iterator<Item = String>) -> (Self, Sender<PathBuf>) {
    let (sender, folders) = channel();
    let mut terminal = None;
    let mut failed_update = None;
    for arg in args {
      if let Some(version) = arg.strip_prefix(FAILED_ARGUMENT) {
        failed_update = is_plain_version(version).then(|| version.to_string());
        continue;
      }
      let path = PathBuf::from(&arg);
      if path.is_absolute() {
        sender.send(path);
      } else if terminal.is_none() {
        terminal = Some(arg);
      }
    }
    let opening = Self {
      terminal,
      folders,
      failed_update,
    };
    (opening, sender)
  }
}

/// The path a `file://` URL from the system names, or `None` for any other URL.
pub(crate) fn file_url_path(url: &str) -> Option<PathBuf> {
  let path = url.strip_prefix("file://")?;
  let path = path.strip_prefix("localhost").unwrap_or(path);
  if !path.starts_with('/') {
    return None;
  }
  let mut bytes = Vec::with_capacity(path.len());
  let mut rest = path.as_bytes();
  while let [first, tail @ ..] = rest {
    if *first == b'%' {
      let hex = std::str::from_utf8(tail.get(..2)?).ok()?;
      bytes.push(u8::from_str_radix(hex, 16).ok()?);
      rest = &tail[2..];
    } else {
      bytes.push(*first);
      rest = tail;
    }
  }
  String::from_utf8(bytes).ok().map(PathBuf::from)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn file_urls_name_their_path() {
    let path = |url| file_url_path(url);
    assert_eq!(
      path("file:///Users/me/My%20code/a%C3%B1o/"),
      Some(PathBuf::from("/Users/me/My code/año/"))
    );
    assert_eq!(path("file://localhost/tmp"), Some(PathBuf::from("/tmp")));
    assert_eq!(path("https://example.com/tmp"), None);
    assert_eq!(path("file://server/share"), None);
    assert_eq!(path("file:///bad%2"), None);
    assert_eq!(path("file:///bad%zz"), None);
  }

  #[test]
  fn a_failed_update_is_not_a_terminal() {
    let opening = |arg: &str| Opening::from_args([arg.to_string()].into_iter()).0;
    let failed = opening("--update-failed=1.2.3");
    assert_eq!(failed.failed_update.as_deref(), Some("1.2.3"));
    assert_eq!(failed.terminal, None);
    assert_eq!(opening("--update-failed=../x").failed_update, None);
  }

  #[test]
  fn a_full_path_is_a_folder_and_anything_else_a_terminal() {
    let folder = std::env::temp_dir();
    let args = ["t1".to_string(), folder.to_string_lossy().into_owned()];
    let (opening, sender) = Opening::from_args(args.into_iter());
    drop(sender);
    assert_eq!(opening.terminal.as_deref(), Some("t1"));
    assert_eq!(opening.folders.recv().ok(), Some(folder));
    assert!(opening.folders.recv().is_err());
  }
}
