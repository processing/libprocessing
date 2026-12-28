use std::time::Duration;

use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::time::{Time, TimeUpdateStrategy};

#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct ProcessingFrame(pub u32);

pub fn frame_count(frame: Option<Res<ProcessingFrame>>) -> u32 {
    frame.map(|f| f.0).unwrap_or(0)
}

pub fn set_frame_count(In(n): In<u32>, mut frame: ResMut<ProcessingFrame>) {
    frame.0 = n;
}

/// Frames per second, smoothed like Processing's `frameRate`: starts at 60 and
/// moves 10% toward the instantaneous rate each frame.
#[derive(Resource, Debug, Clone, Copy)]
pub struct ProcessingFrameRate(pub f32);

impl Default for ProcessingFrameRate {
    fn default() -> Self {
        Self(60.0)
    }
}

/// Time between Processing frames; `Time::delta` only spans the last of a frame's `app.update()`s.
#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct ProcessingFrameTime {
    last_elapsed: Option<f64>,
    delta: f32,
}

pub fn advance_frame_count(
    mut frame: ResMut<ProcessingFrame>,
    mut rate: ResMut<ProcessingFrameRate>,
    mut frame_time: ResMut<ProcessingFrameTime>,
    time: Option<Res<Time>>,
) {
    frame.0 = frame.0.wrapping_add(1);
    let Some(elapsed) = time.map(|t| t.elapsed_secs_f64()) else {
        return;
    };
    let dt = frame_time
        .last_elapsed
        .map_or(0.0, |last| (elapsed - last) as f32);
    frame_time.last_elapsed = Some(elapsed);
    frame_time.delta = dt;
    if dt > 0.0 {
        rate.0 = rate.0 * 0.9 + 0.1 / dt;
    }
}

/// The frame rate and frame time of one sketch, for hosts that drive several over one app.
#[derive(Default, Debug, Clone, Copy)]
pub struct FrameTiming {
    rate: ProcessingFrameRate,
    time: ProcessingFrameTime,
}

pub fn frame_timing(rate: Res<ProcessingFrameRate>, time: Res<ProcessingFrameTime>) -> FrameTiming {
    FrameTiming {
        rate: *rate,
        time: *time,
    }
}

pub fn set_frame_timing(
    In(timing): In<FrameTiming>,
    mut rate: ResMut<ProcessingFrameRate>,
    mut time: ResMut<ProcessingFrameTime>,
) {
    *rate = timing.rate;
    *time = timing.time;
}

pub fn frame_rate(rate: Res<ProcessingFrameRate>) -> f32 {
    rate.0
}

pub fn delta_secs(frame_time: Res<ProcessingFrameTime>) -> f32 {
    frame_time.delta
}

pub fn elapsed_secs(time: Option<Res<Time>>) -> f32 {
    time.map(|t| t.elapsed_secs()).unwrap_or(0.0)
}

/// Sketch time stepped by a fixed amount per frame instead of following the wall clock.
#[derive(Resource, Debug, Clone, Copy)]
pub struct SteppedClock {
    start: Instant,
    step: Duration,
    /// how many asked for it; it runs until each has let go
    holders: u32,
    /// the steps taken, so several holders stepping to the same frame move it once
    frame: u64,
    /// the most virtual time took per update before it was stepped
    max_delta: Duration,
}

/// What became of a request to step sketch time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockLock {
    /// time now steps for the caller, who counts its frames from this one and must unlock it
    Held(u64),
    /// something else drives time, and keeps doing so
    Driven,
    /// time is already stepped by this other amount
    Busy(Duration),
}

/// Starts stepping time by `step` per frame, or shares a clock already stepped by `step`.
pub fn lock_clock(
    In(step): In<Duration>,
    mut commands: Commands,
    clock: Option<ResMut<SteppedClock>>,
    strategy: Option<Res<TimeUpdateStrategy>>,
    mut virtual_time: ResMut<Time<Virtual>>,
) -> ClockLock {
    if let Some(mut clock) = clock {
        if clock.step != step {
            return ClockLock::Busy(clock.step);
        }
        clock.holders += 1;
        return ClockLock::Held(clock.frame);
    }
    let manual = matches!(
        strategy.as_deref(),
        Some(TimeUpdateStrategy::ManualInstant(_) | TimeUpdateStrategy::ManualDuration(_))
    );
    if manual {
        return ClockLock::Driven;
    }
    let start = Instant::now();
    let max_delta = virtual_time.max_delta();
    // a step longer than virtual time allows per update would be cut short
    virtual_time.set_max_delta(max_delta.max(step));
    commands.insert_resource(SteppedClock {
        start,
        step,
        holders: 1,
        frame: 0,
        max_delta,
    });
    commands.insert_resource(TimeUpdateStrategy::ManualInstant(start));
    ClockLock::Held(0)
}

/// Moves a stepped clock to `frame` steps from where it started, if it is not there yet.
pub fn step_clock(In(frame): In<u64>, mut commands: Commands, clock: Option<ResMut<SteppedClock>>) {
    let Some(mut clock) = clock else {
        return;
    };
    if frame <= clock.frame {
        return;
    }
    clock.frame = frame;
    let now = clock.start + clock.step.mul_f64(frame as f64);
    commands.insert_resource(TimeUpdateStrategy::ManualInstant(now));
}

/// Lets go of a stepped clock; time follows the wall clock again once nothing holds it.
pub fn unlock_clock(
    mut commands: Commands,
    clock: Option<ResMut<SteppedClock>>,
    mut virtual_time: ResMut<Time<Virtual>>,
) {
    let Some(mut clock) = clock else {
        return;
    };
    clock.holders = clock.holders.saturating_sub(1);
    if clock.holders == 0 {
        virtual_time.set_max_delta(clock.max_delta);
        commands.remove_resource::<SteppedClock>();
        commands.insert_resource(TimeUpdateStrategy::Automatic);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: Duration = Duration::from_millis(500);

    fn world() -> World {
        let mut world = World::new();
        world.insert_resource(Time::<Virtual>::default());
        world
    }

    fn lock(world: &mut World, step: Duration) -> ClockLock {
        world.run_system_cached_with(lock_clock, step).unwrap()
    }

    fn step(world: &mut World, frame: u64) {
        world.run_system_cached_with(step_clock, frame).unwrap();
    }

    fn unlock(world: &mut World) {
        world.run_system_cached(unlock_clock).unwrap();
    }

    fn now(world: &World) -> Instant {
        match world.resource::<TimeUpdateStrategy>() {
            TimeUpdateStrategy::ManualInstant(now) => *now,
            _ => panic!("time is not stepped"),
        }
    }

    #[test]
    fn holders_of_one_clock_step_it_once_per_frame() {
        let mut world = world();
        assert_eq!(lock(&mut world, STEP), ClockLock::Held(0));
        let start = now(&world);
        step(&mut world, 1);
        step(&mut world, 2);
        // a second holder counts its frames from where the clock is
        assert_eq!(lock(&mut world, STEP), ClockLock::Held(2));
        step(&mut world, 3);
        step(&mut world, 3);
        assert_eq!(now(&world), start + STEP * 3);
        // the first lets go; the second carries on from its own count
        unlock(&mut world);
        step(&mut world, 4);
        assert_eq!(now(&world), start + STEP * 4);
        unlock(&mut world);
        assert!(matches!(
            world.resource::<TimeUpdateStrategy>(),
            TimeUpdateStrategy::Automatic
        ));
    }

    #[test]
    fn another_step_is_refused_while_the_clock_is_held() {
        let mut world = world();
        assert_eq!(lock(&mut world, STEP), ClockLock::Held(0));
        assert_eq!(lock(&mut world, STEP * 2), ClockLock::Busy(STEP));
        unlock(&mut world);
        assert_eq!(lock(&mut world, STEP * 2), ClockLock::Held(0));
    }

    #[test]
    fn a_long_step_is_not_cut_short_and_the_limit_comes_back() {
        let mut world = world();
        let limit = world.resource::<Time<Virtual>>().max_delta();
        assert!(STEP > limit);
        lock(&mut world, STEP);
        assert_eq!(world.resource::<Time<Virtual>>().max_delta(), STEP);
        unlock(&mut world);
        assert_eq!(world.resource::<Time<Virtual>>().max_delta(), limit);
    }

    #[test]
    fn a_clock_something_else_drives_is_left_alone() {
        let mut world = world();
        world.insert_resource(TimeUpdateStrategy::ManualDuration(STEP));
        assert_eq!(lock(&mut world, STEP), ClockLock::Driven);
        assert!(world.get_resource::<SteppedClock>().is_none());
    }
}
