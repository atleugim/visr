//! Values that ease from one number to another over a short time, for layout changes that should
//! move instead of jump.

use std::ops::Range;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui::{
  App, Easing, ElementId, Svg, TimedTransformation, Transformation, Window, ease_in_out,
  ease_out_quint, heartbeat, size,
};

/// How long layout changes take: quick enough not to wait on, slow enough to follow.
const DURATION: Duration = Duration::from_millis(200);
/// How long a control takes to change state, as when the pointer enters a button.
const CONTROL_DURATION: Duration = Duration::from_millis(150);
/// How long an icon that says there is work under way takes to turn once.
const SPIN: Duration = Duration::from_millis(1200);
/// One sweep of a mark that crawls to say there is work under way: across and back.
const SWEEP: Duration = Duration::from_millis(1400);
/// How long a status dot takes to turn from one state's shape into the next one's.
const MORPH: Duration = Duration::from_millis(800);
/// One heartbeat of a mark that asks for a person: two beats and a rest.
const HEARTBEAT: Duration = Duration::from_millis(1200);
/// How strong the ring around a beating mark is as it starts to spread.
const RIPPLE_ALPHA: f32 = 0.5;
/// The most frames a second that a crawling or beating mark asks for. A sidebar can hold many of
/// them all day, and their motion reads as smooth well below the display's rate.
const MARK_FPS: f32 = 30.0;

/// The system asks for less motion: changes happen at once.
static REDUCED: AtomicBool = AtomicBool::new(false);

/// When GPUI's shared clock of looping SVG motion started, which sets where in its loop every
/// crawling or beating mark is. GPUI doesn't say, so [`start_clock`] notes the time right after it
/// starts its own, close enough that a loop can be picked up where it rests.
static CLOCK: OnceLock<Instant> = OnceLock::new();

/// How long a change takes now: none when the system asks for less motion.
pub fn duration() -> Duration {
  unless_reduced(DURATION)
}

fn unless_reduced(duration: Duration) -> Duration {
  if REDUCED.load(Ordering::Relaxed) {
    Duration::ZERO
  } else {
    duration
  }
}

/// A control's value on its way to `target`, kept between frames under `id`. It starts at rest on
/// the first frame, heads for a new `target` from wherever it is, and asks for frames only while
/// it moves.
pub fn animated(id: impl Into<ElementId>, target: f32, window: &mut Window, cx: &mut App) -> f32 {
  let now = Instant::now();
  let state = window.use_keyed_state(id, cx, |_, _| Tween::settled(target));
  let mut tween = *state.read(cx);
  if tween.target() != target {
    tween = tween.retarget(target, now, unless_reduced(CONTROL_DURATION));
    state.update(cx, |state, _| *state = tween);
  }
  if !tween.done(now) {
    window.request_animation_frame();
  }
  tween.value(now)
}

/// Turns `icon` for as long as it is drawn, to say there is work under way. It stays still when the
/// system asks for less motion. The window moves the icon by itself, without drawing its view again.
pub fn spinning(icon: Svg) -> Svg {
  let period = unless_reduced(SPIN);
  icon.with_timed_transformation(TimedTransformation::rotation(
    period,
    Transformation::default(),
  ))
}

/// How long a control takes now to change state: none when the system asks for less motion.
pub(crate) fn control_duration() -> Duration {
  unless_reduced(CONTROL_DURATION)
}

/// How long a status dot's change of shape takes now: none when the system asks for less motion.
pub(crate) fn morph_duration() -> Duration {
  unless_reduced(MORPH)
}

/// Moves `mark` across `poses` and back, easing at each end, to say there is work under way.
pub(crate) fn sweeping(mark: Svg, poses: Range<Transformation>) -> Svg {
  mark.with_timed_transformation(
    TimedTransformation::new(unless_reduced(SWEEP))
      .from(poses.start)
      .to(poses.end)
      .with_easing(Easing::EaseInOut)
      .alternate()
      .with_max_fps(MARK_FPS),
  )
}

/// Makes `mark` beat like a heart, to ask for a person: it grows by `grow` at the first beat.
pub(crate) fn beating(mark: Svg, grow: f32) -> Svg {
  mark.with_timed_transformation(
    TimedTransformation::new(unless_reduced(HEARTBEAT))
      .to(Transformation::scale(size(grow, grow)))
      .with_easing(Easing::Heartbeat)
      .with_max_fps(MARK_FPS),
  )
}

/// Spreads `mark` out to `spread` times its size as it fades, once a heartbeat, as a ring around
/// a [`beating`] mark. It shows nothing when the system asks for less motion.
pub(crate) fn rippling(mark: Svg, spread: f32) -> Svg {
  let period = unless_reduced(HEARTBEAT);
  let start = if period.is_zero() { 0.0 } else { RIPPLE_ALPHA };
  mark.with_timed_transformation(
    TimedTransformation::new(period)
      .from(Transformation::alpha(start))
      .to(Transformation::scale(size(spread, spread)).with_alpha(0.0))
      .with_easing(Easing::EaseOutQuint)
      .with_max_fps(MARK_FPS),
  )
}

/// Notes when GPUI's shared clock of looping motion started. Call it right after the app is made,
/// as GPUI starts that clock then.
pub fn start_clock() {
  CLOCK.get_or_init(Instant::now);
}

/// How far through a loop of `period` the shared clock is at `now`, from 0 to 1.
fn loop_phase(now: Instant, period: Duration) -> f32 {
  let Some(clock) = CLOCK.get().filter(|_| !period.is_zero()) else {
    return 0.0;
  };
  let elapsed = now.saturating_duration_since(*clock).as_nanos() % period.as_nanos();
  elapsed as f32 / period.as_nanos() as f32
}

/// The first instant at or after `after` when a loop of `period` is back at its start.
fn loop_start(after: Instant, period: Duration) -> Instant {
  let phase = loop_phase(after, period);
  if phase == 0.0 {
    return after;
  }
  after + period.mul_f32(1.0 - phase)
}

/// The first instant at or after `after` when a [`sweeping`] mark is at its start, so one that
/// starts moving then doesn't jump.
pub(crate) fn sweep_starts(after: Instant) -> Instant {
  loop_start(after, unless_reduced(SWEEP))
}

/// The first instant at or after `after` when a [`beating`] mark and its [`rippling`] ring are
/// at rest, so they can start without a jump.
pub(crate) fn beat_starts(after: Instant) -> Instant {
  loop_start(after, unless_reduced(HEARTBEAT))
}

/// How far a [`sweeping`] mark is from its start toward its end at `now`, from 0 to 1.
pub(crate) fn sweep_at(now: Instant) -> f32 {
  let phase = loop_phase(now, unless_reduced(SWEEP));
  ease_in_out(1.0 - (2.0 * phase - 1.0).abs())
}

/// How much a [`beating`] mark that grows by `grow` has grown at `now`, 1 at rest.
pub(crate) fn beat_scale(now: Instant, grow: f32) -> f32 {
  let phase = loop_phase(now, unless_reduced(HEARTBEAT));
  1.0 + (grow - 1.0) * heartbeat(phase)
}

/// How far a [`rippling`] ring that spreads to `spread` has spread at `now`, and how strongly it
/// is drawn.
pub(crate) fn ripple(now: Instant, spread: f32) -> (f32, f32) {
  let period = unless_reduced(HEARTBEAT);
  if period.is_zero() {
    return (1.0, 0.0);
  }
  let eased = ease_out_quint()(loop_phase(now, period));
  (1.0 + (spread - 1.0) * eased, RIPPLE_ALPHA * (1.0 - eased))
}

/// Reads the system's reduce motion setting; call it again to notice a change.
pub fn check_reduce_motion() {
  REDUCED.store(system_reduces_motion(), Ordering::Relaxed);
}

#[cfg(target_os = "macos")]
fn system_reduces_motion() -> bool {
  let output = std::process::Command::new("defaults")
    .args(["read", "com.apple.universalaccess", "reduceMotion"])
    .output();
  output.is_ok_and(|output| reduce_motion_from(&String::from_utf8_lossy(&output.stdout)))
}

/// Windows' "Animation effects" setting, off when the user wants less motion.
#[cfg(windows)]
fn system_reduces_motion() -> bool {
  #[link(name = "user32")]
  unsafe extern "system" {
    fn SystemParametersInfoW(
      action: u32,
      param: u32,
      value: *mut std::ffi::c_void,
      ini: u32,
    ) -> i32;
  }
  const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
  let mut animates: i32 = 1;
  // SAFETY: the action writes one BOOL through the pointer, which outlives the call.
  let read = unsafe {
    SystemParametersInfoW(
      SPI_GETCLIENTAREAANIMATION,
      0,
      (&mut animates as *mut i32).cast(),
      0,
    )
  };
  read != 0 && animates == 0
}

#[cfg(not(any(target_os = "macos", windows)))]
fn system_reduces_motion() -> bool {
  false
}

/// `defaults read` prints 1 when the setting is on, and nothing when it was never set.
#[cfg(target_os = "macos")]
fn reduce_motion_from(output: &str) -> bool {
  output.trim() == "1"
}

/// A value moving from one number to another over a duration, read at any instant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tween {
  from: f32,
  to: f32,
  start: Instant,
  duration: Duration,
}

impl Tween {
  /// A tween from `from` to `to` that starts at `start` and lasts `duration`.
  pub fn new(from: f32, to: f32, start: Instant, duration: Duration) -> Self {
    Self {
      from,
      to,
      start,
      duration,
    }
  }

  /// A tween already at rest at `value`.
  pub fn settled(value: f32) -> Self {
    Self::new(value, value, Instant::now(), Duration::ZERO)
  }

  /// The number it is heading for, or resting at.
  pub fn target(&self) -> f32 {
    self.to
  }

  fn progress(&self, now: Instant) -> f32 {
    if self.duration.is_zero() {
      return 1.0;
    }
    let elapsed = now.saturating_duration_since(self.start);
    (elapsed.as_secs_f32() / self.duration.as_secs_f32()).min(1.0)
  }

  /// Ease-out cubic: moves off quickly and settles gently.
  pub fn value(&self, now: Instant) -> f32 {
    self.from + (self.to - self.from) * self.eased(now)
  }

  /// How far along the tween is at `now`, from 0 to 1, eased like `value`, for something that
  /// has to move in step with it.
  pub fn eased(&self, now: Instant) -> f32 {
    1.0 - (1.0 - self.progress(now)).powi(3)
  }

  /// Whether the tween has reached its target by `now`.
  pub fn done(&self, now: Instant) -> bool {
    self.progress(now) >= 1.0
  }

  /// Heads for `to` from wherever it is at `now`.
  pub fn retarget(&self, to: f32, now: Instant, duration: Duration) -> Self {
    Self::new(self.value(now), to, now, duration)
  }
}
