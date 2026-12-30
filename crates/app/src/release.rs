//! Visr's own releases on GitHub, and which one is the latest.

use crate::about::REPOSITORY_URL;
use crate::setup::install::curl;

/// The file of a release with the checksum of every other.
pub(crate) const CHECKSUMS: &str = "SHA256SUMS";

/// The end of the name of this machine's file in a release, after `visr-v` and the version. `None`
/// when releases have no build for it.
fn file_ending(os: &str, arch: &str) -> Option<&'static str> {
  match (os, arch) {
    ("macos", _) => Some("-macos-universal.dmg"),
    ("windows", "x86_64") => Some("-windows-x64.exe"),
    ("windows", "aarch64") => Some("-windows-arm64.exe"),
    _ => None,
  }
}

/// The page of a version, with what is new in it.
pub(crate) fn page(version: &str) -> String {
  format!("{REPOSITORY_URL}/releases/tag/v{version}")
}

/// The name of this machine's file in the release of a version.
pub(crate) fn file_name(version: &str) -> Option<String> {
  let ending = file_ending(std::env::consts::OS, std::env::consts::ARCH)?;
  Some(format!("visr-v{version}{ending}"))
}

/// Where a file of the release of a version is.
pub(crate) fn file_url(version: &str, name: &str) -> String {
  format!("{REPOSITORY_URL}/releases/download/v{version}/{name}")
}

/// The latest version with a build for this machine. It downloads, so call it off the UI thread.
/// The error is ready to show.
pub(crate) fn latest_version() -> Result<String, String> {
  // The checksums name every file with its version, so nothing else has to be asked.
  let sums = curl(&format!(
    "{REPOSITORY_URL}/releases/latest/download/{CHECKSUMS}"
  ))
  .map_err(
    |_| "Couldn't reach GitHub to look for a newer Visr. Check your connection and try again.",
  )?;
  file_ending(std::env::consts::OS, std::env::consts::ARCH)
    .and_then(|ending| version_in(&String::from_utf8_lossy(&sums), ending))
    .ok_or_else(|| "The latest release has no Visr for this computer.".to_string())
}

/// The checksum of the file called `name`, in lines of a checksum and a name.
pub(crate) fn checksum_in(sums: &str, name: &str) -> Option<String> {
  sums.lines().find_map(|line| {
    let (sum, listed) = line.split_once(char::is_whitespace)?;
    (listed.trim_start().trim_start_matches('*') == name).then(|| sum.to_ascii_lowercase())
  })
}

/// The version in the name of the file that ends in `ending`, in lines of a checksum and a name.
fn version_in(sums: &str, ending: &str) -> Option<String> {
  sums
    .lines()
    .filter_map(|line| line.split_whitespace().nth(1))
    .find_map(|name| {
      name
        .trim_start_matches('*')
        .strip_prefix("visr-v")?
        .strip_suffix(ending)
    })
    .filter(|version| is_plain_version(version))
    .map(str::to_string)
}

/// Whether it is only numbers and dots, so it can go into a link and on the screen.
pub(crate) fn is_plain_version(version: &str) -> bool {
  version
    .split('.')
    .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_version_comes_from_this_machines_file() {
    let sums = "\
b3eedfbe  visr-v0.5.1-licenses.zip
fe895e5b  visr-v0.5.1-macos-universal.dmg
bbb7fbe9 *visr-v0.5.1-windows-arm64.exe
";
    let version = |os, arch| version_in(sums, file_ending(os, arch)?);
    assert_eq!(version("macos", "aarch64").as_deref(), Some("0.5.1"));
    assert_eq!(version("windows", "aarch64").as_deref(), Some("0.5.1"));
    // The release has no file for it.
    assert_eq!(version("windows", "x86_64"), None);
    assert_eq!(version("linux", "x86_64"), None);
  }

  #[test]
  fn a_checksum_is_the_one_of_the_whole_name() {
    let sums = "00AA  visr-v1.0.0-a.dmg.old\n11BB  visr-v1.0.0-a.dmg\n22cc *visr-v1.0.0-b.exe\n";
    assert_eq!(
      checksum_in(sums, "visr-v1.0.0-a.dmg").as_deref(),
      Some("11bb")
    );
    assert_eq!(
      checksum_in(sums, "visr-v1.0.0-b.exe").as_deref(),
      Some("22cc")
    );
    assert_eq!(checksum_in(sums, "visr-v1.0.0-c.exe"), None);
  }

  #[test]
  fn an_odd_version_is_not_taken() {
    for name in [
      "visr-v../..-a",
      "visr-v-a",
      "visr-v1.2-rc-a",
      "other-v1.2.3-a",
    ] {
      assert_eq!(version_in(&format!("00  {name}"), "-a"), None, "{name}");
    }
  }
}
