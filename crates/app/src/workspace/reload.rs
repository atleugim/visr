//! Applying `config.toml` while the app runs. There is no timer: the file is looked at when it
//! changes on disk, when the window becomes active, and when a terminal's program finishes (an
//! editor run in a pane ends), each look reading the file's modification time off the UI thread.

use std::path::Path;

use super::*;

impl Workspace {
  /// Looks at `config.toml` off the UI thread, and applies it if it changed since the last look.
  /// The system's reduce motion setting is read along with it, as it can change any time and
  /// reading it runs a process.
  pub(super) fn check_config(&mut self, window: &mut Window, cx: &mut Context<Self>) {
    let seen = self.config_seen;
    self._config_check = Some(cx.spawn_in(window, async move |this, cx| {
      let (now, loaded) = cx
        .background_executor()
        .spawn(async move {
          motion::check_reduce_motion();
          let path = config::config_path();
          let now = modified(&path).map_or(ConfigSeen::Missing, ConfigSeen::At);
          let changed = seen != ConfigSeen::NotYet && seen != now;
          (now, changed.then(|| Config::load(&path)))
        })
        .await;
      let _ = this.update_in(cx, |workspace, window, cx| {
        workspace.config_seen = now;
        if let Some(loaded) = loaded {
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
