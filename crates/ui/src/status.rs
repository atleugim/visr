//! The status of a session as an icon, whose shape says it without the color, or as a dot in a
//! row, which moves while there is work under way or a person is needed.

use std::ops::Range;
use std::time::Instant;

use gpui::{
  App, Div, ElementId, Hsla, Rgba, SharedString, Svg, Task, Transformation, Window, div, point,
  prelude::*, px, size, svg,
};

use crate::colors::Colors;
use crate::icons::{ICON_BLOCKED, ICON_DONE, ICON_DOT, ICON_ENDED, ICON_IDLE, ICON_WORKING};
use crate::motion;
use crate::tokens::SIDEBAR_ACTION_SIZE;

/// The width a status dot keeps in a row, so the row doesn't move as the dot changes shape: room
/// for the three small dots of work under way, as wide as a row's action so the dot can take an
/// action's place.
const DOT_ROOM: f32 = SIDEBAR_ACTION_SIZE;
/// The diameter of the dot of a state that isn't work under way.
const DOT_SIZE: f32 = 7.0;
/// The size of each of the three small dots of work under way, as a part of `DOT_SIZE`.
const SMALL: f32 = 4.0 / DOT_SIZE;
/// How far the outer small dots sit from the middle one.
const SPREAD: f32 = 6.0;
/// The size of the dot that crawls back and forth over the three small dots of work under way,
/// as a part of `DOT_SIZE`: a little bigger than them, so each one seems to swell as it passes.
const CRAWLER: f32 = 5.5 / DOT_SIZE;
/// How far the outer small dots fly past their place as they come out, before they settle.
const OVERSHOOT: f32 = 7.5;
/// How much a dot that needs a person grows at its first beat.
const BEAT_GROWTH: f32 = 1.3;
/// How far the ring around a dot that needs a person spreads, as a multiple of the dot.
const RING_SPREAD: f32 = 2.4;

/// What a session is up to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusMark {
  Idle,
  Working,
  NeedsYou,
  Done,
  Ended,
}

impl StatusMark {
  /// The status in words, for the hint of what shows the icon.
  pub fn label(self) -> &'static str {
    match self {
      Self::Idle => "Idle",
      Self::Working => "Working",
      Self::NeedsYou => "Needs you",
      Self::Done => "Done",
      Self::Ended => "Ended",
    }
  }

  pub fn color(self, colors: Colors) -> Hsla {
    match self {
      Self::Idle => colors.status_quiet,
      Self::Working => colors.status_working,
      Self::NeedsYou => colors.status_blocked,
      Self::Done => colors.status_done,
      Self::Ended => colors.status_exited,
    }
  }

  fn icon(self) -> &'static str {
    match self {
      Self::Idle => ICON_IDLE,
      Self::Working => ICON_WORKING,
      Self::NeedsYou => ICON_BLOCKED,
      Self::Done => ICON_DONE,
      Self::Ended => ICON_ENDED,
    }
  }
}

/// The icon of a status, `size` pixels wide. What it is in is to say its [`StatusMark::label`] on
/// hover.
pub fn status_icon(mark: StatusMark, size: f32, colors: Colors) -> Svg {
  let icon = svg()
    .path(SharedString::new_static(mark.icon()))
    .size(px(size))
    .flex_none()
    .text_color(mark.color(colors));
  if mark == StatusMark::Working {
    motion::spinning(icon)
  } else {
    icon
  }
}

/// A session's status as a dot in a row. Work under way is three small dots that swell in turn; the
/// other states are one dot, which beats with a ring when a person is needed. When the status
/// changes, the dots gather into one or come out of it, and the color follows. `None` keeps the
/// room empty, so what follows doesn't move when a status shows.
#[derive(IntoElement)]
pub struct StatusDot {
  id: ElementId,
  mark: Option<StatusMark>,
}

impl StatusDot {
  /// The dot of `mark` for one row: `id` stays the same for that row, so a change of status
  /// moves from the dot it showed.
  pub fn new(id: impl Into<ElementId>, mark: Option<StatusMark>) -> Self {
    Self {
      id: id.into(),
      mark,
    }
  }
}

impl RenderOnce for StatusDot {
  fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let room = div().relative().flex_none().w(px(DOT_ROOM)).h(px(DOT_SIZE));
    let Some(mark) = self.mark else {
      return room;
    };
    let colors = Colors::active(cx);
    let now = Instant::now();
    let change = latest_change(self.id.clone(), mark, now, window, cx);
    let to = change.to.color(colors);
    match change.stage(now) {
      Stage::Moving(progress) => {
        window.request_animation_frame();
        let pose = morph(&change, progress);
        let color = mix(change.from.color(colors)..to, pose.tint);
        draw(room, pose, color)
      }
      Stage::Holding => {
        if let Some(settles) = change.settles {
          wake_at((self.id, "wake"), settles, window, cx);
        }
        draw(room, rest(change.to), to)
      }
      Stage::Resting => at_rest(room, change.to, to),
    }
  }
}

/// The last change of a dot's status: from what, to what, when, and how the old status's loop
/// was drawn as it began. A dot first drawn has had none.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Change {
  from: StatusMark,
  to: StatusMark,
  at: Option<Instant>,
  leaving: Leaving,
  /// When the new status's loop is back at its start, so it can take over from the still dot
  /// without a jump.
  settles: Option<Instant>,
}

/// Where a dot is in its last change of status.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
  /// Changing shape, this far through, from 0 to 1.
  Moving(f32),
  /// In the new shape, still, until its loop is back at its start.
  Holding,
  /// In the new status's loop, or still if it has none.
  Resting,
}

impl Change {
  fn stage(&self, now: Instant) -> Stage {
    let Some(at) = self.at else {
      return Stage::Resting;
    };
    let duration = motion::morph_duration();
    let elapsed = now.saturating_duration_since(at);
    if elapsed < duration {
      return Stage::Moving(elapsed.as_secs_f32() / duration.as_secs_f32());
    }
    if self.settles.is_some_and(|settles| now < settles) {
      Stage::Holding
    } else {
      Stage::Resting
    }
  }
}

/// How a looping dot was drawn when its status changed, so the change starts from what showed.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Leaving {
  /// How far the crawling dot of work under way was across, from 0 to 1.
  sweep: f32,
  beat: f32,
  ring: Option<Ring>,
}

impl Leaving {
  const STILL: Self = Self {
    sweep: 0.0,
    beat: 1.0,
    ring: None,
  };

  /// How `mark`'s loop is drawn at `now`.
  fn of(mark: StatusMark, now: Instant) -> Self {
    match mark {
      StatusMark::Working => Self {
        sweep: motion::sweep_at(now),
        ..Self::STILL
      },
      StatusMark::NeedsYou => {
        let (scale, alpha) = motion::ripple(now, RING_SPREAD);
        Self {
          beat: motion::beat_scale(now, BEAT_GROWTH),
          ring: Some(Ring { scale, alpha }),
          ..Self::STILL
        }
      }
      StatusMark::Idle | StatusMark::Done | StatusMark::Ended => Self::STILL,
    }
  }
}

/// Remembers, for the dot `id`, its last change of status, and starts a change to `mark`. A
/// change that comes while the dot is still changing shape waits for that one to end, so the dot
/// never jumps out of the shape it is in.
fn latest_change(
  id: ElementId,
  mark: StatusMark,
  now: Instant,
  window: &mut Window,
  cx: &mut App,
) -> Change {
  let state = window.use_keyed_state(id, cx, |_, _| Change {
    from: mark,
    to: mark,
    at: None,
    leaving: Leaving::STILL,
    settles: None,
  });
  let change = *state.read(cx);
  let stage = change.stage(now);
  if change.to == mark || matches!(stage, Stage::Moving(_)) {
    return change;
  }
  let leaving = match stage {
    Stage::Resting => Leaving::of(change.to, now),
    Stage::Moving(_) | Stage::Holding => Leaving::STILL,
  };
  let ends = now + motion::morph_duration();
  let settles = match mark {
    StatusMark::Working => motion::sweep_starts(ends),
    StatusMark::NeedsYou => motion::beat_starts(ends),
    StatusMark::Idle | StatusMark::Done | StatusMark::Ended => ends,
  };
  let change = Change {
    from: change.to,
    to: mark,
    at: Some(now),
    leaving,
    settles: Some(settles),
  };
  state.update(cx, |state, _| *state = change);
  change
}

/// A redraw the dot waits for while it holds still, so it asks for no frames until its loop can
/// take over. Dropped with the dot, it never fires for one that is gone.
struct Wake {
  at: Option<Instant>,
  _redraw: Option<Task<()>>,
}

/// Draws the window again once at `at`, for the dot `id`.
fn wake_at(id: impl Into<ElementId>, at: Instant, window: &mut Window, cx: &mut App) {
  let state = window.use_keyed_state(id, cx, |_, _| Wake {
    at: None,
    _redraw: None,
  });
  if state.read(cx).at == Some(at) {
    return;
  }
  let delay = at.saturating_duration_since(Instant::now());
  let redraw = window.spawn(cx, async move |cx| {
    cx.background_executor().timer(delay).await;
    cx.update(|window, _| window.refresh()).ok();
  });
  state.update(cx, |state, _| {
    *state = Wake {
      at: Some(at),
      _redraw: Some(redraw),
    }
  });
}

/// The parts of `pose` that show, in `color`, with its fading ring under them.
fn draw(room: Div, pose: Pose, color: Hsla) -> Div {
  let ring = pose.ring.map(|ring| {
    dot_mark(color).with_transformation(
      Transformation::scale(size(ring.scale, ring.scale)).with_alpha(ring.alpha),
    )
  });
  room.children(ring).children(
    pose
      .marks
      .iter()
      .chain(&pose.crawler)
      .filter(|part| part.shown)
      .map(|part| dot_mark(color).with_transformation(part.transformation())),
  )
}

/// A dot whose change of shape is over: work under way circles, a dot that needs a person beats
/// with a ring, and the others stay still.
fn at_rest(room: Div, mark: StatusMark, color: Hsla) -> Div {
  match mark {
    StatusMark::Working => {
      let at = |x: f32| Part::round(CRAWLER).at(x).transformation();
      room
        .children(
          three_dots().map(|part| dot_mark(color).with_transformation(part.transformation())),
        )
        .child(motion::sweeping(dot_mark(color), at(-SPREAD)..at(SPREAD)))
    }
    StatusMark::NeedsYou => room
      .child(motion::rippling(dot_mark(color), RING_SPREAD))
      .child(motion::beating(dot_mark(color), BEAT_GROWTH)),
    StatusMark::Idle | StatusMark::Done | StatusMark::Ended => room.child(dot_mark(color)),
  }
}

/// One dot as an SVG in the middle of the room, so it can move without drawing its view again.
fn dot_mark(color: Hsla) -> Svg {
  svg()
    .path(ICON_DOT)
    .absolute()
    .top_0()
    .left(px((DOT_ROOM - DOT_SIZE) / 2.0))
    .size(px(DOT_SIZE))
    .text_color(color)
}

/// Where one of a status dot's three parts is at an instant: how far from the middle, how
/// stretched, and whether it shows.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Part {
  x: f32,
  width: f32,
  height: f32,
  shown: bool,
}

impl Part {
  const HIDDEN: Self = Self {
    x: 0.0,
    width: SMALL,
    height: SMALL,
    shown: false,
  };

  /// A round part `scale` times a whole dot, in the middle.
  fn round(scale: f32) -> Self {
    Self {
      x: 0.0,
      width: scale,
      height: scale,
      shown: true,
    }
  }

  fn at(self, x: f32) -> Self {
    Self { x, ..self }
  }

  fn transformation(&self) -> Transformation {
    Transformation::scale(size(self.width, self.height))
      .with_translation(point(px(self.x), px(0.0)))
  }
}

/// The ring around a dot that needs a person: how far it has spread, and how strongly drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ring {
  scale: f32,
  alpha: f32,
}

/// A status dot's three parts, left to right, the dot that crawls over them and the ring around
/// it if one shows, and how far its color has gone from the old status's to the new one's, from 0
/// to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pose {
  marks: [Part; 3],
  crawler: Option<Part>,
  ring: Option<Ring>,
  tint: f32,
}

/// How a status's dot looks when nothing moves: three small dots for work under way, one dot
/// for the rest.
fn rest(mark: StatusMark) -> Pose {
  let (marks, crawler) = if mark == StatusMark::Working {
    (three_dots(), Some(Part::round(CRAWLER).at(-SPREAD)))
  } else {
    ([Part::HIDDEN, Part::round(1.0), Part::HIDDEN], None)
  };
  Pose {
    marks,
    crawler,
    ring: None,
    tint: 1.0,
  }
}

/// The three small dots of work under way, side by side.
fn three_dots() -> [Part; 3] {
  [
    Part::round(SMALL).at(-SPREAD),
    Part::round(SMALL),
    Part::round(SMALL).at(SPREAD),
  ]
}

/// The dot `progress` of the way, from 0 to 1, through `change`. The three
/// small dots of work under way are drawn in to the middle and burst into one dot, or one dot
/// shrinks and lets them out; between two one-dot statuses the dot squashes and bounces. It
/// starts from how the old status's loop was drawn, `leaving`, and eases out of its beat and ring
/// early on.
fn morph(change: &Change, progress: f32) -> Pose {
  let leaving = change.leaving;
  let pose = match (
    change.from == StatusMark::Working,
    change.to == StatusMark::Working,
  ) {
    (true, true) => rest(change.to),
    (true, false) => gather(progress, leaving),
    (false, true) => scatter(progress),
    (false, false) => bounce(progress),
  };
  let settled = phase(progress, 0.0..0.2);
  let beat = leaving.beat + (1.0 - leaving.beat) * settled;
  Pose {
    marks: pose.marks.map(|part| Part {
      width: part.width * beat,
      height: part.height * beat,
      ..part
    }),
    ring: leaving.ring.map(|ring| Ring {
      alpha: ring.alpha * (1.0 - settled),
      ..ring
    }),
    ..pose
  }
}

/// Three small dots drawn in to the middle, which squashes as they hit it and swells into one
/// dot. The crawling dot is drawn in with them from where it was, `leaving`, and shrinks.
fn gather(progress: f32, leaving: Leaving) -> Pose {
  let pulled = phase(progress, 0.0..0.31);
  let crawler = (pulled < 1.0).then(|| {
    let x = SPREAD * (2.0 * leaving.sweep - 1.0);
    Part::round(CRAWLER + (SMALL - CRAWLER) * pulled).at(x * (1.0 - pulled * pulled))
  });
  let side = |sign: f32| {
    if pulled < 1.0 {
      Part::round(SMALL).at(sign * SPREAD * (1.0 - pulled * pulled))
    } else {
      Part::HIDDEN
    }
  };
  let swell = phase(progress, 0.3..0.99);
  let middle = Part {
    x: 0.0,
    width: track(
      swell,
      &[
        (0.0, SMALL),
        (0.35, 1.4),
        (0.62, 0.9),
        (0.82, 1.04),
        (1.0, 1.0),
      ],
    ),
    height: track(
      swell,
      &[
        (0.0, SMALL),
        (0.35, 0.72),
        (0.62, 1.12),
        (0.82, 0.97),
        (1.0, 1.0),
      ],
    ),
    shown: true,
  };
  Pose {
    marks: [side(-1.0), middle, side(1.0)],
    crawler,
    ring: None,
    tint: phase(progress, 0.31..0.62),
  }
}

/// One dot that shrinks and lets two small dots out to its sides, which fly a little past their
/// place and settle; then the left one swells, as the crawling dot starts there.
fn scatter(progress: f32) -> Pose {
  let shrunk = phase(progress, 0.0..0.2);
  let scale = if shrunk < 1.0 {
    1.0 - (1.0 - SMALL) * shrunk * shrunk
  } else {
    SMALL
  };
  let middle = Part::round(scale);
  let out = phase(progress, 0.2..0.69);
  let side = |sign: f32| {
    if shrunk < 1.0 {
      Part::HIDDEN
    } else {
      Part::round(SMALL).at(sign * track(out, &[(0.0, 0.0), (0.75, OVERSHOOT), (1.0, SPREAD)]))
    }
  };
  let grown = phase(progress, 0.69..1.0);
  let crawler = (grown > 0.0).then(|| Part::round(SMALL + (CRAWLER - SMALL) * grown).at(-SPREAD));
  Pose {
    marks: [side(-1.0), middle, side(1.0)],
    crawler,
    ring: None,
    tint: phase(progress, 0.0..0.3),
  }
}

/// One dot that squashes and bounces back as it takes the new color.
fn bounce(progress: f32) -> Pose {
  let squash = phase(progress, 0.0..0.56);
  let middle = Part {
    x: 0.0,
    width: track(squash, &[(0.0, 1.0), (0.35, 1.3), (0.7, 0.94), (1.0, 1.0)]),
    height: track(squash, &[(0.0, 1.0), (0.35, 0.8), (0.7, 1.06), (1.0, 1.0)]),
    shown: true,
  };
  Pose {
    marks: [Part::HIDDEN, middle, Part::HIDDEN],
    crawler: None,
    ring: None,
    tint: phase(progress, 0.0..0.3),
  }
}

/// How far `progress` is through `part` of a change, from 0 to 1.
fn phase(progress: f32, part: Range<f32>) -> f32 {
  ((progress - part.start) / (part.end - part.start)).clamp(0.0, 1.0)
}

/// The value at `at`, from 0 to 1, of a track through `keys`, easing in and out between each
/// two. `keys` start at 0 and end at 1.
fn track(at: f32, keys: &[(f32, f32)]) -> f32 {
  let Some(next) = keys.iter().position(|(key, _)| *key >= at) else {
    return keys.last().map_or(0.0, |(_, value)| *value);
  };
  let (end, to) = keys[next];
  if end <= at {
    return to;
  }
  let Some(previous) = next.checked_sub(1) else {
    return to;
  };
  let (start, from) = keys[previous];
  let t = (at - start) / (end - start);
  from + (to - from) * t * t * (3.0 - 2.0 * t)
}

/// The color `t` of the way across `colors`, mixed in RGB so it never passes through a third hue.
fn mix(colors: Range<Hsla>, t: f32) -> Hsla {
  let (from, to) = (Rgba::from(colors.start), Rgba::from(colors.end));
  let lerp = |a: f32, b: f32| a + (b - a) * t;
  Hsla::from(Rgba {
    r: lerp(from.r, to.r),
    g: lerp(from.g, to.g),
    b: lerp(from.b, to.b),
    a: lerp(from.a, to.a),
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  fn change(from: StatusMark, to: StatusMark, leaving: Leaving) -> Change {
    Change {
      from,
      to,
      at: None,
      leaving,
      settles: None,
    }
  }

  const MARKS: [StatusMark; 5] = [
    StatusMark::Idle,
    StatusMark::Working,
    StatusMark::NeedsYou,
    StatusMark::Done,
    StatusMark::Ended,
  ];

  #[test]
  fn a_change_of_shape_starts_and_ends_at_rest() {
    for from in MARKS {
      for to in MARKS {
        let start = morph(&change(from, to, Leaving::STILL), 0.0);
        let end = morph(&change(from, to, Leaving::STILL), 1.0);
        assert_eq!(start.marks, rest(from).marks, "{from:?} to {to:?} at 0");
        assert_eq!(start.crawler, rest(from).crawler, "{from:?} to {to:?} at 0");
        assert_eq!(end.marks, rest(to).marks, "{from:?} to {to:?} at 1");
        assert_eq!(end.crawler, rest(to).crawler, "{from:?} to {to:?} at 1");
        assert_eq!(end.tint, 1.0, "{from:?} to {to:?}");
      }
    }
  }

  #[test]
  fn a_change_starts_from_the_loop_on_screen_and_eases_out_of_it() {
    let leaving = Leaving {
      sweep: 0.0,
      beat: 1.2,
      ring: Some(Ring {
        scale: 1.6,
        alpha: 0.3,
      }),
    };
    let start = morph(
      &change(StatusMark::NeedsYou, StatusMark::Done, leaving),
      0.0,
    );
    assert_eq!(start.marks[1].width, 1.2);
    assert_eq!(start.ring.map(|ring| ring.alpha), Some(0.3));
    let settled = morph(
      &change(StatusMark::NeedsYou, StatusMark::Done, leaving),
      0.2,
    );
    assert_eq!(settled.marks[1].width, bounce(0.2).marks[1].width);
    assert_eq!(settled.ring.map(|ring| ring.alpha), Some(0.0));
  }

  #[test]
  fn the_crawling_dot_leaves_from_where_it_is_and_hides_in_the_middle() {
    let across = Leaving {
      sweep: 1.0,
      ..Leaving::STILL
    };
    let start = morph(&change(StatusMark::Working, StatusMark::Done, across), 0.0);
    assert_eq!(start.crawler, Some(Part::round(CRAWLER).at(SPREAD)));
    let met = morph(&change(StatusMark::Working, StatusMark::Done, across), 0.32);
    assert_eq!(met.crawler, None);
  }

  #[test]
  fn gathering_dots_meet_in_the_middle_before_they_hide() {
    let hit = gather(0.309, Leaving::STILL);
    assert!(hit.marks[0].x.abs() < 0.1 && hit.marks[0].shown);
    assert!(!gather(0.32, Leaving::STILL).marks[0].shown);
  }

  #[test]
  fn a_track_holds_its_ends_and_eases_between_keys() {
    let keys = [(0.0, 1.0), (0.5, 3.0), (1.0, 2.0)];
    assert_eq!(track(-1.0, &keys), 1.0);
    assert_eq!(track(0.5, &keys), 3.0);
    assert_eq!(track(2.0, &keys), 2.0);
    assert_eq!(track(0.25, &keys), 2.0);
  }
}
