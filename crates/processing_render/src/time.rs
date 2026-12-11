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
}

/// Starts stepping time by `step` per [`step_clock`]; a clock already stepped keeps its step.
pub fn lock_clock(
    In(step): In<Duration>,
    mut commands: Commands,
    clock: Option<Res<SteppedClock>>,
    strategy: Option<Res<TimeUpdateStrategy>>,
) -> bool {
    let manual = matches!(
        strategy.as_deref(),
        Some(TimeUpdateStrategy::ManualInstant(_) | TimeUpdateStrategy::ManualDuration(_))
    );
    if clock.is_some() || manual {
        return false;
    }
    let now = Instant::now();
    commands.insert_resource(SteppedClock { now, step });
    commands.insert_resource(TimeUpdateStrategy::ManualInstant(now));
    true
}

pub fn step_clock(mut commands: Commands, clock: Option<ResMut<SteppedClock>>) {
    let Some(mut clock) = clock else {
        return;
    };
    let step = clock.step;
    clock.now += step;
    commands.insert_resource(TimeUpdateStrategy::ManualInstant(clock.now));
}

pub fn unlock_clock(mut commands: Commands, clock: Option<Res<SteppedClock>>) {
    if clock.is_some() {
        commands.remove_resource::<SteppedClock>();
        commands.insert_resource(TimeUpdateStrategy::Automatic);
    }
}
