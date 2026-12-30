//! Visr's own releases on GitHub, and which one is the latest.

use minisign_verify::{PublicKey, Signature};

use crate::about::{REPOSITORY_URL, VERSION};
use crate::setup::install::{curl, is_missing};
use crate::setup::manifest::is_newer;

/// The file of a release with the checksum of every other.
const CHECKSUMS: &str = "SHA256SUMS";
/// The signature of `CHECKSUMS`. It is made away from GitHub (`scripts/sign-release.sh`), so whoever
/// gets into the account there can't pass off a Visr of their own.
const SIGNATURE: &str = "SHA256SUMS.minisig";
/// The keys a release can be signed with: the usual one, and the one kept for the day it is lost.
const KEYS: [&str; 2] = [
  include_str!("../../../packaging/keys/release.pub"),
  include_str!("../../../packaging/keys/spare.pub"),
];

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

/// The latest version with a build for this machine. One newer than this Visr counts only once it is
/// signed. It downloads, so call it off the UI thread. The error is ready to show.
pub(crate) fn latest_version() -> Result<String, String> {
  // The checksums name every file with its version, so nothing else has to be asked.
  let sums = curl(&format!(
    "{REPOSITORY_URL}/releases/latest/download/{CHECKSUMS}"
  ))
  .map_err(
    |_| "Couldn't reach GitHub to look for a newer Visr. Check your connection and try again.",
  )?;
  let version = file_ending(std::env::consts::OS, std::env::consts::ARCH)
    .and_then(|ending| version_in(&String::from_utf8_lossy(&sums), ending))
    .ok_or("The latest release has no Visr for this computer.")?;
  if is_newer(&version, VERSION) {
    signed_checksums(&version)?;
  }
  Ok(version)
}

/// The checksums of the release of a version, once their signature says they are the maintainer's.
/// It downloads, so call it off the UI thread. The error is ready to show.
pub(crate) fn signed_checksums(version: &str) -> Result<String, String> {
  let sums = curl(&file_url(version, CHECKSUMS)).map_err(|_| unreachable(version))?;
  let signature =
    curl(&file_url(version, SIGNATURE)).map_err(|error| no_signature(version, &error))?;
  signed(version, sums, &signature, &KEYS).ok_or_else(|| {
    format!("Couldn't confirm that Visr {version} comes from its author, so it won't be installed.")
  })
}

fn unreachable(version: &str) -> String {
  format!("Couldn't reach GitHub to check Visr {version}. Check your connection and try again.")
}

/// Why there is no signature to check, from what `curl` said. A release is out for a while before it
/// is signed.
fn no_signature(version: &str, error: &str) -> String {
  if is_missing(error) {
    format!("Visr {version} isn't ready to install yet. Try again later.")
  } else {
    unreachable(version)
  }
}

/// `sums` as text, when `signature` was made for them with one of `keys` and they are those of
/// `version`: the signed checksums of an old release could be put in a new one.
fn signed(version: &str, sums: Vec<u8>, signature: &[u8], keys: &[&str]) -> Option<String> {
  let signature = Signature::decode(std::str::from_utf8(signature).ok()?).ok()?;
  let is_signed = keys
    .iter()
    .filter_map(|key| PublicKey::decode(key).ok())
    .any(|key| key.verify(&sums, &signature, false).is_ok());
  if !is_signed {
    return None;
  }
  let sums = String::from_utf8(sums).ok()?;
  checksum_in(&sums, &file_name(version)?)?;
  Some(sums)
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

  const SUMS: &str = "\
8387b31d4f230ccfd5386b4270b41f1748e56d2dfef470e3b924bd121632e724  visr-v2.0.0-macos-universal.dmg
8387b31d4f230ccfd5386b4270b41f1748e56d2dfef470e3b924bd121632e724  visr-v2.0.0-windows-arm64.exe
8387b31d4f230ccfd5386b4270b41f1748e56d2dfef470e3b924bd121632e724  visr-v2.0.0-windows-x64.exe
";
  const KEY: &str =
    "untrusted comment: a test\nRWToSYK9wtf/119FiHAU0lwtAPfQpJ416Ja1EdnGYhc89AXiRQjAdCv1";
  const SPARE: &str =
    "untrusted comment: a test\nRWQhjGG2DvWT0UDELKB5rhC53uarWx8+Cf2yCRMgf/zwOY3egIP7mOmw";
  const SIGNED: &str = "\
untrusted comment: signature of a test
RUToSYK9wtf/10uv/6wFlVpwDH/H5cIrj0LPV/9imjMssA2Qt3F4TGqNRuh1UmByGD0VhNFN/SF8ozf40LMEpo/pcK5E1TlcGg4=
trusted comment: visr v2.0.0
YC6PXq3C7x21q4/tVQvb9yjAiWfLQ6y35seI3gzVllktvGBrM2BaRNF2RJBfVDU6CbJZtOect37C+CWXJ5XMAg==
";
  const SIGNED_WITH_SPARE: &str = "\
untrusted comment: signature of a test
RUQhjGG2DvWT0T6TkJknmP9P0oZekU25Zd/7T+0Nxb4wx+7xlN4q9Sf8xT/6uz9lp88bajetJyrrLJJx3DzfRfpskMC7z1NOEgU=
trusted comment: visr v2.0.0
a2aG8/B4X6KosxTmDoyHanK/hB3O2MkibQDGBDzwu0vQFlHZ1R/I17Z9LCsk8WqalD6fupRMdiexW7SAMj/JDw==
";
  const SIGNED_WITH_ANOTHER: &str = "\
untrusted comment: signature of a test
RURZKEGCIkL3/q9lK4JrfeOdXBZrfAaac/zNzkpsUXn1mAIOE7HEaw2sHuhjgr5vFTWsBbpxzvdRbeXCF1ScgtX+Z+HuoduUlgk=
trusted comment: visr v2.0.0
e470A4uuG60HVsxbX9lpIQ5+GoHNA4n2G1uSVv6un+nMh2dzoXuGhDM/+cEX1nz5ENQW3jBKT063gJCRTI7SBg==
";

  fn taken(version: &str, sums: &str, signature: &str) -> Option<String> {
    signed(version, sums.into(), signature.as_bytes(), &[KEY, SPARE])
  }

  #[test]
  fn checksums_signed_with_either_key_are_taken() {
    assert_eq!(taken("2.0.0", SUMS, SIGNED).as_deref(), Some(SUMS));
    assert_eq!(
      taken("2.0.0", SUMS, SIGNED_WITH_SPARE).as_deref(),
      Some(SUMS)
    );
  }

  #[test]
  fn checksums_without_a_good_signature_are_not_taken() {
    assert_eq!(taken("2.0.0", SUMS, ""), None);
    assert_eq!(taken("2.0.0", SUMS, "Not Found"), None);
    let changed = SIGNED.replacen("RUTo", "RUTp", 1);
    assert_eq!(taken("2.0.0", SUMS, &changed), None);
    assert_eq!(taken("2.0.0", SUMS, SIGNED_WITH_ANOTHER), None);
    assert_eq!(taken("2.0.0", &SUMS.replace("8387", "8388"), SIGNED), None);
  }

  #[test]
  fn signed_checksums_of_another_version_are_not_taken() {
    assert_eq!(taken("2.0.1", SUMS, SIGNED), None);
  }

  #[test]
  fn only_a_signature_that_is_not_there_means_not_ready() {
    let said = |error| no_signature("2.0.0", error);
    let missing = said("couldn't download x: curl: (22) The requested URL returned error: 404");
    assert!(missing.contains("isn't ready to install yet"));
    for error in [
      "couldn't download x: curl: (22) The requested URL returned error: 503",
      "couldn't download x: curl: (6) Could not resolve host: github.com",
    ] {
      assert_eq!(said(error), unreachable("2.0.0"));
    }
  }

  #[test]
  fn the_keys_of_the_maintainer_are_two_and_valid() {
    let [usual, spare] = KEYS.map(|key| PublicKey::decode(key).expect("a public key"));
    assert_ne!(usual, spare);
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
