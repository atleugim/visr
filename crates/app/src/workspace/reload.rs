//! Applying `config.toml` while the app runs. There is no timer: the file is looked at when it
//! changes on disk, when the window becomes active, and when a terminal's program finishes (an
//! editor run in a pane ends), each look reading the file's modification time off the UI thread.

use std::path::Path;

use super::*;

/// The config file's modification time when last looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConfigSeen {
  /// No look yet: the first one only records.
  NotYet,
  /// The file did not exist, or could not be read.
  Missing,
  /// Last modified at this time.
  At(SystemTime),
}

/// What Visr knows of `config.toml` on disk: how it last saw it, and how often it saved to it.
#[derive(Debug, Clone, Copy)]
pub(super) struct ConfigFile {
  seen: ConfigSeen,
  saves: u64,
}

/// What one look at `config.toml` found.
struct Look {
  seen: ConfigSeen,
  /// The file as read, when it changed since the look before.
  loaded: Option<Result<Config, config::ConfigError>>,
  /// How many saves there had been when the look began.
  saves: u64,
}

impl ConfigFile {
  pub(super) fn new() -> Self {
    Self {
      seen: ConfigSeen::NotYet,
      saves: 0,
    }
  }

  /// Visr has just finished saving to the file.
  pub(super) fn saved(&mut self) {
    self.saves += 1;
  }

  fn look(self, path: &Path) -> Look {
    let seen = modified(path).map_or(ConfigSeen::Missing, ConfigSeen::At);
    let changed = self.seen != ConfigSeen::NotYet && self.seen != seen;
    Look {
      seen,
      loaded: changed.then(|| Config::load(path)),
      saves: self.saves,
    }
  }

  /// Takes note of a look, and says whether what it read can be applied. After a save that ended
  /// since the look began it can't: it may be the file from before, and nothing is pending any
  /// more to put the new settings on top of it.
  fn accept(&mut self, look: &Look) -> bool {
    let current = look.saves == self.saves;
    if current {
      self.seen = look.seen;
    }
    current
  }
}

impl Workspace {
  /// Looks at `config.toml` off the UI thread, and applies it if it changed since the last look.
  /// The system's reduce motion setting is read along with it, as it can change any time and
  /// reading it runs a process.
  pub(super) fn check_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    let file = self.config_file;
    self._config_check = Some(cx.spawn_in(window, async move |this, cx| {
      let look = cx
        .background_executor()
        .spawn(async move {
          motion::check_reduce_motion();
          file.look(&config::config_path())
        })
        .await;
      let _ = this.update_in(cx, |workspace, window, cx| {
        if !workspace.config_file.accept(&look) {
          workspace.check_config(window, cx);
          return;
        }
        if let Some(loaded) = look.loaded {
          workspace.apply_config(loaded, window, cx);
        }
      });
    }));
  }

  /// Decodes the configured wallpaper off the UI thread. It does nothing when the image is what
  /// is already loaded, and clears the wallpaper when the config has none. The old image
  /// stays up until the new one is ready, so changing it never flashes the plain background.
  pub(super) fn load_wallpaper(&mut self, cx: &mut Context<Self>) {
    let Some(wallpaper) = &self.config.wallpaper else {
      self.set_wallpaper_image(None, cx);
      self.wallpaper_source = None;
      self.wallpaper_error = None;
      self._wallpaper_load = None;
      return;
    };
    let path = wallpaper.image.clone();
    if self.wallpaper_source.as_ref() == Some(&path) {
      return;
    }
    self.wallpaper_source = Some(path.clone());
    self._wallpaper_load = Some(cx.spawn(async move |this, cx| {
      let prepared = cx
        .background_executor()
        .spawn(async move { wallpaper::prepare(&path).map(wallpaper::to_render_image) })
        .await;
      let _ = this.update(cx, |workspace, cx| {
        match prepared {
          Ok(image) => {
            workspace.set_wallpaper_image(Some(image), cx);
            workspace.wallpaper_error = None;
          }
          Err(error) => {
            workspace.set_wallpaper_image(None, cx);
            workspace.wallpaper_error = Some(error.to_string().into());
            // A failed load is tried again at the next config change.
            workspace.wallpaper_source = None;
          }
        }
        cx.notify();
      });
    }));
  }

  /// Swaps the wallpaper and drops the old image from the GPU's sprite atlas, which otherwise
  /// keeps every texture it was ever given. The drop waits for the end of the current update, as
  /// a window being updated is not reachable from `App::drop_image` until then.
  fn set_wallpaper_image(&mut self, image: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
    if let Some(old) = std::mem::replace(&mut self.wallpaper, image) {
      cx.defer(move |cx| cx.drop_image(old, None));
    }
  }

  fn apply_config(
    &mut self,
    loaded: Result<Config, config::ConfigError>,
    window: &mut Window,
    cx: &mut Context<Self>,
  ) {
    match loaded {
      Ok(mut config) => {
        self.appearance_saving.overlay_config(&mut config);
        self.appearance_pending.overlay_config(&mut config);
        let before = std::mem::replace(&mut self.config, config);
        if self.config.graph_view != before.graph_view {
          self.graph_view_changed(window, cx);
        }
        if self.config.check_for_updates != before.check_for_updates {
          self.watch_updates(cx);
        }
        self.config_error = None;
        self.apply_window_look(window);
        crate::menu::bind(&self.config.keys, cx);
        crate::set_ui_font(&self.config, cx);
        // The new font may leave less room to zoom.
        self.zoom_font(self.font_zoom, window, cx);
        self.reload_theme(window, cx);
        self.load_wallpaper(cx);
      }
      Err(error) => self.config_error = Some(error.to_string()),
    }
    cx.notify();
  }
}

/// When the file was last changed; `None` when it can't be read, as when it does not exist.
fn modified(path: &Path) -> Option<SystemTime> {
  std::fs::metadata(path)
    .and_then(|metadata| metadata.modified())
    .ok()
}

#[cfg(test)]
mod tests {
  use super::super::appearance_write::write;
  use super::*;

  #[test]
  fn a_look_from_before_a_save_is_not_applied() {
    let dir = std::env::temp_dir().join(format!("visr-reload-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("make the temp folder");
    let path = dir.join("config.toml");
    // The file isn't there at the first look, so the next one sees a change, whatever the clock of
    // the disk says.
    let mut file = ConfigFile::new();
    let first = file.look(&path);
    assert!(file.accept(&first));
    std::fs::write(&path, "graph_view = true\n").expect("write");
    let graph_view = |look: Look| {
      let config = look.loaded.expect("changed").expect("loads");
      config.graph_view
    };

    let before = file.look(&path);
    let turned_off = Pending {
      graph_view: Some(false),
      ..Pending::default()
    };
    write(&turned_off, &path, &dir.join("themes")).expect("saves");
    file.saved();
    assert!(!file.accept(&before));
    assert!(graph_view(before));

    let after = file.look(&path);
    assert!(file.accept(&after));
    assert!(!graph_view(after));

    std::fs::write(&path, "graph_view = true\n").expect("edit by hand");
    let later = SystemTime::now() + Duration::from_secs(10);
    let edited = std::fs::File::options().write(true).open(&path);
    edited
      .and_then(|edited| edited.set_modified(later))
      .expect("set the time");
    let by_hand = file.look(&path);
    assert!(file.accept(&by_hand));
    assert!(graph_view(by_hand));
    let _ = std::fs::remove_dir_all(&dir);
  }
}
