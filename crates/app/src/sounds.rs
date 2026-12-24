//! The sound of a notification: one the system already has, played off the UI thread.

#[cfg(any(target_os = "macos", windows))]
use std::path::{Path, PathBuf};

use config::Sound;

/// The system's file for `sound`; `None` for silence.
#[cfg(target_os = "macos")]
fn file(sound: Sound) -> Option<PathBuf> {
  let name = match sound {
    Sound::None => return None,
    Sound::Chime => "Glass.aiff",
    Sound::Ping => "Ping.aiff",
    Sound::Pop => "Pop.aiff",
    Sound::Soft => "Submarine.aiff",
    Sound::Fanfare => "Hero.aiff",
  };
  Some(Path::new("/System/Library/Sounds").join(name))
}

/// The system's file for `sound`; `None` for silence.
#[cfg(windows)]
fn file(sound: Sound) -> Option<PathBuf> {
  let name = match sound {
    Sound::None => return None,
    Sound::Chime => "chimes.wav",
    Sound::Ping => "ding.wav",
    Sound::Pop => "notify.wav",
    Sound::Soft => "Windows Notify.wav",
    Sound::Fanfare => "tada.wav",
  };
  let windows = std::env::var_os("SystemRoot")?;
  Some(Path::new(&windows).join("Media").join(name))
}

/// Plays `sound` and returns once it ends, so call it off the UI thread. A sound that can't be
/// played is skipped: the notification shows all the same.
#[cfg(any(target_os = "macos", windows))]
pub(crate) fn play(sound: Sound) {
  if let Some(file) = file(sound) {
    play_file(&file);
  }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub(crate) fn play(_sound: Sound) {}

#[cfg(target_os = "macos")]
fn play_file(file: &Path) {
  let _ = std::process::Command::new("/usr/bin/afplay")
    .arg(file)
    .status();
}

#[cfg(windows)]
fn play_file(file: &Path) {
  use std::os::windows::ffi::OsStrExt;

  /// The name is a file's.
  const SND_FILENAME: u32 = 0x0002_0000;
  /// Stay silent when the file is missing, instead of playing the system's default sound.
  const SND_NODEFAULT: u32 = 0x0002;

  #[link(name = "winmm")]
  unsafe extern "system" {
    fn PlaySoundW(name: *const u16, module: *const std::ffi::c_void, flags: u32) -> i32;
  }

  let name: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
  // SAFETY: `name` ends in a null and outlives the call, which returns once the sound ends. A file
  // name needs no module.
  unsafe {
    PlaySoundW(
      name.as_ptr(),
      std::ptr::null(),
      SND_FILENAME | SND_NODEFAULT,
    );
  }
}

#[cfg(all(test, any(target_os = "macos", windows)))]
mod tests {
  use super::*;

  #[test]
  fn the_system_has_every_sound_but_none() {
    for sound in Sound::ALL {
      let file = file(sound);
      assert_eq!(file.is_none(), sound == Sound::None, "{sound:?}");
      assert!(file.is_none_or(|file| file.is_file()), "{sound:?}");
    }
  }
}
