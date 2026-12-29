//! The instructions a project gives its agents, such as `AGENTS.md`: which files there are for a
//! folder.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Where the files are inside each folder, in the order they are listed.
const NAMES: [&str; 4] = [
  "AGENTS.md",
  "CLAUDE.md",
  ".claude/CLAUDE.md",
  "CLAUDE.local.md",
];

/// One file of instructions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstructionFile {
  pub(crate) path: PathBuf,
  /// The folder it is in, from the project's own: `visr/crates/app`.
  pub(crate) folder: String,
}

/// The files that apply in `dir`, the closest first: its own and those of the folders above it, up
/// to the top of its repository. Outside a repository, only its own. A file reached by two names
/// is listed once.
pub(crate) fn find(dir: &Path) -> Vec<InstructionFile> {
  // A worktree and a submodule have a `.git` file instead of a folder.
  let top = dir
    .ancestors()
    .find(|folder| folder.join(".git").exists())
    .unwrap_or(dir);
  let mut seen = HashSet::new();
  let mut files = Vec::new();
  for folder in dir.ancestors() {
    for name in NAMES {
      let path = folder.join(name);
      if !path.is_file() || !seen.insert(path.canonicalize().unwrap_or_else(|_| path.clone())) {
        continue;
      }
      files.push(InstructionFile {
        folder: folder_from(top, &path),
        path,
      });
    }
    if folder == top {
      break;
    }
  }
  files
}

/// The folder of `path`, starting with the name of `top`.
fn folder_from(top: &Path, path: &Path) -> String {
  let folder = path.parent().unwrap_or(path);
  let base = top.parent().unwrap_or(top);
  let shown = folder.strip_prefix(base).unwrap_or(folder);
  shown.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
  use super::*;

  /// A folder of its own for one test, removed when it ends.
  struct Folder(PathBuf);

  impl Folder {
    fn new(name: &str) -> Self {
      let path =
        std::env::temp_dir().join(format!("visr-instructions-{name}-{}", std::process::id()));
      let _ = std::fs::remove_dir_all(&path);
      std::fs::create_dir_all(&path).expect("the temporary folder is writable");
      Self(path)
    }

    fn write(&self, name: &str, text: &str) {
      let path = self.0.join(name);
      std::fs::create_dir_all(path.parent().expect("a file is in a folder"))
        .expect("the temporary folder is writable");
      std::fs::write(path, text).expect("the temporary folder is writable");
    }
  }

  impl Drop for Folder {
    fn drop(&mut self) {
      let _ = std::fs::remove_dir_all(&self.0);
    }
  }

  fn found(root: &Path, dir: &Path) -> Vec<PathBuf> {
    find(dir)
      .into_iter()
      .map(|file| {
        file
          .path
          .strip_prefix(root)
          .expect("only files of the project are listed")
          .to_path_buf()
      })
      .collect()
  }

  #[test]
  fn the_closest_files_come_first_and_the_repository_is_the_limit() {
    let folder = Folder::new("order");
    folder.write("AGENTS.md", "outside");
    folder.write("project/.git/HEAD", "");
    folder.write("project/CLAUDE.md", "root");
    folder.write("project/AGENTS.md", "root");
    folder.write("project/.claude/CLAUDE.md", "root");
    folder.write("project/CLAUDE.local.md", "root");
    folder.write("project/src/deep/AGENTS.md", "deep");
    let deep = folder.0.join("project/src/deep");
    assert_eq!(
      found(&folder.0, &deep),
      [
        "project/src/deep/AGENTS.md",
        "project/AGENTS.md",
        "project/CLAUDE.md",
        "project/.claude/CLAUDE.md",
        "project/CLAUDE.local.md",
      ]
      .map(PathBuf::from)
    );
    assert_eq!(
      find(&deep)
        .iter()
        .map(|file| PathBuf::from(&file.folder))
        .collect::<Vec<_>>(),
      [
        "project/src/deep",
        "project",
        "project",
        "project/.claude",
        "project"
      ]
      .map(PathBuf::from)
    );
  }

  #[test]
  fn outside_a_repository_only_the_folder_itself_is_looked_at() {
    let folder = Folder::new("loose");
    folder.write("AGENTS.md", "above");
    folder.write("notes/CLAUDE.md", "here");
    assert_eq!(
      found(&folder.0, &folder.0.join("notes")),
      [PathBuf::from("notes/CLAUDE.md")]
    );
    assert!(find(&folder.0.join("missing")).is_empty());
  }

  #[cfg(unix)]
  #[test]
  fn a_link_to_a_listed_file_is_not_listed_again() {
    let folder = Folder::new("link");
    folder.write("AGENTS.md", "text");
    std::os::unix::fs::symlink("AGENTS.md", folder.0.join("CLAUDE.md"))
      .expect("the temporary folder takes links");
    assert_eq!(found(&folder.0, &folder.0), [PathBuf::from("AGENTS.md")]);
  }
}
