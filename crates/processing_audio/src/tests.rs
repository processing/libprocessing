use std::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use audioadapter_buffers::direct::InterleavedSlice;
use bevy::prelude::*;
use bevy_seedling::context::SampleRate;
use bevy_seedling::firewheel::backend::BackendProcessInfo;
use bevy_seedling::firewheel::node::{NodeID, StreamStatus};
use bevy_seedling::firewheel::{ActivateInfo, FirewheelContext};
use bevy_seedling::prelude::*;

use processing_core::config::{Config, ConfigKey};

use crate::device::{self, AudioDeviceState, AudioStatus};
use crate::graph::{self, AudioNodeKind, AudioPorts};
use crate::native::{self, AudioBackend};
use crate::{patchbay, sample};

const MOCK_RATE: NonZeroU32 = NonZeroU32::new(48_000).unwrap();
const MOCK_CHANNELS: usize = 2;

#[derive(Resource)]
struct MockStream(Arc<AtomicBool>);

/// `MockBackendPlugin` at the configured block size.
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

fn node_id(app: &App, e: Entity) -> NodeID {
    app.world()
        .get::<FirewheelNode>(e)
        .expect("node acquired")
        .0
}

/// (src, src_port, dst, dst_port)
fn edges(app: &mut App) -> Vec<(NodeID, u32, NodeID, u32)> {
    let mut edges = app.world_mut().resource_mut::<AudioContext>().with(|cx| {
        cx.edges()
            .map(|e| (e.src_node, e.src_port, e.dst_node, e.dst_port))
            .collect::<Vec<_>>()
    });
    edges.sort_by_key(|&(_, sp, _, dp)| (sp, dp));
    edges
}

#[test]
fn graph_width_follows_config() {
    let mut app = test_app(8);
    let world = app.world_mut();
    let input = graph::graph_input(world).unwrap();
    let output = graph::graph_output(world).unwrap();
    assert_eq!(world.get::<AudioPorts>(input).unwrap().outputs, 8);
    assert_eq!(world.get::<AudioPorts>(output).unwrap().inputs, 8);

    let (ins, outs) = world.resource_mut::<AudioContext>().with(|cx| {
        let i = cx.node_info(cx.graph_in_node_id()).unwrap();
        let o = cx.node_info(cx.graph_out_node_id()).unwrap();
        (
            i.info.channel_config.num_outputs.get(),
            o.info.channel_config.num_inputs.get(),
        )
    });
    assert_eq!((ins, outs), (8, 8));
}

#[test]
fn connect_makes_exactly_the_given_edges() {
    let mut app = test_app(8);
    let world = app.world_mut();
    let input = graph::graph_input(world).unwrap();
    let output = graph::graph_output(world).unwrap();
    let filter = graph::node_create(In((AudioNodeKind::Lowpass, 1)), world).unwrap();

    // in 5 -> filter -> out 7; in 4 -> out 4 passthrough
    graph::connect(In((input, filter, vec![(5, 0)])), world).unwrap();
    graph::connect(In((filter, output, vec![(0, 7)])), world).unwrap();
    graph::connect(In((input, output, vec![(4, 4)])), world).unwrap();
    app.update();

    let (i, f, o) = (
        node_id(&app, input),
        node_id(&app, filter),
        node_id(&app, output),
    );
    assert_eq!(
        edges(&mut app),
        vec![(f, 0, o, 7), (i, 4, o, 4), (i, 5, f, 0)]
    );

    let world = app.world_mut();
    graph::disconnect(In((input, output, vec![(4, 4)])), world).unwrap();
    app.update();
    assert_eq!(edges(&mut app), vec![(f, 0, o, 7), (i, 5, f, 0)]);
}

#[test]
fn out_of_range_ports_are_errors() {
    let mut app = test_app(8);
    let world = app.world_mut();
    let input = graph::graph_input(world).unwrap();
    let filter = graph::node_create(In((AudioNodeKind::Svf, 2)), world).unwrap();
    assert!(graph::connect(In((input, filter, vec![(8, 0)])), world).is_err());
    assert!(graph::connect(In((input, filter, vec![(0, 2)])), world).is_err());
    assert!(graph::connect(In((input, filter, vec![(7, 1)])), world).is_ok());
}

#[test]
fn set_param_by_name() {
    let mut app = test_app(2);
    let world = app.world_mut();
    let svf = graph::node_create(In((AudioNodeKind::Svf, 3)), world).unwrap();
    graph::node_set(In((svf, "cutoff_hz".into(), 1234.0)), world).unwrap();
    graph::node_set_variant(In((svf, "filter_type".into(), "Bandpass".into())), world).unwrap();
    assert_eq!(
        graph::node_get(In((svf, "cutoff_hz".into())), world).unwrap(),
        1234.0
    );
    let node = world.get::<SvfNode<3>>(svf).unwrap();
    assert_eq!(
        node.filter_type,
        bevy_seedling::firewheel::nodes::svf::SvfType::Bandpass
    );
    assert!(graph::node_set(In((svf, "nope".into(), 1.0)), world).is_err());

    let vol = graph::node_create(In((AudioNodeKind::Volume, 8)), world).unwrap();
    graph::node_set(In((vol, "volume".into(), 0.5)), world).unwrap();
    assert_eq!(
        world.get::<VolumeNode>(vol).unwrap().volume,
        Volume::Linear(0.5)
    );
}

#[test]
fn samplers_are_separate_pools_with_their_own_outputs() {
    let mut app = test_app(8);
    let world = app.world_mut();
    let output = graph::graph_output(world).unwrap();
    let a = sample::sampler_create(In((1, 2)), world).unwrap();
    let b = sample::sampler_create(In((2, 2)), world).unwrap();
    graph::connect(In((a, output, vec![(0, 6)])), world).unwrap();
    graph::connect(In((b, output, vec![(0, 0), (1, 1)])), world).unwrap();
    app.update();
    app.update();

    let (na, nb, o) = (node_id(&app, a), node_id(&app, b), node_id(&app, output));
    assert_ne!(na, nb);
    let to_output: Vec<_> = edges(&mut app).into_iter().filter(|e| e.2 == o).collect();
    assert_eq!(to_output, vec![(nb, 0, o, 0), (na, 0, o, 6), (nb, 1, o, 1)]);
}

#[test]
fn sample_plays_through_a_sampler_to_completion() {
    let mut app = test_app(2);
    let world = app.world_mut();
    let output = graph::graph_output(world).unwrap();
    let pluck = sample::sample_load(In("audio/pluck.wav".into()), world).unwrap();
    let sampler = sample::sampler_create(In((2, 2)), world).unwrap();
    graph::connect(In((sampler, output, vec![(0, 0), (1, 1)])), world).unwrap();
    app.update();

    let world = app.world_mut();
    let playback = sample::sample_play(In((sampler, pluck, 0.8)), world).unwrap();

    let mut assigned = false;
    for _ in 0..50 {
        app.update();
        if app
            .world()
            .get::<bevy_seedling::pool::Sampler>(playback)
            .is_some()
        {
            assigned = true;
            break;
        }
    }
    assert!(assigned, "no sampler voice took the sample");

    let began = std::time::Instant::now();
    while app.world().get_entity(playback).is_ok() {
        assert!(
            began.elapsed() < std::time::Duration::from_secs(5),
            "playback never finished"
        );
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(began.elapsed() > std::time::Duration::from_millis(500));
}

#[test]
fn meter_reads_a_signal() {
    let mut app = test_app(2);
    let world = app.world_mut();
    let noise = graph::node_create(In((AudioNodeKind::WhiteNoise, 1)), world).unwrap();
    let meter = graph::node_create(In((AudioNodeKind::Meter, 1)), world).unwrap();
    let silent = graph::node_create(In((AudioNodeKind::Meter, 1)), world).unwrap();
    graph::connect(In((noise, meter, vec![(0, 0)])), world).unwrap();

    let began = std::time::Instant::now();
    let mut level = 0.0;
    while level == 0.0 && began.elapsed() < std::time::Duration::from_secs(3) {
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(10));
        level = graph::meter_level(In(meter), app.world_mut()).unwrap();
    }
    assert!(level > 0.01, "meter never saw the noise (level {level})");
    assert_eq!(
        graph::meter_level(In(silent), app.world_mut()).unwrap(),
        0.0
    );
    assert!(graph::meter_level(In(noise), app.world_mut()).is_err());
}

#[test]
fn jacks_pass_signal_through_and_meter_it() {
    let mut app = test_app(4);
    let world = app.world_mut();
    let out2 = patchbay::jack_output(In(2), world).unwrap();
    assert!(patchbay::jack_output(In(4), world).is_err());
    assert!(patchbay::jack_input(In(3), world).is_ok());

    // noise -> meter -> jack 2
    let noise = graph::node_create(In((AudioNodeKind::WhiteNoise, 1)), world).unwrap();
    let inline = graph::node_create(In((AudioNodeKind::Meter, 1)), world).unwrap();
    graph::connect(In((noise, inline, vec![(0, 0)])), world).unwrap();
    graph::connect(In((inline, out2, vec![(0, 0)])), world).unwrap();

    let output = graph::graph_output(world).unwrap();
    let began = std::time::Instant::now();
    let mut levels = patchbay::AudioJackLevels::default();
    while began.elapsed() < std::time::Duration::from_secs(3) {
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(10));
        levels = patchbay::jack_levels(app.world_mut()).unwrap();
        if levels.outputs[2] > 0.0 {
            break;
        }
    }
    assert_eq!(levels.inputs.len(), 4);
    assert_eq!(levels.outputs.len(), 4);
    assert!(levels.outputs[2] > 0.01, "no signal on jack 2: {levels:?}");
    assert_eq!(levels.outputs[0], 0.0);

    // and the jack is wired to graph output port 2
    let (j, o) = (node_id(&app, out2), node_id(&app, output));
    assert!(edges(&mut app).contains(&(j, 0, o, 2)));
}

#[test]
fn unwired_nodes_are_not_auto_connected() {
    let mut app = test_app(2);
    let world = app.world_mut();
    let output = graph::graph_output(world).unwrap();
    let bus = world
        .spawn((MainBus, VolumeNode::default(), ChannelMapping::Discrete))
        .id();
    world.commands().entity(bus).connect(output);
    world.flush();
    let noise = graph::node_create(In((AudioNodeKind::WhiteNoise, 1)), world).unwrap();
    let sampler = sample::sampler_create(In((2, 1)), world).unwrap();
    for _ in 0..3 {
        app.update();
    }

    let (n, s) = (node_id(&app, noise), node_id(&app, sampler));
    let leaks: Vec<_> = edges(&mut app)
        .into_iter()
        .filter(|e| e.0 == n || e.0 == s)
        .collect();
    assert!(leaks.is_empty(), "unwired nodes got edges: {leaks:?}");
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
    assert!(graph::graph_output(world).is_err());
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
    let output = graph::graph_output(world).unwrap();
    assert_eq!(world.get::<AudioPorts>(output).unwrap().inputs, 8);
    // no microphone unless asked for
    assert_eq!(world.resource::<AudioDeviceState>().want_input, None);
}

#[test]
fn restart_keeps_the_patch() {
    let mut app = test_app(8);
    let world = app.world_mut();
    let input = graph::graph_input(world).unwrap();
    let output = graph::graph_output(world).unwrap();
    let filter = graph::node_create(In((AudioNodeKind::Lowpass, 1)), world).unwrap();
    graph::connect(In((input, filter, vec![(1, 0)])), world).unwrap();
    graph::connect(In((filter, output, vec![(0, 3)])), world).unwrap();
    app.update();
    let before = edges(&mut app);
    assert_eq!(before.len(), 2);

    stop_mock_stream(app.world_mut());
    let world = app.world_mut();
    let extra = graph::node_create(In((AudioNodeKind::Meter, 1)), world).unwrap();
    graph::connect(In((input, extra, vec![(2, 0)])), world).unwrap();
    app.update();

    start_mock_stream(app.world_mut());
    app.update();
    let after = edges(&mut app);
    assert_eq!(after.len(), 3);
    assert!(before.iter().all(|e| after.contains(e)));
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
    let world = app.world_mut();
    let noise = graph::node_create(In((AudioNodeKind::WhiteNoise, 1)), world).unwrap();
    let filter = graph::node_create(In((AudioNodeKind::Lowpass, 1)), world).unwrap();
    let meter = graph::node_create(In((AudioNodeKind::Meter, 1)), world).unwrap();
    graph::connect(In((noise, filter, vec![(0, 0)])), world).unwrap();
    graph::connect(In((filter, meter, vec![(0, 0)])), world).unwrap();
    app.update();
    assert_processing(&mut app, "before any restart");

    for frames in [64, 512, 128, 1024, 256] {
        let world = app.world_mut();
        world.resource_mut::<AudioDeviceState>().block_frames = frames;
        restart(world);
        restart(world);
        assert_processing(&mut app, &format!("after restarting at {frames} frames"));
        app.update();
    }

    let began = Instant::now();
    let mut level = 0.0;
    while level == 0.0 && began.elapsed() < Duration::from_secs(3) {
        app.update();
        std::thread::sleep(Duration::from_millis(10));
        level = graph::meter_level(In(meter), app.world_mut()).unwrap();
    }
    assert!(level > 0.01, "patch lost across restarts (level {level})");
}
