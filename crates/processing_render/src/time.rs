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
    now: Instant,
    step: Duration,
    /// how many asked for it; it runs until each has let go
    holders: u32,
    /// the frame it last stepped in, so it steps once per frame however many hold it
    stepped_in: Option<u32>,
}

/// What became of a request to step sketch time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockLock {
    /// time now steps for the caller, who must unlock it
    Held,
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
) -> ClockLock {
    if let Some(mut clock) = clock {
        if clock.step != step {
            return ClockLock::Busy(clock.step);
        }
        clock.holders += 1;
        return ClockLock::Held;
    }
    let manual = matches!(
        strategy.as_deref(),
        Some(TimeUpdateStrategy::ManualInstant(_) | TimeUpdateStrategy::ManualDuration(_))
    );
    if manual {
        return ClockLock::Driven;
    }
    let now = Instant::now();
    commands.insert_resource(SteppedClock {
        now,
        step,
        holders: 1,
        stepped_in: None,
    });
    commands.insert_resource(TimeUpdateStrategy::ManualInstant(now));
    ClockLock::Held
}

/// Advances a stepped clock, once per frame.
pub fn step_clock(
    mut commands: Commands,
    clock: Option<ResMut<SteppedClock>>,
    frame: Option<Res<ProcessingFrame>>,
) {
    let Some(mut clock) = clock else {
        return;
    };
    let frame = frame.map_or(0, |frame| frame.0);
    if clock.stepped_in == Some(frame) {
        return;
    }
    clock.stepped_in = Some(frame);
    let step = clock.step;
    clock.now += step;
    commands.insert_resource(TimeUpdateStrategy::ManualInstant(clock.now));
}

/// Lets go of a stepped clock; time follows the wall clock again once nothing holds it.
pub fn unlock_clock(mut commands: Commands, clock: Option<ResMut<SteppedClock>>) {
    let Some(mut clock) = clock else {
        return;
    };
    clock.holders = clock.holders.saturating_sub(1);
    if clock.holders == 0 {
        commands.remove_resource::<SteppedClock>();
        commands.insert_resource(TimeUpdateStrategy::Automatic);
    }
}
