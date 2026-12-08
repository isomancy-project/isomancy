//! Time - a wall-clock [`Clock`], a [`FixedTimestep`] accumulator, and a
//! poll-based [`Timer`].
//!
//! Timing helpers, no loop. Following architecture rule 5, `game` owns the
//! `winit` loop; `isomancy_core::time` only hands it the pieces to keep time with.
//! `Clock` and `FixedTimestep` are meant to be used together, in the "fix your
//! timestep" pattern:
//!
//! - [`Clock`] measures **variable** real frame time - the delta a renderer or
//!   UI should move by, and the total elapsed since start.
//! - [`FixedTimestep`] soaks up that variable delta and doles it back out in
//!   **fixed**-size steps, so physics / game logic advance at a constant,
//!   deterministic rate no matter how the frame rate wobbles.
//!
//! ```no_run
//! # use isomancy_core::time::{Clock, FixedTimestep};
//! # use std::time::Duration;
//! let mut clock = Clock::new();
//! let mut fixed = FixedTimestep::from_hz(60.0);
//! # let mut render = |_a: f32| {};
//! # let mut physics = |_dt: Duration| {};
//! loop {
//!     let dt = clock.tick();          // variable, real time this frame
//!     fixed.accumulate(dt);
//!     while let Some(step) = fixed.step() {
//!         physics(step);              // fixed 1/60 s, deterministic
//!     }
//!     render(fixed.alpha());          // interpolate the leftover fraction
//!     # break;
//! }
//! ```

use std::time::{Duration, Instant};

/// A wall-clock timer. Call [`tick`](Clock::tick) once per frame; it measures
/// the real time elapsed since the previous tick and folds it into the running
/// totals.
///
/// This is the **variable**-timestep source: the delta swings with the frame
/// rate. Read [`delta`](Clock::delta) for per-frame movement and
/// [`elapsed`](Clock::elapsed) for time since the clock started.
///
/// For deterministic stepping (tests, replays, headless runs), drive it with
/// [`advance`](Clock::advance) instead of `tick` to inject an exact delta
/// without reading the wall clock.
#[derive(Debug, Clone)]
pub struct Clock {
    last: Instant,
    delta: Duration,
    elapsed: Duration,
}

impl Clock {
    /// Starts the clock. The first [`tick`](Clock::tick) measures from this
    /// moment, so its delta is the time until that first call.
    pub fn new() -> Self {
        Self {
            last: Instant::now(),
            delta: Duration::ZERO,
            elapsed: Duration::ZERO,
        }
    }

    /// Advances to *now*, returning the real time elapsed since the previous
    /// tick (also stored as [`delta`](Clock::delta)).
    pub fn tick(&mut self) -> Duration {
        let now = Instant::now();
        let delta = now.saturating_duration_since(self.last);
        self.last = now;
        self.record(delta);
        delta
    }

    /// Advances by an explicit `delta` without reading the wall clock - for
    /// deterministic loops, tests and replays. Resets the `tick` baseline to
    /// *now*, so the two paths can be mixed without double-counting the gap.
    pub fn advance(&mut self, delta: Duration) {
        self.last = Instant::now();
        self.record(delta);
    }

    fn record(&mut self, delta: Duration) {
        self.delta = delta;
        self.elapsed += delta;
    }

    /// Real time the last [`tick`](Clock::tick) / [`advance`](Clock::advance)
    /// spanned. Zero before the first one.
    pub fn delta(&self) -> Duration {
        self.delta
    }

    /// Total time accumulated since the clock started.
    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }

    /// [`delta`](Clock::delta) as fractional seconds - the convenient form for
    /// `f32` world math.
    pub fn delta_secs(&self) -> f32 {
        self.delta.as_secs_f32()
    }

    /// [`elapsed`](Clock::elapsed) as fractional seconds. Prefer
    /// [`elapsed`](Clock::elapsed) for long-running precision - `f32` seconds
    /// coarsens after a few hours.
    pub fn elapsed_secs(&self) -> f32 {
        self.elapsed.as_secs_f32()
    }
}

impl Default for Clock {
    fn default() -> Self {
        Self::new()
    }
}

/// A fixed-timestep accumulator: the **fixed** counterpart to [`Clock`].
///
/// Feed it each frame's variable delta with [`accumulate`](FixedTimestep::accumulate),
/// then drain whole [`step`](FixedTimestep::step)s until it runs dry:
///
/// ```
/// # use isomancy_core::time::FixedTimestep;
/// # use std::time::Duration;
/// let mut fixed = FixedTimestep::new(Duration::from_millis(10));
/// fixed.accumulate(Duration::from_millis(30)); // exactly 3 steps' worth
/// let mut steps = 0;
/// while let Some(_dt) = fixed.step() {
///     steps += 1;
/// }
/// assert_eq!(steps, 3);
/// ```
///
/// A frame that stalls (a breakpoint, a slow load) would otherwise pile up more
/// time than the simulation can ever catch up on - each recovery step falling
/// further behind, the "spiral of death". [`accumulate`](FixedTimestep::accumulate)
/// clamps the backlog at [`max_accumulated`](FixedTimestep::max_accumulated) to
/// bound it; the excess is simply dropped (the sim briefly runs in slow motion
/// rather than freezing).
#[derive(Debug, Clone)]
pub struct FixedTimestep {
    step: Duration,
    accumulator: Duration,
    max_accumulated: Duration,
}

impl FixedTimestep {
    /// The default backlog clamp: 0.25 s. A frame longer than this is treated
    /// as a hitch and the surplus is discarded.
    pub const DEFAULT_MAX_ACCUMULATED: Duration = Duration::from_millis(250);

    /// A fixed step of `step` real time per simulation update.
    ///
    /// # Panics
    /// If `step` is zero - [`step`](FixedTimestep::step) would never drain and
    /// [`alpha`](FixedTimestep::alpha) would divide by zero.
    pub fn new(step: Duration) -> Self {
        assert!(!step.is_zero(), "fixed timestep must be non-zero");
        Self {
            step,
            accumulator: Duration::ZERO,
            max_accumulated: Self::DEFAULT_MAX_ACCUMULATED,
        }
    }

    /// A fixed step of `hz` updates per second (e.g. `60.0` → a 1/60 s step).
    ///
    /// # Panics
    /// If `hz` is not finite and positive.
    pub fn from_hz(hz: f64) -> Self {
        assert!(
            hz.is_finite() && hz > 0.0,
            "update rate must be finite and positive"
        );
        Self::new(Duration::from_secs_f64(1.0 / hz))
    }

    /// Sets the backlog clamp (see [`max_accumulated`](FixedTimestep::max_accumulated)),
    /// builder-style. Values below one `step` are raised to `step` so at least
    /// one update can always run.
    pub fn with_max_accumulated(mut self, max: Duration) -> Self {
        self.max_accumulated = max.max(self.step);
        self
    }

    /// The fixed step size - the exact delta every [`step`](FixedTimestep::step)
    /// hands back.
    pub fn step_size(&self) -> Duration {
        self.step
    }

    /// The largest backlog [`accumulate`](FixedTimestep::accumulate) will hold
    /// before discarding the surplus.
    pub fn max_accumulated(&self) -> Duration {
        self.max_accumulated
    }

    /// Adds a frame's worth of real time to the backlog, clamped at
    /// [`max_accumulated`](FixedTimestep::max_accumulated).
    pub fn accumulate(&mut self, delta: Duration) {
        self.accumulator = (self.accumulator + delta).min(self.max_accumulated);
    }

    /// Pulls one fixed step off the backlog if a full step has accumulated,
    /// returning its size ([`step_size`](FixedTimestep::step_size)); otherwise
    /// `None`. Loop over it to run every pending update:
    ///
    /// ```
    /// # use isomancy_core::time::FixedTimestep;
    /// # let mut fixed = FixedTimestep::from_hz(60.0);
    /// while let Some(dt) = fixed.step() {
    ///     // physics(world, dt);
    ///     # let _ = dt;
    /// }
    /// ```
    pub fn step(&mut self) -> Option<Duration> {
        if self.accumulator >= self.step {
            self.accumulator -= self.step;
            Some(self.step)
        } else {
            None
        }
    }

    /// How far into the next step the leftover backlog reaches, in `[0, 1)` -
    /// the interpolation factor for rendering between the last two fixed
    /// states, so motion looks smooth even though the sim ticks in discrete
    /// steps. Read it after draining [`step`](FixedTimestep::step)s.
    pub fn alpha(&self) -> f32 {
        self.accumulator.as_secs_f32() / self.step.as_secs_f32()
    }
}

/// Whether a [`Timer`] fires once and stays done, or restarts each time it
/// completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerMode {
    /// Fires a single time; further ticks leave it finished (a skill cooldown,
    /// a one-shot delay).
    Once,
    /// Restarts on every completion, carrying the overshoot into the next
    /// cycle (a periodic tick - spawn cadence, animation frames).
    Repeating,
}

/// A poll-based countdown. Advance it with [`tick`](Timer::tick) each update
/// (using the **fixed** `dt`, so it counts down deterministically) and *read*
/// whether it finished - it never runs a callback and never touches the loop.
///
/// This is the generic value behind game-side timers like cooldowns; the
/// cooldown *component* itself lives in `game` (layer 0 holds no game types),
/// this just does the counting.
///
/// ```
/// # use isomancy_core::time::{Timer, TimerMode};
/// # use std::time::Duration;
/// // A 2 s skill cooldown.
/// let mut cooldown = Timer::once(Duration::from_secs(2));
/// cooldown.tick(Duration::from_millis(1500));
/// assert!(!cooldown.finished());
/// cooldown.tick(Duration::from_millis(600)); // crosses 2 s
/// assert!(cooldown.just_finished());
/// assert!(cooldown.finished());
/// ```
#[derive(Debug, Clone)]
pub struct Timer {
    duration: Duration,
    elapsed: Duration,
    mode: TimerMode,
    /// Latched once a `Once` timer completes; unused by `Repeating` (which
    /// reports completion only through `times_finished_this_tick`).
    finished: bool,
    /// Whole cycles completed during the most recent [`tick`](Timer::tick).
    times_finished_this_tick: u32,
}

impl Timer {
    /// A timer of length `duration` in the given `mode`.
    ///
    /// # Panics
    /// If `duration` is zero - a zero-length `Repeating` timer would complete
    /// unbounded cycles per tick.
    pub fn new(duration: Duration, mode: TimerMode) -> Self {
        assert!(!duration.is_zero(), "timer duration must be non-zero");
        Self {
            duration,
            elapsed: Duration::ZERO,
            mode,
            finished: false,
            times_finished_this_tick: 0,
        }
    }

    /// A one-shot timer (see [`TimerMode::Once`]).
    pub fn once(duration: Duration) -> Self {
        Self::new(duration, TimerMode::Once)
    }

    /// A repeating timer (see [`TimerMode::Repeating`]).
    pub fn repeating(duration: Duration) -> Self {
        Self::new(duration, TimerMode::Repeating)
    }

    /// Advances by `delta`, returning `&self` so a poll can be chained
    /// (`timer.tick(dt).just_finished()`).
    ///
    /// A `Repeating` timer that crosses several cycles in one `delta` wraps the
    /// remainder into the next cycle and counts every completion in
    /// [`times_finished_this_tick`](Timer::times_finished_this_tick). A finished
    /// `Once` timer ignores further time until [`reset`](Timer::reset).
    pub fn tick(&mut self, delta: Duration) -> &Self {
        if self.mode == TimerMode::Once && self.finished {
            self.times_finished_this_tick = 0;
            return self;
        }

        self.elapsed += delta;

        if self.elapsed < self.duration {
            self.times_finished_this_tick = 0;
            return self;
        }

        match self.mode {
            TimerMode::Once => {
                self.finished = true;
                self.times_finished_this_tick = 1;
                self.elapsed = self.duration; // clamp; fraction() reads 1.0
            }
            TimerMode::Repeating => {
                // Integer-divide the overshoot into whole cycles + remainder.
                // Durations here are short, so the nanos fit comfortably.
                let dur = self.duration.as_nanos();
                let elapsed = self.elapsed.as_nanos();
                self.times_finished_this_tick = (elapsed / dur).min(u32::MAX as u128) as u32;
                self.elapsed = Duration::from_nanos((elapsed % dur) as u64);
                self.finished = true;
            }
        }
        self
    }

    /// Whether the most recent [`tick`](Timer::tick) completed at least one
    /// cycle - the edge to react on (fire the effect, emit the tick). True for
    /// exactly one tick per completion, either mode.
    pub fn just_finished(&self) -> bool {
        self.times_finished_this_tick > 0
    }

    /// Whether the timer is done. For [`Once`](TimerMode::Once) this latches
    /// true and stays (poll it as "is the cooldown ready?"); for
    /// [`Repeating`](TimerMode::Repeating) it equals
    /// [`just_finished`](Timer::just_finished) (a repeating timer is only
    /// momentarily "done").
    pub fn finished(&self) -> bool {
        match self.mode {
            TimerMode::Once => self.finished,
            TimerMode::Repeating => self.just_finished(),
        }
    }

    /// Whole cycles completed during the most recent [`tick`](Timer::tick) -
    /// usually 0 or 1, but more when a large `delta` skips several
    /// `Repeating` cycles at once. Always ≤ 1 for [`Once`](TimerMode::Once).
    pub fn times_finished_this_tick(&self) -> u32 {
        self.times_finished_this_tick
    }

    /// Time counted into the current cycle (clamped at `duration` for a
    /// finished [`Once`](TimerMode::Once)).
    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }

    /// Time left in the current cycle (`duration - elapsed`, saturating).
    pub fn remaining(&self) -> Duration {
        self.duration.saturating_sub(self.elapsed)
    }

    /// Progress through the current cycle in `[0, 1]` - the value to drive a
    /// cooldown sweep or fade from.
    pub fn fraction(&self) -> f32 {
        self.elapsed.as_secs_f32() / self.duration.as_secs_f32()
    }

    /// The configured cycle length.
    pub fn duration(&self) -> Duration {
        self.duration
    }

    /// The timer's mode.
    pub fn mode(&self) -> TimerMode {
        self.mode
    }

    /// Rewinds to the start: zero elapsed, not finished. Reuse a `Once` timer
    /// (re-arm a cooldown) without allocating a new one.
    pub fn reset(&mut self) {
        self.elapsed = Duration::ZERO;
        self.finished = false;
        self.times_finished_this_tick = 0;
    }
}

#[cfg(test)]
mod tests;
