use napi::bindgen_prelude::*;
use napi_derive::napi;
use processing_video::{
    PlaybackMode, RecordSettings, RecorderCodec, record_active, record_begin, record_end,
    recorder_add_frame, recorder_close, recorder_create, video_create, video_destroy, video_image,
    video_is_loaded, video_load, video_position, video_resolution, video_seek, video_set_mode,
    video_set_paused, video_set_speed,
};

use crate::{check, ent, id};

#[napi]
pub const PROCESSING_VIDEO_CODEC_H264: u32 = 0;
#[napi]
pub const PROCESSING_VIDEO_CODEC_HEVC: u32 = 1;
#[napi]
pub const PROCESSING_VIDEO_CODEC_VP9: u32 = 2;
#[napi]
pub const PROCESSING_VIDEO_CODEC_AV1: u32 = 3;

/// How a recording is encoded and timed; what is left out takes its default.
#[napi(object)]
pub struct RecordOptions {
    pub fps: Option<f64>,
    /// A `PROCESSING_VIDEO_CODEC_*` value.
    pub codec: Option<u32>,
    /// Encode on the GPU (`true`) or the CPU (`false`); left out, the first encoder that opens.
    pub hardware: Option<bool>,
    /// Quality from 0 (best) to 51 (worst), for software encoders.
    pub crf: Option<u32>,
    /// Bits per second, for hardware encoders.
    pub bitrate: Option<BigInt>,
    /// Time frames by the wall clock instead of one per `1 / fps`.
    pub realtime: Option<bool>,
}

fn settings(options: Option<RecordOptions>) -> Result<RecordSettings> {
    let mut settings = RecordSettings::default();
    let Some(options) = options else {
        return Ok(settings);
    };
    if let Some(fps) = options.fps {
        settings.fps = fps;
    }
    settings.codec = match options.codec {
        None | Some(PROCESSING_VIDEO_CODEC_H264) => RecorderCodec::H264,
        Some(PROCESSING_VIDEO_CODEC_HEVC) => RecorderCodec::Hevc,
        Some(PROCESSING_VIDEO_CODEC_VP9) => RecorderCodec::Vp9,
        Some(PROCESSING_VIDEO_CODEC_AV1) => RecorderCodec::Av1,
        Some(other) => return Err(Error::from_reason(format!("unknown video codec {other}"))),
    };
    settings.hardware = options.hardware;
    settings.crf = match options.crf {
        Some(crf) => Some(
            u8::try_from(crf)
                .map_err(|_| Error::from_reason(format!("crf must be 0 to 51, got {crf}")))?,
        ),
        None => None,
    };
    settings.bitrate = match options.bitrate {
        Some(bitrate) => {
            let (negative, value, exact) = bitrate.get_u64();
            if negative || !exact {
                return Err(Error::from_reason(
                    "bitrate must be a whole number of bits per second",
                ));
            }
            Some(value)
        }
        None => None,
    };
    settings.realtime = options.realtime.unwrap_or(false);
    Ok(settings)
}

/// Opens a video for playback. It loads in the background.
#[napi(js_name = "videoCreate")]
pub fn js_video_create(path: String) -> Result<BigInt> {
    let handle = check(video_load(&path))?;
    check(video_create(handle)).map(id)
}

/// Whether the video has a frame to draw.
#[napi(js_name = "videoIsLoaded")]
pub fn js_video_is_loaded(video_id: BigInt) -> Result<bool> {
    check(video_is_loaded(ent(video_id)))
}

/// The image that shows the video's current frame.
#[napi(js_name = "videoImage")]
pub fn js_video_image(video_id: BigInt) -> Result<BigInt> {
    check(video_image(ent(video_id))).map(id)
}

/// The frame size in pixels, as `[width, height]`.
#[napi(js_name = "videoSize")]
pub fn js_video_size(video_id: BigInt) -> Result<Vec<u32>> {
    let (width, height) = check(video_resolution(ent(video_id)))?;
    Ok(vec![width, height])
}

/// The playback position in seconds.
#[napi(js_name = "videoPosition")]
pub fn js_video_position(video_id: BigInt) -> Result<f64> {
    check(video_position(ent(video_id)))
}

#[napi(js_name = "videoSeek")]
pub fn js_video_seek(video_id: BigInt, seconds: f64) -> Result<()> {
    check(video_seek(ent(video_id), seconds))
}

#[napi(js_name = "videoSetPaused")]
pub fn js_video_set_paused(video_id: BigInt, paused: bool) -> Result<()> {
    check(video_set_paused(ent(video_id), paused))
}

#[napi(js_name = "videoSetSpeed")]
pub fn js_video_set_speed(video_id: BigInt, speed: f64) -> Result<()> {
    check(video_set_speed(ent(video_id), speed as f32))
}

/// Whether the video starts over when it ends.
#[napi(js_name = "videoSetLoop")]
pub fn js_video_set_loop(video_id: BigInt, looping: bool) -> Result<()> {
    let mode = match looping {
        true => PlaybackMode::Loop,
        false => PlaybackMode::Once,
    };
    check(video_set_mode(ent(video_id), mode))
}

#[napi(js_name = "videoDestroy")]
pub fn js_video_destroy(video_id: BigInt) -> Result<()> {
    check(video_destroy(ent(video_id)))
}

/// Opens a recorder. Its first frame creates the file.
#[napi(js_name = "recorderCreate")]
pub fn js_recorder_create(path: String, options: Option<RecordOptions>) -> Result<BigInt> {
    check(recorder_create(&path, settings(options)?)).map(id)
}

/// Adds the current pixels of a graphics or an image as the recorder's next frame.
#[napi(js_name = "recorderAddFrame")]
pub fn js_recorder_add_frame(recorder_id: BigInt, source_id: BigInt) -> Result<()> {
    check(recorder_add_frame(ent(recorder_id), ent(source_id)))
}

/// Finishes the file and returns the number of frames in it.
#[napi(js_name = "recorderClose")]
pub fn js_recorder_close(recorder_id: BigInt) -> Result<BigInt> {
    check(recorder_close(ent(recorder_id))).map(BigInt::from)
}

/// Records each frame a graphics finishes with `endDraw` until `recordEnd`.
#[napi(js_name = "recordBegin")]
pub fn js_record_begin(
    graphics_id: BigInt,
    path: String,
    options: Option<RecordOptions>,
) -> Result<BigInt> {
    check(record_begin(ent(graphics_id), &path, settings(options)?)).map(id)
}

/// Whether a graphics is being recorded.
#[napi(js_name = "recordActive")]
pub fn js_record_active(graphics_id: BigInt) -> Result<bool> {
    Ok(check(record_active(ent(graphics_id)))?.is_some())
}

/// Finishes the recording of a graphics and returns the number of frames in the file.
#[napi(js_name = "recordEnd")]
pub fn js_record_end(graphics_id: BigInt) -> Result<BigInt> {
    check(record_end(ent(graphics_id))).map(BigInt::from)
}
