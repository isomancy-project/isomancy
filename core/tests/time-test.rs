//! Integration tests for `isomancy_core::time` (R16: each engine crate carries its own).

use std::time::Duration;

use isomancy_core::time::{Clock, FixedTimestep, Timer, TimerMode};

#[test]
fn clock_starts_at_zero() {
    let clock = Clock::new();
    assert_eq!(clock.delta(), Duration::ZERO);
    assert_eq!(clock.elapsed(), Duration::ZERO);
}

#[test]
fn advance_accumulates_elapsed_and_tracks_last_delta() {
    let mut clock = Clock::new();
    clock.advance(Duration::from_millis(16));
    assert_eq!(clock.delta(), Duration::from_millis(16));
    assert_eq!(clock.elapsed(), Duration::from_millis(16));

    clock.advance(Duration::from_millis(20));
    assert_eq!(
        clock.delta(),
        Duration::from_millis(20),
        "delta is only the last frame"
    );
    assert_eq!(
        clock.elapsed(),
        Duration::from_millis(36),
        "elapsed is the running total"
    );
}

#[test]
fn delta_and_elapsed_secs_match_durations() {
    let mut clock = Clock::new();
    clock.advance(Duration::from_millis(500));
    assert!((clock.delta_secs() - 0.5).abs() < 1e-6);
    assert!((clock.elapsed_secs() - 0.5).abs() < 1e-6);
}

#[test]
fn tick_advances_monotonically() {
    // Real wall-clock read: we can't assert an exact value, only sane behaviour.
    let mut clock = Clock::new();
    let d1 = clock.tick();
    let d2 = clock.tick();
    assert_eq!(clock.delta(), d2);
    assert_eq!(clock.elapsed(), d1 + d2);
}

#[test]
fn from_hz_sets_the_expected_step() {
    let fixed = FixedTimestep::from_hz(60.0);
    // 1/60 s, within f64->Duration rounding.
    assert!((fixed.step_size().as_secs_f64() - 1.0 / 60.0).abs() < 1e-9);
}

#[test]
fn drains_whole_steps_and_keeps_the_remainder() {
    let mut fixed = FixedTimestep::new(Duration::from_millis(10));
    fixed.accumulate(Duration::from_millis(25)); // 2 whole steps + 5 ms
    let mut steps = 0;
    while let Some(dt) = fixed.step() {
        assert_eq!(dt, Duration::from_millis(10));
        steps += 1;
    }
    assert_eq!(steps, 2);
    // 5 ms of a 10 ms step is left over → alpha ~0.5.
    assert!(
        (fixed.alpha() - 0.5).abs() < 1e-5,
        "alpha was {}",
        fixed.alpha()
    );
}

#[test]
fn no_step_until_a_full_step_accumulates() {
    let mut fixed = FixedTimestep::new(Duration::from_millis(10));
    fixed.accumulate(Duration::from_millis(9));
    assert_eq!(fixed.step(), None);
    assert!((fixed.alpha() - 0.9).abs() < 1e-5);

    fixed.accumulate(Duration::from_millis(2)); // now 11 ms
    assert_eq!(fixed.step(), Some(Duration::from_millis(10)));
    assert_eq!(fixed.step(), None);
}

#[test]
fn accumulate_clamps_the_backlog_against_the_spiral_of_death() {
    let mut fixed = FixedTimestep::new(Duration::from_millis(10))
        .with_max_accumulated(Duration::from_millis(50));
    // A giant hitch: 10 seconds in one frame.
    fixed.accumulate(Duration::from_secs(10));
    let mut steps = 0;
    while fixed.step().is_some() {
        steps += 1;
    }
    // Backlog was capped at 50 ms → at most 5 catch-up steps, not 1000.
    assert_eq!(steps, 5);
}

#[test]
fn max_accumulated_is_never_below_one_step() {
    // Asking for a clamp smaller than a step would strand time and stall; it's
    // raised to one step so an update can always run.
    let fixed = FixedTimestep::new(Duration::from_millis(10))
        .with_max_accumulated(Duration::from_millis(1));
    assert_eq!(fixed.max_accumulated(), Duration::from_millis(10));
}

#[test]
fn alpha_stays_in_unit_range() {
    let mut fixed = FixedTimestep::new(Duration::from_millis(10));
    fixed.accumulate(Duration::from_millis(9));
    let a = fixed.alpha();
    assert!((0.0..1.0).contains(&a), "alpha {a} out of [0, 1)");
}

#[test]
#[should_panic]
fn zero_step_panics() {
    let _ = FixedTimestep::new(Duration::ZERO);
}

#[test]
#[should_panic]
fn non_positive_hz_panics() {
    let _ = FixedTimestep::from_hz(0.0);
}

#[test]
fn once_timer_fires_exactly_once_then_stays_finished() {
    let mut t = Timer::once(Duration::from_secs(2));
    t.tick(Duration::from_millis(1500));
    assert!(!t.finished());
    assert!(!t.just_finished());

    t.tick(Duration::from_millis(600)); // crosses 2 s
    assert!(t.finished());
    assert!(t.just_finished(), "the completing tick reports the edge");
    assert_eq!(t.times_finished_this_tick(), 1);

    t.tick(Duration::from_secs(5)); // further time is ignored
    assert!(t.finished(), "Once stays finished");
    assert!(!t.just_finished(), "but the edge fires only once");
    assert_eq!(t.times_finished_this_tick(), 0);
    assert_eq!(
        t.elapsed(),
        Duration::from_secs(2),
        "elapsed clamps at duration"
    );
}

#[test]
fn once_timer_progress_and_remaining() {
    let mut t = Timer::once(Duration::from_secs(4));
    t.tick(Duration::from_secs(1));
    assert!((t.fraction() - 0.25).abs() < 1e-6);
    assert_eq!(t.remaining(), Duration::from_secs(3));
}

#[test]
fn repeating_timer_wraps_the_remainder() {
    let mut t = Timer::repeating(Duration::from_millis(100));
    t.tick(Duration::from_millis(250)); // two cycles + 50 ms
    assert!(t.just_finished());
    assert!(t.finished(), "repeating is 'finished' on the wrapping tick");
    assert_eq!(t.times_finished_this_tick(), 2);
    assert_eq!(
        t.elapsed(),
        Duration::from_millis(50),
        "overshoot carries over"
    );

    // A tick that doesn't complete a cycle clears the edge.
    t.tick(Duration::from_millis(10));
    assert!(!t.just_finished());
    assert!(!t.finished());
    assert_eq!(t.times_finished_this_tick(), 0);
    assert_eq!(t.elapsed(), Duration::from_millis(60));
}

#[test]
fn repeating_timer_fires_each_cycle() {
    let mut t = Timer::repeating(Duration::from_millis(100));
    let mut fires = 0;
    // Ten 30 ms ticks = 300 ms → exactly 3 completions.
    for _ in 0..10 {
        if t.tick(Duration::from_millis(30)).just_finished() {
            fires += t.times_finished_this_tick();
        }
    }
    assert_eq!(fires, 3);
}

#[test]
fn reset_rearms_the_timer() {
    let mut t = Timer::once(Duration::from_secs(1));
    t.tick(Duration::from_secs(1));
    assert!(t.finished());

    t.reset();
    assert!(!t.finished());
    assert!(!t.just_finished());
    assert_eq!(t.elapsed(), Duration::ZERO);

    t.tick(Duration::from_millis(500));
    assert!(!t.finished(), "counts down fresh after reset");
}

#[test]
fn mode_and_duration_are_reported() {
    let t = Timer::repeating(Duration::from_millis(250));
    assert_eq!(t.mode(), TimerMode::Repeating);
    assert_eq!(t.duration(), Duration::from_millis(250));
}

#[test]
#[should_panic]
fn zero_duration_timer_panics() {
    let _ = Timer::once(Duration::ZERO);
}
