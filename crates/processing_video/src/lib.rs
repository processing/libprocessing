use bevy::asset::AssetPath;
use bevy::asset::io::AssetSourceId;
use bevy::ecs::lifecycle::HookContext;
use bevy::ecs::system::RunSystemOnce;
use bevy::ecs::world::DeferredWorld;
use bevy::prelude::*;

pub use nannou_video::{
    HwAccelPolicy, NannouVideoPlugin, NetworkPreset, PlaybackMode, SeekTo, Video,
    VideoAssetLoaderError, VideoEnded, VideoFailed, VideoLoaded, VideoLoaderSettings, VideoLooped,
    VideoOutput, VideoPlayer, VideoResize, VideoSeeked, VideoSource,
};

mod record;
pub use record::{
    RecorderCodec, RecorderPixelFormat, VideoRecordError, VideoRecorder, VideoRecorderConfig,
    check_container, ffmpeg_configuration, ffmpeg_license, load_ffmpeg,
};

use bevy::color::{ColorToPacked, Srgba};
use bevy::render::render_resource::TextureFormat;
use processing_core::app_mut;
use processing_core::error::{ProcessingError, Result};
use std::time::{Duration, Instant};

use processing_render::{
    clock_lock, clock_step, graphics_changes, graphics_readback, graphics_readback_raw, image,
    image_destroy, image_readback, image_size, time::ClockLock,
};

#[derive(Component)]
pub struct ProcessingVideo;

/// A video that has shown a decoded frame.
#[derive(Component)]
struct FirstFrame;

/// Why a video stopped decoding.
#[derive(Component)]
struct Failed(String);

/// Playback through `nannou_video`, with what a video needs to report that it is ready or broken.
pub struct VideoPlugin;

impl Plugin for VideoPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(NannouVideoPlugin)
            .add_observer(remember_failure)
            .add_systems(PostUpdate, mark_first_frames);
    }
}

fn remember_failure(event: On<VideoFailed>, mut commands: Commands) {
    if let Ok(mut entity) = commands.get_entity(event.entity) {
        entity.try_insert(Failed(event.reason.clone()));
    }
}

/// A player's output is there before its first frame is; it changes when a frame arrives.
fn mark_first_frames(
    mut commands: Commands,
    outputs: Query<(Entity, Ref<VideoOutput>), Without<FirstFrame>>,
) {
    for (entity, output) in &outputs {
        if output.is_changed() && !output.is_added() {
            commands.entity(entity).try_insert(FirstFrame);
        }
    }
}

fn create(In(handle): In<Handle<Video>>, mut commands: Commands) -> Entity {
    commands
        .spawn((ProcessingVideo, VideoPlayer::new(handle)))
        .id()
}

fn create_with_mode(
    In((handle, mode)): In<(Handle<Video>, PlaybackMode)>,
    mut commands: Commands,
) -> Entity {
    commands
        .spawn((ProcessingVideo, VideoPlayer::new(handle).with_mode(mode)))
        .id()
}

fn create_image(In(entity): In<Entity>, world: &mut World) -> Result<Entity> {
    if let Some(linked) = world.get::<image::LinkedImage>(entity) {
        return Ok(linked.0);
    }

    let output = world
        .get::<VideoOutput>(entity)
        .ok_or(ProcessingError::VideoNotLoaded)?;
    let handle = output.image.clone();

    let child = world
        .run_system_once_with(image::from_handle, handle)
        .unwrap()?;
    world.entity_mut(entity).insert(image::LinkedImage(child));
    world.entity_mut(entity).add_child(child);
    Ok(child)
}

/// Whether a video has a frame to show; an error if it never will.
fn is_loaded(In(entity): In<Entity>, world: &mut World) -> Result<bool> {
    let player = world
        .get::<VideoPlayer>(entity)
        .ok_or(ProcessingError::InvalidEntity)?;
    if let Some(Failed(reason)) = world.get::<Failed>(entity) {
        return Err(ProcessingError::VideoLoadError(reason.clone()));
    }
    let state = world.resource::<AssetServer>().load_state(&player.video);
    if let bevy::asset::LoadState::Failed(error) = state {
        return Err(ProcessingError::VideoLoadError(error.to_string()));
    }
    Ok(world.get::<FirstFrame>(entity).is_some())
}

fn resolution(In(entity): In<Entity>, outputs: Query<&VideoOutput>) -> Result<(u32, u32)> {
    let output = outputs
        .get(entity)
        .map_err(|_| ProcessingError::VideoNotLoaded)?;
    Ok((output.size.x, output.size.y))
}

fn position(In(entity): In<Entity>, outputs: Query<&VideoOutput>) -> Result<f64> {
    let output = outputs
        .get(entity)
        .map_err(|_| ProcessingError::VideoNotLoaded)?;
    Ok(output.position_seconds)
}

fn seek(
    In((entity, seconds)): In<(Entity, f64)>,
    mut commands: Commands,
    videos: Query<(), With<ProcessingVideo>>,
) -> Result<()> {
    if !videos.contains(entity) {
        return Err(ProcessingError::InvalidEntity);
    }
    commands.entity(entity).insert(SeekTo(seconds));
    Ok(())
}

fn set_paused(
    In((entity, paused)): In<(Entity, bool)>,
    mut players: Query<&mut VideoPlayer>,
) -> Result<()> {
    let mut player = players
        .get_mut(entity)
        .map_err(|_| ProcessingError::VideoNotLoaded)?;
    player.paused = paused;
    Ok(())
}

fn set_speed(
    In((entity, speed)): In<(Entity, f32)>,
    mut players: Query<&mut VideoPlayer>,
) -> Result<()> {
    let mut player = players
        .get_mut(entity)
        .map_err(|_| ProcessingError::VideoNotLoaded)?;
    player.speed = speed;
    Ok(())
}

fn set_mode(
    In((entity, mode)): In<(Entity, PlaybackMode)>,
    mut players: Query<&mut VideoPlayer>,
) -> Result<()> {
    let mut player = players
        .get_mut(entity)
        .map_err(|_| ProcessingError::VideoNotLoaded)?;
    player.mode = mode;
    Ok(())
}

/// The image a video is drawn as, no longer its child, so draws of it can finish.
fn release_image(In(entity): In<Entity>, world: &mut World) -> Result<Option<Entity>> {
    if world.get::<ProcessingVideo>(entity).is_none() {
        return Err(ProcessingError::InvalidEntity);
    }
    let image = world
        .get::<image::LinkedImage>(entity)
        .map(|linked| linked.0);
    if let Some(image) = image {
        world.entity_mut(image).remove::<ChildOf>();
    }
    // the player's removal cleans up on the entity, which has to still be there for it
    world.entity_mut(entity).remove::<VideoPlayer>();
    world.flush();
    world.despawn(entity);
    Ok(image)
}

pub fn video_load(path: &str) -> Result<Handle<Video>> {
    load_ffmpeg().map_err(|error| ProcessingError::VideoLoadError(error.to_string()))?;
    app_mut(|app| {
        let config = app.world().resource::<processing_core::config::Config>();
        let asset_path: AssetPath =
            match config.get(processing_core::config::ConfigKey::AssetRootPath) {
                Some(_) => AssetPath::from_path_buf(path.into())
                    .with_source(AssetSourceId::from("assets_directory")),
                None => AssetPath::from_path_buf(path.into()),
            };
        let asset_server = app.world().resource::<AssetServer>();
        Ok(asset_server.load(asset_path))
    })
}

pub fn video_create(handle: Handle<Video>) -> Result<Entity> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(create, handle)
            .unwrap())
    })
}

pub fn video_create_with_mode(handle: Handle<Video>, mode: PlaybackMode) -> Result<Entity> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(create_with_mode, (handle, mode))
            .unwrap())
    })
}

pub fn video_is_loaded(entity: Entity) -> Result<bool> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(is_loaded, entity)
            .unwrap()
    })
}

pub fn video_image(entity: Entity) -> Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(create_image, entity)
            .unwrap()
    })
}

pub fn video_resolution(entity: Entity) -> Result<(u32, u32)> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(resolution, entity)
            .unwrap()
    })
}

pub fn video_position(entity: Entity) -> Result<f64> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(position, entity)
            .unwrap()
    })
}

pub fn video_seek(entity: Entity, seconds: f64) -> Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(seek, (entity, seconds))
            .unwrap()
    })
}

pub fn video_set_paused(entity: Entity, paused: bool) -> Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(set_paused, (entity, paused))
            .unwrap()
    })
}

pub fn video_set_speed(entity: Entity, speed: f32) -> Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(set_speed, (entity, speed))
            .unwrap()
    })
}

pub fn video_set_mode(entity: Entity, mode: PlaybackMode) -> Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(set_mode, (entity, mode))
            .unwrap()
    })
}

pub fn video_destroy(entity: Entity) -> Result<()> {
    let image = app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(release_image, entity)
            .unwrap()
    })?;
    match image {
        Some(image) => image_destroy(image),
        None => Ok(()),
    }
}

/// How frames are encoded and timed.
#[derive(Debug, Clone)]
pub struct RecordSettings {
    pub fps: f64,
    pub codec: RecorderCodec,
    /// Encode on the GPU (`true`) or the CPU (`false`); `None` takes the first encoder that opens.
    pub hardware: Option<bool>,
    /// Quality from 0 (best) to 51 (worst), for software encoders.
    pub crf: Option<u8>,
    /// Bits per second, for hardware encoders.
    pub bitrate: Option<u64>,
    /// Time frames by the wall clock, dropping the ones that come too fast, instead of one per `1 / fps`.
    pub realtime: bool,
}

impl Default for RecordSettings {
    fn default() -> Self {
        Self {
            fps: 60.0,
            codec: RecorderCodec::default(),
            hardware: None,
            crf: None,
            bitrate: None,
            realtime: false,
        }
    }
}

/// A video file being written.
#[derive(Component)]
#[component(on_remove = release_clock)]
pub struct Recorder {
    path: String,
    settings: RecordSettings,
    /// opened by the first frame, which gives the file its size
    file: Option<VideoRecorder>,
    started: Option<Instant>,
    /// the clock frame this began stepping the sketch clock from, while it does
    stepping: Option<u64>,
    /// frames taken from the graphics it records
    captured: u64,
}

/// On a graphics: the recorder that takes each of its frames.
#[derive(Component)]
#[component(on_remove = close_recorder)]
struct Recording {
    recorder: Entity,
    /// the graphics's change count when its last frame was taken
    seen: u64,
}

/// A recorder that stepped the sketch clock hands it back to the wall clock.
fn release_clock(mut world: DeferredWorld, context: HookContext) {
    let stepping = world
        .get::<Recorder>(context.entity)
        .is_some_and(|recorder| recorder.stepping.is_some());
    if stepping {
        world.commands().queue(|world: &mut World| {
            let _ = world.run_system_cached(processing_render::time::unlock_clock);
        });
    }
}

/// A graphics that goes away while recording finishes its file.
fn close_recorder(mut world: DeferredWorld, context: HookContext) {
    if let Some(recorder) = world.get::<Recording>(context.entity).map(|r| r.recorder) {
        world.commands().entity(recorder).try_despawn();
    }
}

fn record_error(error: VideoRecordError) -> ProcessingError {
    ProcessingError::VideoRecordError(error.to_string())
}

/// Opens a recorder; the file is created by its first frame.
pub fn recorder_create(path: &str, settings: RecordSettings) -> Result<Entity> {
    let mut check = VideoRecorderConfig::new(2, 2, settings.fps);
    check.crf = settings.crf;
    check.validate().map_err(record_error)?;
    check_container(std::path::Path::new(path), settings.codec).map_err(record_error)?;
    app_mut(|app| {
        Ok(app
            .world_mut()
            .spawn(Recorder {
                path: path.to_string(),
                settings,
                file: None,
                started: None,
                stepping: None,
                captured: 0,
            })
            .id())
    })
}

/// The pixels of a graphics or an image as 8-bit sRGB.
fn frame_pixels(source: Entity) -> Result<(Vec<u8>, RecorderPixelFormat, u32, u32)> {
    let srgb = |pixels: Vec<bevy::color::LinearRgba>| {
        pixels
            .iter()
            .flat_map(|pixel| Srgba::from(*pixel).to_u8_array())
            .collect()
    };
    match graphics_readback_raw(source) {
        Ok(raw) => Ok(match raw.format {
            TextureFormat::Rgba8UnormSrgb => {
                (raw.bytes, RecorderPixelFormat::Rgba8, raw.width, raw.height)
            }
            TextureFormat::Bgra8UnormSrgb => {
                (raw.bytes, RecorderPixelFormat::Bgra8, raw.width, raw.height)
            }
            _ => (
                srgb(graphics_readback(source)?),
                RecorderPixelFormat::Rgba8,
                raw.width,
                raw.height,
            ),
        }),
        Err(ProcessingError::GraphicsNotFound) => {
            let (width, height) = image_size(source)?;
            let pixels: Vec<u8> = srgb(image_readback(source)?);
            if pixels.is_empty() {
                return Err(ProcessingError::VideoRecordError(
                    "the image has not loaded yet".to_string(),
                ));
            }
            Ok((pixels, RecorderPixelFormat::Rgba8, width, height))
        }
        Err(error) => Err(error),
    }
}

/// Adds the current pixels of a graphics or an image as the recorder's next frame.
pub fn recorder_add_frame(recorder: Entity, source: Entity) -> Result<()> {
    app_mut(|app| {
        app.world()
            .get::<Recorder>(recorder)
            .map(|_| ())
            .ok_or(ProcessingError::InvalidEntity)
    })?;
    let (pixels, format, width, height) = frame_pixels(source)?;
    app_mut(|app| {
        let mut entity = app
            .world_mut()
            .get_entity_mut(recorder)
            .map_err(|_| ProcessingError::InvalidEntity)?;
        let mut state = entity
            .get_mut::<Recorder>()
            .ok_or(ProcessingError::InvalidEntity)?;
        let state = &mut *state;
        let file = match &mut state.file {
            Some(file) => {
                if (file.width(), file.height()) != (width, height) {
                    return Err(ProcessingError::VideoRecordError(format!(
                        "the frame is {width}x{height} but the recording is {}x{}; a recording keeps the size of its first frame",
                        file.width(),
                        file.height()
                    )));
                }
                if file.pixel_format() != format {
                    return Err(ProcessingError::VideoRecordError(
                        "the frame's pixel format differs from the recording's".to_string(),
                    ));
                }
                file
            }
            None => {
                let settings = &state.settings;
                let mut config = VideoRecorderConfig::new(width, height, settings.fps)
                    .with_pixel_format(format)
                    .with_codec(settings.codec);
                config.hardware = settings.hardware;
                config.crf = settings.crf;
                config.bitrate = settings.bitrate;
                let file = VideoRecorder::new(&state.path, config).map_err(record_error)?;
                state.started = Some(Instant::now());
                state.file.insert(file)
            }
        };
        let slot = match (state.settings.realtime, state.started) {
            (true, Some(started)) => {
                let slot = (started.elapsed().as_secs_f64() * state.settings.fps).round() as u64;
                if slot < file.next_slot() {
                    return Ok(());
                }
                slot
            }
            _ => file.next_slot(),
        };
        file.record_frame_at(slot, pixels).map_err(record_error)
    })
}

/// The ffmpeg encoder a recorder opened, once it has a frame.
pub fn recorder_encoder(recorder: Entity) -> Result<Option<&'static str>> {
    app_mut(|app| {
        let state = app
            .world()
            .get::<Recorder>(recorder)
            .ok_or(ProcessingError::InvalidEntity)?;
        Ok(state.file.as_ref().map(|file| file.encoder()))
    })
}

/// Finishes the file and returns the number of frames in it.
pub fn recorder_close(recorder: Entity) -> Result<u64> {
    let mut state = app_mut(|app| {
        let state = app
            .world_mut()
            .get_entity_mut(recorder)
            .map_err(|_| ProcessingError::InvalidEntity)?
            .take::<Recorder>()
            .ok_or(ProcessingError::InvalidEntity)?;
        let world = app.world_mut();
        world.despawn(recorder);
        let recorded: Vec<Entity> = world
            .query::<(Entity, &Recording)>()
            .iter(world)
            .filter(|(_, recording)| recording.recorder == recorder)
            .map(|(graphics, _)| graphics)
            .collect();
        for graphics in recorded {
            world.entity_mut(graphics).remove::<Recording>();
        }
        Ok(state)
    })?;
    match state.file.take() {
        Some(file) => file.finish().map_err(record_error),
        None => Err(record_error(VideoRecordError::NoFrames)),
    }
}

/// Records every frame of `graphics` until [`record_end`]; sketch time steps by `1 / fps` per frame unless the settings are real time.
pub fn record_begin(graphics: Entity, path: &str, settings: RecordSettings) -> Result<Entity> {
    let recording = app_mut(|app| {
        let entity = app
            .world()
            .get_entity(graphics)
            .map_err(|_| ProcessingError::GraphicsNotFound)?;
        Ok(entity.contains::<Recording>())
    })?;
    if recording {
        return Err(ProcessingError::VideoRecordError(
            "already recording; end the recording first".to_string(),
        ));
    }
    let (realtime, fps) = (settings.realtime, settings.fps);
    let recorder = recorder_create(path, settings)?;
    let stepping = match realtime {
        true => None,
        false => match clock_lock(Duration::from_secs_f64(1.0 / fps))? {
            ClockLock::Held(frame) => Some(frame),
            ClockLock::Driven => None,
            ClockLock::Busy(step) => {
                let _ = recorder_close(recorder);
                return Err(ProcessingError::VideoRecordError(format!(
                    "another recording steps sketch time at {} fps; record at that rate or in real time",
                    (1000.0 / step.as_secs_f64()).round() / 1000.0
                )));
            }
        },
    };
    let seen = graphics_changes(graphics)?;
    app_mut(|app| {
        let world = app.world_mut();
        if let Some(mut state) = world.get_mut::<Recorder>(recorder) {
            state.stepping = stepping;
        }
        world
            .entity_mut(graphics)
            .insert(Recording { recorder, seen });
        Ok(recorder)
    })
}

/// The recorder taking the frames of `graphics`, if it is being recorded.
pub fn record_active(graphics: Entity) -> Result<Option<Entity>> {
    app_mut(|app| Ok(app.world().get::<Recording>(graphics).map(|r| r.recorder)))
}

/// Adds the frame `graphics` just finished to its recording, if it has one.
pub fn record_capture(graphics: Entity) -> Result<()> {
    let Some(recorder) = record_active(graphics)? else {
        return Ok(());
    };
    if let Err(error) = recorder_add_frame(recorder, graphics) {
        let _ = finish_recording(graphics);
        return Err(error);
    }
    let seen = graphics_changes(graphics)?;
    let step_to = app_mut(|app| {
        let world = app.world_mut();
        if let Some(mut recording) = world.get_mut::<Recording>(graphics) {
            recording.seen = seen;
        }
        let Some(mut state) = world.get_mut::<Recorder>(recorder) else {
            return Ok(None);
        };
        state.captured += 1;
        Ok(state.stepping.map(|from| from + state.captured))
    })?;
    if let Some(frame) = step_to {
        clock_step(frame)?;
    }
    Ok(())
}

/// Finishes the recording of `graphics` and returns the number of frames in the file. What the
/// graphics has drawn since its last frame is the recording's last frame.
pub fn record_end(graphics: Entity) -> Result<u64> {
    let seen = app_mut(|app| Ok(app.world().get::<Recording>(graphics).map(|r| r.seen)))?
        .ok_or_else(|| ProcessingError::VideoRecordError("not recording".to_string()))?;
    if graphics_changes(graphics)? != seen {
        record_capture(graphics)?;
    }
    finish_recording(graphics)
}

fn finish_recording(graphics: Entity) -> Result<u64> {
    let recorder = record_active(graphics)?
        .ok_or_else(|| ProcessingError::VideoRecordError("not recording".to_string()))?;
    let frames = recorder_close(recorder);
    app_mut(|app| {
        if let Ok(mut entity) = app.world_mut().get_entity_mut(graphics) {
            entity.remove::<Recording>();
        }
        Ok(())
    })?;
    frames
}
