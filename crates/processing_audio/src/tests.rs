use std::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use audioadapter_buffers::direct::InterleavedSlice;
use bevy::prelude::*;
use bevy_seedling::context::SampleRate;
use bevy_seedling::firewheel::backend::BackendProcessInfo;
use bevy_seedling::firewheel::node::StreamStatus;
use bevy_seedling::firewheel::{ActivateInfo, FirewheelContext};
use bevy_seedling::prelude::*;

use processing_core::config::{Config, ConfigKey};

use crate::device::{self, AudioDeviceState, AudioStatus};
use crate::native::{self, AudioBackend};

const MOCK_RATE: NonZeroU32 = NonZeroU32::new(48_000).unwrap();
const MOCK_CHANNELS: usize = 2;

#[derive(Resource)]
struct MockStream(Arc<AtomicBool>);

/// Like seedling's `MockBackendPlugin`, but at the configured block size.
pub(crate) fn start_mock_stream(world: &mut World) {
    let block_frames = world.resource::<AudioDeviceState>().block_frames as usize;
    let stop = world
        .resource_mut::<AudioContext>()
        .with(|cx| (!cx.is_active()).then(|| spawn_mock_processor(cx, block_frames)));
    if let Some(stop) = stop {
        world.insert_resource(MockStream(stop));
    }
    if !world.contains_resource::<SampleRate>() {
        world.insert_resource(SampleRate::new(MOCK_RATE));
        world.trigger(bevy_seedling::context::StreamStartEvent {
            sample_rate: MOCK_RATE,
        });
    }
}

pub(crate) fn stop_mock_stream(world: &mut World) {
    if let Some(MockStream(stop)) = world.remove_resource::<MockStream>() {
        stop.store(true, Ordering::Relaxed);
        world
            .resource_mut::<AudioContext>()
            .with(device::wait_until_inactive);
    }
}

fn spawn_mock_processor(cx: &mut FirewheelContext, block_frames: usize) -> Arc<AtomicBool> {
    let mut processor = cx
        .activate(ActivateInfo {
            sample_rate: MOCK_RATE,
            max_block_frames: NonZeroU32::new(block_frames as u32).unwrap(),
            num_stream_in_channels: MOCK_CHANNELS as u32,
            num_stream_out_channels: MOCK_CHANNELS as u32,
            input_to_output_latency_seconds: 0.0,
        })
        .unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    std::thread::spawn(move || {
        let block = Duration::from_secs_f64(block_frames as f64 / MOCK_RATE.get() as f64);
        let input = vec![0f32; block_frames * MOCK_CHANNELS];
        let mut output = vec![0f32; block_frames * MOCK_CHANNELS];
        let began = Instant::now();
        while !stopped.load(Ordering::Relaxed) {
            let now = Instant::now();
            let input = InterleavedSlice::new(&input, MOCK_CHANNELS, block_frames).unwrap();
            let mut output =
                InterleavedSlice::new_mut(&mut output, MOCK_CHANNELS, block_frames).unwrap();
            processor.process(
                &input,
                &mut output,
                BackendProcessInfo {
                    frames: block_frames,
                    process_timestamp: Some(now),
                    duration_since_stream_start: now - began,
                    input_stream_status: StreamStatus::empty(),
                    output_stream_status: StreamStatus::empty(),
                    dropped_frames: 0,
                    process_to_playback_delay: None,
                },
            );
            std::thread::sleep(block);
        }
    });
    stop
}

fn base_app(config: Config) -> App {
    let mut app = App::new();
    app.insert_resource(config).add_plugins((
        MinimalPlugins,
        AssetPlugin {
            file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets").into(),
            ..default()
        },
        bevy::transform::TransformPlugin,
    ));
    app
}

fn test_app(graph_channels: u32) -> App {
    let mut config = Config::new();
    config.set(ConfigKey::AudioGraphChannels, graph_channels.to_string());
    let mut app = base_app(config);
    native::build(&mut app, AudioBackend::Mock);
    app.finish();
    app.cleanup();
    app.update();
    app.update();
    app
}

fn restart(world: &mut World) {
    stop_mock_stream(world);
    start_mock_stream(world);
}

#[test]
fn audio_is_off_unless_enabled() {
    let mut app = base_app(Config::new());
    app.add_plugins(crate::AudioPlugin);
    app.finish();
    app.cleanup();
    app.update();
    let world = app.world_mut();
    assert!(!world.contains_resource::<AudioContext>());
    assert!(!world.contains_resource::<AudioDeviceState>());
}

#[test]
fn startup_opens_the_stream() {
    let mut app = test_app(8);
    let world = app.world_mut();
    assert!(world.contains_resource::<SampleRate>());
    assert_eq!(
        world.resource::<AudioDeviceState>().status(),
        AudioStatus::Running
    );
    assert!(
        world
            .resource_mut::<AudioContext>()
            .with(|cx| cx.is_active())
    );
    assert_eq!(world.resource::<AudioDeviceState>().want_input, None);
}

fn heartbeat(app: &mut App) -> i64 {
    app.world_mut()
        .resource_mut::<AudioContext>()
        .with(|cx| cx.heartbeat())
}

fn assert_processing(app: &mut App, context: &str) {
    let start = heartbeat(app);
    let began = Instant::now();
    while heartbeat(app) == start {
        assert!(
            began.elapsed() < Duration::from_secs(2),
            "audio thread stopped processing {context}"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn restart_with_new_block_sizes_keeps_running() {
    let mut app = test_app(2);
    app.update();
    assert_processing(&mut app, "before any restart");

    for frames in [64, 512, 128, 1024, 256] {
        let world = app.world_mut();
        world.resource_mut::<AudioDeviceState>().block_frames = frames;
        restart(world);
        // again, before the processor has run
        restart(world);
        assert_processing(&mut app, &format!("after restarting at {frames} frames"));
        app.update();
    }
}
