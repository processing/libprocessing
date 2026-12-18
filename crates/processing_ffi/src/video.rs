use std::ffi::c_char;

use bevy::prelude::Entity;
use processing_video::{
    PlaybackMode, RecordSettings, RecorderCodec, record_active, record_begin, record_end,
    recorder_add_frame, recorder_close, recorder_create, video_create, video_destroy, video_image,
    video_is_loaded, video_load, video_position, video_resolution, video_seek, video_set_mode,
    video_set_paused, video_set_speed,
};

use crate::{cstr_to_str, error};
use processing::prelude::error::ProcessingError;

pub const PROCESSING_VIDEO_CODEC_H264: u8 = 0;
pub const PROCESSING_VIDEO_CODEC_HEVC: u8 = 1;
pub const PROCESSING_VIDEO_CODEC_VP9: u8 = 2;
pub const PROCESSING_VIDEO_CODEC_AV1: u8 = 3;

/// The first encoder that opens, software before hardware.
pub const PROCESSING_VIDEO_ENCODER_ANY: u8 = 0;
pub const PROCESSING_VIDEO_ENCODER_SOFTWARE: u8 = 1;
pub const PROCESSING_VIDEO_ENCODER_HARDWARE: u8 = 2;

/// How a recording is encoded and timed.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct RecordOptions {
    pub fps: f64,
    /// A `PROCESSING_VIDEO_CODEC_*` value.
    pub codec: u8,
    /// A `PROCESSING_VIDEO_ENCODER_*` value.
    pub encoder: u8,
    /// Quality from 0 (best) to 51 (worst) for software encoders; negative for the default.
    pub crf: i32,
    /// Bits per second for hardware encoders; 0 for the default.
    pub bitrate: u64,
    /// Time frames by the wall clock instead of one per `1 / fps`.
    pub realtime: bool,
}

fn settings(options: RecordOptions) -> Result<RecordSettings, ProcessingError> {
    let codec = match options.codec {
        PROCESSING_VIDEO_CODEC_H264 => RecorderCodec::H264,
        PROCESSING_VIDEO_CODEC_HEVC => RecorderCodec::Hevc,
        PROCESSING_VIDEO_CODEC_VP9 => RecorderCodec::Vp9,
        PROCESSING_VIDEO_CODEC_AV1 => RecorderCodec::Av1,
        other => {
            return Err(ProcessingError::InvalidArgument(format!(
                "unknown video codec {other}"
            )));
        }
    };
    let hardware = match options.encoder {
        PROCESSING_VIDEO_ENCODER_ANY => None,
        PROCESSING_VIDEO_ENCODER_SOFTWARE => Some(false),
        PROCESSING_VIDEO_ENCODER_HARDWARE => Some(true),
        other => {
            return Err(ProcessingError::InvalidArgument(format!(
                "unknown video encoder kind {other}"
            )));
        }
    };
    let crf = match options.crf {
        crf if crf < 0 => None,
        crf => Some(u8::try_from(crf).map_err(|_| {
            ProcessingError::InvalidArgument(format!("crf must be 0 to 51, got {crf}"))
        })?),
    };
    Ok(RecordSettings {
        fps: options.fps,
        codec,
        hardware,
        crf,
        bitrate: (options.bitrate != 0).then_some(options.bitrate),
        realtime: options.realtime,
    })
}

/// Opens a video for playback and returns its id, or 0 on error. It loads in the background.
///
/// SAFETY:
/// - Init has been called.
/// - path is a valid NUL-terminated C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_video_create(path: *const c_char) -> u64 {
    error::clear_error();
    error::check(|| {
        let path = unsafe { cstr_to_str(path) }?;
        let handle = video_load(path)?;
        Ok(video_create(handle)?.to_bits())
    })
    .unwrap_or(0)
}

/// Whether the video has a frame to draw.
#[unsafe(no_mangle)]
pub extern "C" fn processing_video_is_loaded(video_id: u64) -> bool {
    error::clear_error();
    error::check(|| video_is_loaded(Entity::from_bits(video_id))).unwrap_or(false)
}

/// The image that shows the video's current frame, or 0 until it has loaded.
#[unsafe(no_mangle)]
pub extern "C" fn processing_video_image(video_id: u64) -> u64 {
    error::clear_error();
    error::check(|| Ok(video_image(Entity::from_bits(video_id))?.to_bits())).unwrap_or(0)
}

/// The frame width in pixels, or 0 until the video has loaded.
#[unsafe(no_mangle)]
pub extern "C" fn processing_video_width(video_id: u64) -> u32 {
    error::clear_error();
    error::check(|| Ok(video_resolution(Entity::from_bits(video_id))?.0)).unwrap_or(0)
}

/// The frame height in pixels, or 0 until the video has loaded.
#[unsafe(no_mangle)]
pub extern "C" fn processing_video_height(video_id: u64) -> u32 {
    error::clear_error();
    error::check(|| Ok(video_resolution(Entity::from_bits(video_id))?.1)).unwrap_or(0)
}

/// The playback position in seconds.
#[unsafe(no_mangle)]
pub extern "C" fn processing_video_position(video_id: u64) -> f64 {
    error::clear_error();
    error::check(|| video_position(Entity::from_bits(video_id))).unwrap_or(0.0)
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_video_seek(video_id: u64, seconds: f64) {
    error::clear_error();
    error::check(|| video_seek(Entity::from_bits(video_id), seconds));
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_video_set_paused(video_id: u64, paused: bool) {
    error::clear_error();
    error::check(|| video_set_paused(Entity::from_bits(video_id), paused));
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_video_set_speed(video_id: u64, speed: f32) {
    error::clear_error();
    error::check(|| video_set_speed(Entity::from_bits(video_id), speed));
}

/// Whether the video starts over when it ends.
#[unsafe(no_mangle)]
pub extern "C" fn processing_video_set_loop(video_id: u64, looping: bool) {
    error::clear_error();
    let mode = match looping {
        true => PlaybackMode::Loop,
        false => PlaybackMode::Once,
    };
    error::check(|| video_set_mode(Entity::from_bits(video_id), mode));
}

#[unsafe(no_mangle)]
pub extern "C" fn processing_video_destroy(video_id: u64) {
    error::clear_error();
    error::check(|| video_destroy(Entity::from_bits(video_id)));
}

/// Opens a recorder and returns its id, or 0 on error. Its first frame creates the file.
///
/// SAFETY:
/// - Init has been called.
/// - path is a valid NUL-terminated C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_recorder_create(
    path: *const c_char,
    options: RecordOptions,
) -> u64 {
    error::clear_error();
    error::check(|| {
        let path = unsafe { cstr_to_str(path) }?;
        Ok(recorder_create(path, settings(options)?)?.to_bits())
    })
    .unwrap_or(0)
}

/// Adds the current pixels of a graphics or an image as the recorder's next frame.
#[unsafe(no_mangle)]
pub extern "C" fn processing_recorder_add_frame(recorder_id: u64, source_id: u64) {
    error::clear_error();
    error::check(|| {
        recorder_add_frame(Entity::from_bits(recorder_id), Entity::from_bits(source_id))
    });
}

/// Finishes the file and returns the number of frames in it, or 0 on error.
#[unsafe(no_mangle)]
pub extern "C" fn processing_recorder_close(recorder_id: u64) -> u64 {
    error::clear_error();
    error::check(|| recorder_close(Entity::from_bits(recorder_id))).unwrap_or(0)
}

/// Records each frame a graphics finishes with `processing_end_draw` until
/// `processing_record_end`. Returns the recorder's id, or 0 on error.
///
/// SAFETY:
/// - Init has been called.
/// - path is a valid NUL-terminated C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processing_record_begin(
    graphics_id: u64,
    path: *const c_char,
    options: RecordOptions,
) -> u64 {
    error::clear_error();
    error::check(|| {
        let path = unsafe { cstr_to_str(path) }?;
        let graphics = Entity::from_bits(graphics_id);
        Ok(record_begin(graphics, path, settings(options)?)?.to_bits())
    })
    .unwrap_or(0)
}

/// Whether a graphics is being recorded.
#[unsafe(no_mangle)]
pub extern "C" fn processing_record_active(graphics_id: u64) -> bool {
    error::clear_error();
    error::check(|| Ok(record_active(Entity::from_bits(graphics_id))?.is_some())).unwrap_or(false)
}

/// Finishes the recording of a graphics and returns the number of frames in the file, or 0 on error.
#[unsafe(no_mangle)]
pub extern "C" fn processing_record_end(graphics_id: u64) -> u64 {
    error::clear_error();
    error::check(|| record_end(Entity::from_bits(graphics_id))).unwrap_or(0)
}
