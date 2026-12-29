//! Installing a new version of Visr: downloading it, checking it, and putting it where the running
//! app is. Only the macOS app can do it for now. Everything here blocks, so call it off the UI
//! thread.

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::APP_ID;
use crate::release;
use crate::setup::install::{curl, private_dir};

/// The app inside the disk image and in the folders it goes through.
const APP: &str = "Visr.app";
/// Where a disk image is mounted, inside its folder.
const MOUNT: &str = "image";
/// The start of the name of the folder a download goes in.
const DOWNLOAD: &str = "visr-update";
/// The start of the name of the folder beside the app, where the new one waits to take its place.
const ASIDE: &str = ".visr-update";
/// A folder older than this was left by a Visr that quit halfway, not by one still at work.
const LEFT_BEHIND: Duration = Duration::from_secs(24 * 60 * 60);

/// A private folder that goes away with whoever holds it.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
  pub(crate) fn new() -> Result<Self, String> {
    private_dir(&std::env::temp_dir(), DOWNLOAD)
      .map(Self)
      .map_err(|error| format!("Couldn't make a folder for the download: {error}."))
  }

  fn image(&self) -> PathBuf {
    self.0.join("visr.dmg")
  }
}

impl Drop for Scratch {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.0);
  }
}

/// A new version, checked and ready to take the place of the running one.
pub(crate) struct Staged {
  scratch: Scratch,
  version: String,
}

/// The app this is running from, when it can be replaced. `None` for one run from the disk image,
/// from a folder this person can't write to, or outside an app, as with `cargo run`.
pub(crate) fn replaceable_app() -> Option<PathBuf> {
  if !cfg!(target_os = "macos") {
    return None;
  }
  let app = app_of(&std::env::current_exe().ok()?)?.to_path_buf();
  (is_writable(app.parent()?) && is_writable(&app)).then_some(app)
}

/// The app around an executable at `Some.app/Contents/MacOS/name`.
fn app_of(executable: &Path) -> Option<&Path> {
  let macos = executable.parent()?;
  let contents = macos.parent()?;
  let app = contents.parent()?;
  let is_app = macos.ends_with("Contents/MacOS") && app.extension() == Some(OsStr::new("app"));
  is_app.then_some(app)
}

/// Asked of the system, as permissions alone don't tell about a disk that can't be written to.
fn is_writable(path: &Path) -> bool {
  Command::new("/bin/test")
    .arg("-w")
    .arg(path)
    .status()
    .is_ok_and(|status| status.success())
}

/// Downloads the disk image of `version` into `scratch`. It has no time limit, as the file is big:
/// it gives up only when almost nothing arrives for a minute.
pub(crate) fn download_command(version: &str, scratch: &Scratch) -> Option<Command> {
  let mut command = Command::new("curl");
  command
    .args(["-fsSL", "--proto", "=https", "--proto-redir", "=https"])
    .args(["--connect-timeout", "30"])
    .args(["--speed-limit", "1000", "--speed-time", "60"])
    .arg("-o")
    .arg(scratch.image())
    .arg(release::file_url(version, &release::file_name(version)?));
  Some(command)
}

/// Checks the disk image downloaded into `scratch` and takes the app out of it. The error is ready
/// to show.
pub(crate) fn stage(version: &str, scratch: Scratch) -> Result<Staged, String> {
  remove_leftovers(&std::env::temp_dir(), DOWNLOAD, Some(&scratch.0));
  let sums = curl(&release::file_url(version, release::CHECKSUMS))
    .map_err(|_| "Couldn't reach GitHub to check the download. Try again.")?;
  unpack(version, scratch, &String::from_utf8_lossy(&sums))
}

/// Takes the app out of the disk image in `scratch`, once `sums` says it is the one released.
fn unpack(version: &str, scratch: Scratch, sums: &str) -> Result<Staged, String> {
  let image = scratch.image();
  let expected = release::file_name(version)
    .and_then(|name| release::checksum_in(sums, &name))
    .ok_or_else(|| format!("Visr {version} has no checksum to check the download with."))?;
  if !has_checksum(&image, &expected)? {
    return Err(format!(
      "The download of Visr {version} is damaged. Try again."
    ));
  }
  let app = scratch.0.join(APP);
  take_out(&image, &scratch.0.join(MOUNT), &app)
    .map_err(|reason| format!("Couldn't open the download: {reason}"))?;
  let _ = std::fs::remove_file(&image);
  check_app(&app, version)
    .map_err(|reason| format!("The download isn't the Visr that was expected: {reason}"))?;
  Ok(Staged {
    scratch,
    version: version.to_string(),
  })
}

fn has_checksum(file: &Path, expected: &str) -> Result<bool, String> {
  let args = ["-a".as_ref(), "256".as_ref(), file.as_os_str()];
  let summed = tool("/usr/bin/shasum", args)
    .map_err(|reason| format!("Couldn't check the download: {reason}"))?;
  Ok(summed.split_whitespace().next() == Some(expected))
}

/// Removes the folders in `parent` that a Visr which quit in the middle of an update left there,
/// but never `in_use`.
fn remove_leftovers(parent: &Path, prefix: &str, in_use: Option<&Path>) {
  let entries = std::fs::read_dir(parent).into_iter().flatten().flatten();
  for entry in entries {
    let path = entry.path();
    let is_ours = entry
      .file_name()
      .to_str()
      .and_then(|name| name.strip_prefix(prefix))
      .is_some_and(|rest| rest.starts_with('-'));
    // Not followed when it is a link.
    let is_old = entry.metadata().is_ok_and(|metadata| {
      metadata.is_dir()
        && metadata
          .modified()
          .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > LEFT_BEHIND))
    });
    if is_ours && is_old && in_use != Some(&path) {
      let mount = path.join(MOUNT);
      if mount.exists() {
        unmount(&mount);
      }
      let _ = std::fs::remove_dir_all(&path);
    }
  }
}

/// Copies the app out of the disk image, which is mounted at `mount` only meanwhile.
fn take_out(image: &Path, mount: &Path, app: &Path) -> Result<(), String> {
  let attach = [
    "attach",
    "-readonly",
    "-nobrowse",
    "-noautoopen",
    "-mountpoint",
  ];
  let args = attach.iter().map(OsStr::new);
  tool(
    "/usr/bin/hdiutil",
    args.chain([mount.as_os_str(), image.as_os_str()]),
  )?;
  let copied = copy_app(&mount.join(APP), app);
  unmount(mount);
  copied
}

fn unmount(mount: &Path) {
  let args = ["detach".as_ref(), "-force".as_ref(), mount.as_os_str()];
  let _ = tool("/usr/bin/hdiutil", args);
}

/// Copies an app with everything its signature covers.
fn copy_app(from: &Path, to: &Path) -> Result<(), String> {
  tool("/usr/bin/ditto", [from, to]).map(drop)
}

/// Whether the app is a whole Visr, of the version that was asked for.
fn check_app(app: &Path, version: &str) -> Result<(), String> {
  tool(
    "/usr/bin/codesign",
    ["--verify".as_ref(), "--strict".as_ref(), app.as_os_str()],
  )?;
  let plist = app.join("Contents/Info.plist");
  for (key, expected) in [
    ("CFBundleIdentifier", APP_ID),
    ("CFBundleShortVersionString", version),
  ] {
    let print = format!("Print :{key}");
    let found = tool(
      "/usr/libexec/PlistBuddy",
      ["-c".as_ref(), print.as_ref(), plist.as_os_str()],
    )?;
    if found.trim() != expected {
      return Err(format!("its {key} is {}.", found.trim()));
    }
  }
  Ok(())
}

/// Puts the new version where `app` is. The error is ready to show, and the app is still the old
/// one after it.
pub(crate) fn replace(staged: Staged, app: &Path) -> Result<(), String> {
  let failed = |reason: String| format!("Couldn't replace Visr: {reason}");
  let parent = app
    .parent()
    .ok_or_else(|| failed("it isn't in a folder.".into()))?;
  // Without the app, one of them may hold the only copy there is.
  if app.exists() {
    remove_leftovers(parent, ASIDE, None);
  }
  // Beside the app: a rename only works within a disk.
  let aside = private_dir(parent, ASIDE).map_err(|error| failed(error.to_string()))?;
  let new = aside.join("new.app");
  let old = aside.join("old.app");
  // Checked again: the download may have waited for days in the temporary folder, which macOS
  // empties of what is old.
  let swapped = copy_app(&staged.scratch.0.join(APP), &new)
    .and_then(|()| check_app(&new, &staged.version))
    .and_then(|()| swap(app, &new, &old));
  // An old app still there after a failure couldn't be put back.
  if swapped.is_ok() || !old.exists() {
    let _ = std::fs::remove_dir_all(&aside);
  }
  swapped.map_err(failed)
}

/// Moves `app` to `old` and `new` to where it was, or leaves things as they were.
fn swap(app: &Path, new: &Path, old: &Path) -> Result<(), String> {
  let said = |error: io::Error| error.to_string();
  std::fs::rename(app, old).map_err(said)?;
  let Err(error) = std::fs::rename(new, app) else {
    return Ok(());
  };
  match std::fs::rename(old, app) {
    Ok(()) => Err(said(error)),
    Err(_) => Err(format!("{error}. Your Visr is now at {}.", old.display())),
  }
}

/// Runs a program of the system and returns what it says. The error is the last thing it complained
/// about.
fn tool<S: AsRef<OsStr>>(
  program: &str,
  args: impl IntoIterator<Item = S>,
) -> Result<String, String> {
  let output = Command::new(program)
    .args(args)
    .stdin(Stdio::null())
    .output()
    .map_err(|error| format!("couldn't run {program}: {error}"))?;
  if output.status.success() {
    return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
  }
  let said = String::from_utf8_lossy(&output.stderr);
  Err(match said.lines().last() {
    Some(line) => line.trim().to_string(),
    None => format!("{program} failed."),
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn only_an_executable_in_an_app_has_one() {
    let app = |path| app_of(Path::new(path));
    assert_eq!(
      app("/Applications/Visr.app/Contents/MacOS/visr"),
      Some(Path::new("/Applications/Visr.app"))
    );
    assert_eq!(app("/code/visr/target/debug/visr"), None);
    assert_eq!(app("/code/Contents/MacOS/visr"), None);
  }

  fn folder_with(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::create_dir(&path).expect("a new folder");
    std::fs::write(path.join("name"), name).expect("a new file");
    path
  }

  fn name_in(path: &Path) -> String {
    std::fs::read_to_string(path.join("name")).expect("the file is there")
  }

  #[test]
  fn a_swap_puts_the_new_app_in_place() {
    let scratch = Scratch::new().expect("a folder");
    let app = folder_with(&scratch.0, "app");
    let new = folder_with(&scratch.0, "new");
    let old = scratch.0.join("old");
    assert_eq!(swap(&app, &new, &old), Ok(()));
    assert_eq!(name_in(&app), "new");
    assert_eq!(name_in(&old), "app");
  }

  #[test]
  fn a_failed_swap_leaves_the_old_app() {
    let scratch = Scratch::new().expect("a folder");
    let app = folder_with(&scratch.0, "app");
    let missing = scratch.0.join("missing");
    assert!(swap(&app, &missing, &scratch.0.join("old")).is_err());
    assert_eq!(name_in(&app), "app");
  }
}

/// With the system's own programs, which only macOS has.
#[cfg(all(test, target_os = "macos"))]
mod macos_tests {
  use std::fs::{self, File};
  use std::time::SystemTime;

  use super::*;

  /// Makes a signed app in `dir`.
  fn app_in(dir: &Path, name: &str, id: &str, version: &str) -> PathBuf {
    let app = dir.join(name);
    let macos = app.join("Contents/MacOS");
    fs::create_dir_all(&macos).expect("a new folder");
    fs::copy("/usr/bin/true", macos.join("visr")).expect("a program to copy");
    let plist = format!(
      "<plist version=\"1.0\"><dict><key>CFBundleExecutable</key><string>visr</string>\
       <key>CFBundleIdentifier</key><string>{id}</string>\
       <key>CFBundleShortVersionString</key><string>{version}</string></dict></plist>"
    );
    fs::write(app.join("Contents/Info.plist"), plist).expect("a new file");
    let sign = ["--force", "--sign", "-"].iter().map(OsStr::new);
    tool("/usr/bin/codesign", sign.chain([app.as_os_str()])).expect("signed");
    app
  }

  fn staged(id: &str, version: &str) -> Staged {
    let scratch = Scratch::new().expect("a folder");
    app_in(&scratch.0, APP, id, version);
    Staged {
      scratch,
      version: "2.0.0".into(),
    }
  }

  fn names_in(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).expect("the folder is there").flatten();
    entries
      .map(|entry| entry.file_name().to_string_lossy().into_owned())
      .collect()
  }

  #[test]
  fn only_the_right_checksum_is_taken() {
    let scratch = Scratch::new().expect("a folder");
    fs::write(scratch.image(), "visr").expect("a new file");
    let sum = "8387b31d4f230ccfd5386b4270b41f1748e56d2dfef470e3b924bd121632e724";
    assert_eq!(has_checksum(&scratch.image(), sum), Ok(true));
    fs::write(scratch.image(), "vis").expect("written");
    assert_eq!(has_checksum(&scratch.image(), sum), Ok(false));
  }

  #[test]
  fn only_a_whole_visr_of_the_version_is_taken() {
    let scratch = Scratch::new().expect("a folder");
    let app = app_in(&scratch.0, APP, APP_ID, "2.0.0");
    assert_eq!(check_app(&app, "2.0.0"), Ok(()));
    assert!(check_app(&app, "2.0.1").is_err());
    let other = app_in(&scratch.0, "Other.app", "dev.other.app", "2.0.0");
    assert!(check_app(&other, "2.0.0").is_err());
    fs::remove_file(app.join("Contents/MacOS/visr")).expect("removed");
    assert!(check_app(&app, "2.0.0").is_err());
  }

  /// A download of version 2.0.0, and its line in the checksums.
  fn download() -> (Scratch, String) {
    let scratch = Scratch::new().expect("a folder");
    let source = scratch.0.join("source");
    fs::create_dir(&source).expect("a new folder");
    app_in(&source, APP, APP_ID, "2.0.0");
    let image = scratch.image();
    let create = ["create", "-quiet", "-format", "UDRO", "-srcfolder"]
      .iter()
      .map(OsStr::new);
    let args = create.chain([source.as_os_str(), image.as_os_str()]);
    tool("/usr/bin/hdiutil", args).expect("a disk image");
    let args = ["-a".as_ref(), "256".as_ref(), image.as_os_str()];
    let summed = tool("/usr/bin/shasum", args).expect("a checksum");
    let sum = summed.split_whitespace().next().expect("a checksum");
    let name = release::file_name("2.0.0").expect("a build for macOS");
    (scratch, format!("{sum}  {name}\n"))
  }

  #[test]
  fn the_app_comes_out_of_the_disk_image() {
    let (scratch, sums) = download();
    let staged = unpack("2.0.0", scratch, &sums).unwrap_or_else(|error| panic!("{error}"));
    let folder = &staged.scratch.0;
    assert_eq!(check_app(&folder.join(APP), "2.0.0"), Ok(()));
    // Unmounted, so the folder can go.
    assert!(!folder.join(MOUNT).join(APP).exists());
  }

  #[test]
  fn a_disk_image_with_another_checksum_is_not_opened() {
    let scratch = Scratch::new().expect("a folder");
    fs::write(scratch.image(), "visr").expect("a new file");
    let name = release::file_name("2.0.0").expect("a build for macOS");
    let sums = format!("{}  {name}\n", "0".repeat(64));
    // Opening it would fail with another message.
    let error = unpack("2.0.0", scratch, &sums).err();
    assert_eq!(
      error.as_deref(),
      Some("The download of Visr 2.0.0 is damaged. Try again.")
    );
  }

  #[test]
  fn a_good_app_replaces_the_old_one() {
    let folder = Scratch::new().expect("a folder");
    let app = app_in(&folder.0, APP, APP_ID, "1.0.0");
    assert_eq!(replace(staged(APP_ID, "2.0.0"), &app), Ok(()));
    assert_eq!(check_app(&app, "2.0.0"), Ok(()));
    assert_eq!(names_in(&folder.0), [APP]);
  }

  #[test]
  fn a_bad_app_leaves_the_old_one() {
    let emptied = staged(APP_ID, "2.0.0");
    let program = emptied.scratch.0.join(APP).join("Contents/MacOS/visr");
    fs::remove_file(program).expect("removed");
    for staged in [
      emptied,
      staged(APP_ID, "3.0.0"),
      staged("dev.other", "2.0.0"),
    ] {
      let folder = Scratch::new().expect("a folder");
      let app = app_in(&folder.0, APP, APP_ID, "1.0.0");
      assert!(replace(staged, &app).is_err());
      assert_eq!(check_app(&app, "1.0.0"), Ok(()));
      assert_eq!(names_in(&folder.0), [APP]);
    }
  }

  #[test]
  fn an_old_app_left_aside_stays_while_the_app_is_missing() {
    let folder = Scratch::new().expect("a folder");
    let aside = folder.0.join(".visr-update-1");
    let old = app_in(&aside, "old.app", APP_ID, "1.0.0");
    let dir = File::open(&aside).expect("opened");
    dir
      .set_modified(SystemTime::now() - LEFT_BEHIND * 2)
      .expect("dated");
    assert!(replace(staged(APP_ID, "2.0.0"), &folder.0.join(APP)).is_err());
    assert!(old.exists());
    assert_eq!(names_in(&folder.0), [".visr-update-1"]);
  }

  #[test]
  fn only_old_leftovers_are_removed() {
    let folder = Scratch::new().expect("a folder");
    let long_ago = SystemTime::now() - LEFT_BEHIND * 2;
    for name in [
      ".visr-update-1",
      ".visr-update-2",
      ".visr-updates",
      "Visr.app",
    ] {
      let path = folder.0.join(name);
      fs::create_dir(&path).expect("a new folder");
      let dir = File::open(&path).expect("opened");
      dir.set_modified(long_ago).expect("dated");
    }
    fs::create_dir(folder.0.join(".visr-update-3")).expect("a new folder");
    let in_use = folder.0.join(".visr-update-2");
    remove_leftovers(&folder.0, ASIDE, Some(&in_use));
    let mut names = names_in(&folder.0);
    names.sort();
    assert_eq!(
      names,
      [
        ".visr-update-2",
        ".visr-update-3",
        ".visr-updates",
        "Visr.app"
      ]
    );
  }
}
