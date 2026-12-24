//! The Notifications section of the settings window: which news of a session Visr tells about.

use config::{Notifications, Sound};
use ui::row::setting_row;
use ui::select::{Select, SelectOption};
use ui::switch::Switch;

use super::appearance_view::Row;
use super::font_view::SELECT_WIDTH;
use super::settings::Settings;
use super::*;

fn sound_label(sound: Sound) -> &'static str {
  match sound {
    Sound::None => "None",
    Sound::Chime => "Chime",
    Sound::Ping => "Ping",
    Sound::Pop => "Pop",
    Sound::Soft => "Soft",
    Sound::Fanfare => "Fanfare",
  }
}

impl Settings {
  /// The section's rows, flat, so the scrolling body can bring the focused one into view.
  pub(super) fn render_notifications(
    &self,
    workspace: &Workspace,
    window: &Window,
    cx: &Context<Self>,
  ) -> Vec<Row> {
    let on = workspace.config.notifications;
    let row = |id: &'static str,
               name: &'static str,
               handle: &FocusHandle,
               is_on: bool,
               with: fn(Notifications, bool) -> Notifications| {
      let this = cx.entity();
      let switch = Switch::new(id, is_on, move |now, _, cx| {
        this.update(cx, |settings, cx| {
          settings.set_notifications(with(on, now), cx)
        })
      })
      .track_focus(handle);
      Row::new(setting_row(name, switch), handle.is_focused(window))
    };
    let this = cx.entity();
    let options = Sound::ALL.map(|sound| SelectOption::new(sound_label(sound)));
    let selected = Sound::ALL.iter().position(|sound| *sound == on.sound);
    let sound = Select::new(
      "notify-sound",
      options.to_vec(),
      selected,
      px(SELECT_WIDTH),
      move |index, _, cx| {
        let Some(sound) = Sound::ALL.get(index).copied() else {
          return;
        };
        this.update(cx, |settings, cx| {
          settings.set_notifications(Notifications { sound, ..on }, cx);
          // Heard as it is picked, so choosing one doesn't mean waiting for a notification.
          settings.edit_workspace(cx, |workspace, cx| workspace.play_sound(sound, cx));
        });
      },
    )
    .track_focus(&self.handles.notify_sound);
    vec![
      row(
        "notify-needs-you",
        "When a session needs you",
        &self.handles.notify_needs_you,
        on.needs_you,
        |on, needs_you| Notifications { needs_you, ..on },
      ),
      row(
        "notify-done",
        "When a session is done",
        &self.handles.notify_done,
        on.done,
        |on, done| Notifications { done, ..on },
      ),
      Row::new(
        setting_row("Sound", sound),
        self.handles.notify_sound.is_focused(window),
      ),
    ]
  }

  /// Picks which news to tell about, and saves it.
  pub(super) fn set_notifications(&mut self, on: Notifications, cx: &mut Context<Self>) {
    self.edit_workspace(cx, |workspace, cx| workspace.set_notifications(on, cx));
  }
}
