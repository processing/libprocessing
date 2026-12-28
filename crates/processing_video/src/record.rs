use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Once;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;

use bevy::log::info;
use video_rs::ffmpeg;
use video_rs::ffmpeg::ffi;
use video_rs::ffmpeg::format::Pixel;
use video_rs::ffmpeg::util::mathematics::rescale::TIME_BASE;

/// Frames waiting for the encoder; a full queue blocks the sender, so memory stays flat.
const QUEUE_DEPTH: usize = 3;

/// Surfaces a hardware-frame encoder keeps in flight.
const HARDWARE_POOL: i32 = 20;

/// Pixel layout of the frames passed to [`VideoRecorder::record_frame`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecorderPixelFormat {
    /// `[r, g, b, a]`; alpha is discarded
    Rgba8,
    /// `[b, g, r, a]`; alpha is discarded
    Bgra8,
    /// `[r, g, b]`
    Rgb8,
}

impl RecorderPixelFormat {
    pub fn bytes_per_pixel(self) -> usize {
        match self {
            RecorderPixelFormat::Rgba8 | RecorderPixelFormat::Bgra8 => 4,
            RecorderPixelFormat::Rgb8 => 3,
        }
    }

    fn av_pixel(self) -> Pixel {
        match self {
            RecorderPixelFormat::Rgba8 => Pixel::RGBA,
            RecorderPixelFormat::Bgra8 => Pixel::BGRA,
            RecorderPixelFormat::Rgb8 => Pixel::RGB24,
        }
    }
}

/// The compression format of the output stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecorderCodec {
    #[default]
    H264,
    Hevc,
    /// Royalty-free, with a software encoder in every build.
    Vp9,
    /// Royalty-free.
    Av1,
}

impl RecorderCodec {
    fn label(self) -> &'static str {
        match self {
            RecorderCodec::H264 => "H.264",
            RecorderCodec::Hevc => "HEVC",
            RecorderCodec::Vp9 => "VP9",
            RecorderCodec::Av1 => "AV1",
        }
    }

    fn id(self) -> ffi::AVCodecID {
        match self {
            RecorderCodec::H264 => ffi::AVCodecID::AV_CODEC_ID_H264,
            RecorderCodec::Hevc => ffi::AVCodecID::AV_CODEC_ID_HEVC,
            RecorderCodec::Vp9 => ffi::AVCodecID::AV_CODEC_ID_VP9,
            RecorderCodec::Av1 => ffi::AVCodecID::AV_CODEC_ID_AV1,
        }
    }

    fn software(self) -> &'static [&'static str] {
        match self {
            RecorderCodec::H264 if cfg!(target_os = "windows") => &["libx264", "h264_mf"],
            RecorderCodec::H264 => &["libx264"],
            RecorderCodec::Hevc => &["libx265"],
            RecorderCodec::Vp9 => &["libvpx-vp9"],
            RecorderCodec::Av1 => &["libsvtav1", "libaom-av1"],
        }
    }

    fn hardware(self) -> &'static [&'static str] {
        let (macos, windows) = (cfg!(target_os = "macos"), cfg!(target_os = "windows"));
        match self {
            RecorderCodec::H264 if macos => &["h264_videotoolbox"],
            RecorderCodec::H264 if windows => &["h264_nvenc", "h264_qsv", "h264_amf"],
            RecorderCodec::H264 => &["h264_nvenc", "h264_vaapi", "h264_qsv", "h264_v4l2m2m"],
            RecorderCodec::Hevc if macos => &["hevc_videotoolbox"],
            RecorderCodec::Hevc if windows => &["hevc_nvenc", "hevc_qsv", "hevc_amf"],
            RecorderCodec::Hevc => &["hevc_nvenc", "hevc_vaapi", "hevc_qsv", "hevc_v4l2m2m"],
            RecorderCodec::Vp9 if macos || windows => &["vp9_qsv"],
            RecorderCodec::Vp9 => &["vp9_vaapi", "vp9_qsv"],
            RecorderCodec::Av1 if macos => &[],
            RecorderCodec::Av1 if windows => &["av1_nvenc", "av1_qsv", "av1_amf"],
            RecorderCodec::Av1 => &["av1_nvenc", "av1_vaapi", "av1_qsv"],
        }
    }
}

/// How an encoder is rated when no bitrate is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rating {
    /// a constant quality factor, with this default
    Quality(u8),
    Bitrate,
}

fn rating(encoder: &str) -> Rating {
    match encoder {
        "libx264" => Rating::Quality(23),
        "libx265" => Rating::Quality(28),
        "libvpx-vp9" => Rating::Quality(31),
        "libsvtav1" | "libaom-av1" => Rating::Quality(32),
        _ => Rating::Bitrate,
    }
}

#[derive(Debug, Clone)]
pub struct VideoRecorderConfig {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub pixel_format: RecorderPixelFormat,
    pub codec: RecorderCodec,
    /// Encode on the GPU (`true`) or the CPU (`false`); `None` takes the first encoder that opens.
    pub hardware: Option<bool>,
    /// Trade compression for encode speed. Software encoders only.
    pub low_latency: bool,
    /// Keyframe interval in frames; `None` is the encoder's default.
    pub keyframe_interval: Option<u64>,
    /// Quality from 0 (best) to 51 (worst), for encoders rated by quality; `None` is each one's default.
    pub crf: Option<u8>,
    /// Speed preset from `ultrafast` to `veryslow`; `None` is `medium`. x264 and x265 only.
    pub preset: Option<String>,
    /// Bits per second, for encoders rated by bitrate; `None` is about 0.1 bits per pixel per frame.
    pub bitrate: Option<u64>,
    /// Most consecutive B frames; `None` is the encoder's default, 0 turns them off.
    pub bframes: Option<u32>,
}

impl VideoRecorderConfig {
    pub fn new(width: u32, height: u32, fps: f64) -> Self {
        Self {
            width,
            height,
            fps,
            pixel_format: RecorderPixelFormat::Rgba8,
            codec: RecorderCodec::default(),
            hardware: None,
            low_latency: false,
            keyframe_interval: None,
            crf: None,
            preset: None,
            bitrate: None,
            bframes: None,
        }
    }

    pub fn with_pixel_format(mut self, format: RecorderPixelFormat) -> Self {
        self.pixel_format = format;
        self
    }

    pub fn with_codec(mut self, codec: RecorderCodec) -> Self {
        self.codec = codec;
        self
    }

    pub fn with_hardware(mut self, hardware: bool) -> Self {
        self.hardware = Some(hardware);
        self
    }

    pub fn with_low_latency(mut self, low_latency: bool) -> Self {
        self.low_latency = low_latency;
        self
    }

    pub fn with_keyframe_interval(mut self, interval: u64) -> Self {
        self.keyframe_interval = Some(interval);
        self
    }

    pub fn with_crf(mut self, crf: u8) -> Self {
        self.crf = Some(crf);
        self
    }

    pub fn with_preset(mut self, preset: impl Into<String>) -> Self {
        self.preset = Some(preset.into());
        self
    }

    pub fn with_bitrate(mut self, bits_per_second: u64) -> Self {
        self.bitrate = Some(bits_per_second);
        self
    }

    pub fn with_bframes(mut self, bframes: u32) -> Self {
        self.bframes = Some(bframes);
        self
    }

    pub(crate) fn validate(&self) -> Result<(), VideoRecordError> {
        if self.width < 2 || self.height < 2 {
            return Err(VideoRecordError::InvalidConfig(
                "width and height must be at least 2".to_string(),
            ));
        }
        // timestamps are in microseconds
        if !(self.fps.is_finite() && (MIN_FPS..=MAX_FPS).contains(&self.fps)) {
            return Err(VideoRecordError::InvalidConfig(format!(
                "fps must be between {MIN_FPS} and {MAX_FPS}, got {}",
                self.fps
            )));
        }
        if self
            .preset
            .as_deref()
            .is_some_and(|preset| preset.contains('\0'))
        {
            return Err(VideoRecordError::InvalidConfig(
                "the preset contains a NUL character".to_string(),
            ));
        }
        if let Some(crf) = self.crf
            && crf > 51
        {
            return Err(VideoRecordError::InvalidConfig(format!(
                "crf must be between 0 (best) and 51 (worst), got {crf}"
            )));
        }
        Ok(())
    }

    /// The size frames are encoded at: 4:2:0 needs even dimensions.
    fn encoded_size(&self) -> (u32, u32) {
        (self.width & !1, self.height & !1)
    }

    fn auto_bitrate(&self) -> u64 {
        let bps = self.width as f64 * self.height as f64 * self.fps * 0.1;
        (bps as u64).clamp(5_000_000, 800_000_000)
    }
}

/// One frame every thousand seconds.
pub const MIN_FPS: f64 = 0.001;
pub const MAX_FPS: f64 = 1_000_000.0;

#[derive(Debug, thiserror::Error)]
pub enum VideoRecordError {
    #[error(
        "video needs the ffmpeg 8 libraries: {0}; install ffmpeg 8 or set PROCESSING_FFMPEG_DIR to the folder that holds them"
    )]
    NoFfmpeg(String),
    #[error("invalid recorder config: {0}")]
    InvalidConfig(String),
    #[error("no {kind} {codec} encoder could be opened at {width}x{height}: {tried}")]
    NoEncoder {
        kind: &'static str,
        codec: &'static str,
        width: u32,
        height: u32,
        tried: String,
    },
    #[error("failed to create the video file: {0}")]
    Create(ffmpeg::Error),
    #[error(
        "the file could not be started with {codec} video ({source}); its kind may not hold that codec"
    )]
    Start {
        codec: &'static str,
        source: ffmpeg::Error,
    },
    #[error("failed to write {path}: {source}")]
    File {
        path: String,
        source: std::io::Error,
    },
    #[error("failed to encode frame {frame}: {source}")]
    Encode { frame: u64, source: ffmpeg::Error },
    #[error("failed to finalize video: {0}")]
    Finish(ffmpeg::Error),
    #[error("frame has {got} bytes but {expected} were expected ({width}x{height} {format:?})")]
    FrameSize {
        expected: usize,
        got: usize,
        width: u32,
        height: u32,
        format: RecorderPixelFormat,
    },
    #[error("frame slot {0} is not after the last one")]
    SlotOrder(u64),
    #[error("no frames were recorded, so no file was written")]
    NoFrames,
    #[error("encoder thread terminated unexpectedly")]
    WorkerDied,
}

/// How frames reach an encoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Input {
    /// frames in memory, in this format
    Memory(Pixel),
    /// NV12 frames uploaded to surfaces of this hardware format
    Surface(Pixel),
}

/// The hardware frame formats we can upload to, with their devices.
const SURFACES: [(Pixel, ffi::AVHWDeviceType); 2] = [
    (Pixel::VAAPI, ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI),
    (
        Pixel::VIDEOTOOLBOX,
        ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_VIDEOTOOLBOX,
    ),
];

/// Picks the input an encoder takes with the least conversion: the source format, then 4:2:0 in memory, then surfaces.
fn negotiate(codec: ffmpeg::Codec, source: Pixel) -> Option<Input> {
    let formats: Vec<Pixel> = match codec.video().ok().and_then(|video| video.formats()) {
        Some(formats) => formats.collect(),
        None => return Some(Input::Memory(Pixel::YUV420P)),
    };
    [source, Pixel::NV12, Pixel::YUV420P]
        .into_iter()
        .find(|format| formats.contains(format))
        .map(Input::Memory)
        .or_else(|| {
            SURFACES
                .iter()
                .find(|(format, _)| formats.contains(format))
                .map(|(format, _)| Input::Surface(*format))
        })
}

/// A hardware device and the pool of surfaces frames are uploaded to.
struct Surfaces {
    device: *mut ffi::AVBufferRef,
    frames: *mut ffi::AVBufferRef,
}

impl Surfaces {
    fn new(format: Pixel, width: u32, height: u32) -> Result<Self, ffmpeg::Error> {
        let kind = SURFACES
            .iter()
            .find(|(surface, _)| *surface == format)
            .map(|(_, kind)| *kind)
            .ok_or(ffmpeg::Error::InvalidData)?;
        unsafe {
            let mut device = ptr::null_mut();
            let code =
                ffi::av_hwdevice_ctx_create(&mut device, kind, ptr::null(), ptr::null_mut(), 0);
            if code < 0 {
                return Err(ffmpeg::Error::from(code));
            }
            let mut surfaces = Self {
                device,
                frames: ptr::null_mut(),
            };
            surfaces.frames = ffi::av_hwframe_ctx_alloc(device);
            if surfaces.frames.is_null() {
                return Err(ffmpeg::Error::Unknown);
            }
            let context = (*surfaces.frames).data as *mut ffi::AVHWFramesContext;
            (*context).format = format.into();
            (*context).sw_format = Pixel::NV12.into();
            (*context).width = width as i32;
            (*context).height = height as i32;
            (*context).initial_pool_size = HARDWARE_POOL;
            let code = ffi::av_hwframe_ctx_init(surfaces.frames);
            if code < 0 {
                return Err(ffmpeg::Error::from(code));
            }
            Ok(surfaces)
        }
    }

    fn upload(&self, frame: &ffmpeg::frame::Video) -> Result<ffmpeg::frame::Video, ffmpeg::Error> {
        let mut surface = ffmpeg::frame::Video::empty();
        unsafe {
            let code = ffi::av_hwframe_get_buffer(self.frames, surface.as_mut_ptr(), 0);
            if code < 0 {
                return Err(ffmpeg::Error::from(code));
            }
            let code = ffi::av_hwframe_transfer_data(surface.as_mut_ptr(), frame.as_ptr(), 0);
            if code < 0 {
                return Err(ffmpeg::Error::from(code));
            }
        }
        Ok(surface)
    }
}

impl Drop for Surfaces {
    fn drop(&mut self) {
        unsafe {
            ffi::av_buffer_unref(&mut self.frames);
            ffi::av_buffer_unref(&mut self.device);
        }
    }
}

struct FrameEncoder {
    name: &'static str,
    output: ffmpeg::format::context::Output,
    encoder: ffmpeg::codec::encoder::video::Encoder,
    stream_index: usize,
    encoder_time_base: ffmpeg::Rational,
    /// one frame, in the encoder's time base
    frame_duration: i64,
    /// the encoded size: the frame's, less a row or column to make it even
    width: u32,
    height: u32,
    /// the format frames are converted to before they are sent or uploaded
    memory_format: Pixel,
    scaler: Option<ffmpeg::software::scaling::Context>,
    surfaces: Option<Surfaces>,
}

/// An encoder that opened, before it has a file.
struct OpenEncoder {
    encoder: ffmpeg::codec::encoder::video::Encoder,
    memory_format: Pixel,
    surfaces: Option<Surfaces>,
}

/// The container the path names.
fn muxer(path: &Path) -> Result<*const ffi::AVOutputFormat, ffmpeg::Error> {
    let name = std::ffi::CString::new(path.to_string_lossy().as_bytes())
        .map_err(|_| ffmpeg::Error::InvalidData)?;
    let format = unsafe { ffi::av_guess_format(ptr::null(), name.as_ptr(), ptr::null()) };
    if format.is_null() {
        return Err(ffmpeg::Error::MuxerNotFound);
    }
    Ok(format)
}

/// Whether the container the path names keeps codec headers out of the stream.
fn global_header(path: &Path) -> Result<bool, ffmpeg::Error> {
    let format = muxer(path)?;
    Ok(unsafe { (*format).flags } & ffi::AVFMT_GLOBALHEADER != 0)
}

/// Whether a well-known kind of file holds the codec; `None` for a kind we do not know.
fn known_to_hold(extension: &str, codec: RecorderCodec) -> Option<bool> {
    use RecorderCodec::*;
    Some(match extension.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" | "mkv" => true,
        "mov" => matches!(codec, H264 | Hevc),
        "webm" => matches!(codec, Vp9 | Av1),
        _ => return None,
    })
}

/// Checks that the file the path names can hold the codec, before anything is opened.
pub fn check_container(path: &Path, codec: RecorderCodec) -> Result<(), VideoRecordError> {
    load_ffmpeg()?;
    let format = muxer(path).map_err(VideoRecordError::Create)?;
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy());
    let holds = match extension.as_deref().and_then(|e| known_to_hold(e, codec)) {
        Some(holds) => holds,
        // negative means the container cannot say, which the encoder then finds out
        None => unsafe {
            ffi::avformat_query_codec(format, codec.id(), ffi::FF_COMPLIANCE_NORMAL) != 0
        },
    };
    if !holds {
        let kind = match &extension {
            Some(extension) => format!(".{extension}"),
            None => "this kind of".to_string(),
        };
        return Err(VideoRecordError::InvalidConfig(format!(
            "a {kind} file cannot hold {}",
            codec.label()
        )));
    }
    Ok(())
}

impl FrameEncoder {
    /// Opens the first encoder for the codec: software before hardware when either will do.
    fn new(path: &Path, config: &VideoRecorderConfig) -> Result<Self, VideoRecordError> {
        let mut tried = Vec::new();
        if config.hardware != Some(true) {
            let names = config.codec.software();
            if let Some(encoder) = Self::first(path, config, names, &mut tried)? {
                return Ok(encoder);
            }
        }
        if config.hardware != Some(false) {
            let names = config.codec.hardware();
            if let Some(encoder) = Self::first(path, config, names, &mut tried)? {
                return Ok(encoder);
            }
        }
        Err(VideoRecordError::NoEncoder {
            kind: match config.hardware {
                Some(true) => "hardware",
                Some(false) => "software",
                None => "software or hardware",
            },
            codec: config.codec.label(),
            width: config.width,
            height: config.height,
            tried: tried.join("; "),
        })
    }

    /// The first of `names` that opens, writing `path`; the others are added to `tried`.
    fn first(
        path: &Path,
        config: &VideoRecorderConfig,
        names: &[&'static str],
        tried: &mut Vec<String>,
    ) -> Result<Option<Self>, VideoRecordError> {
        let global_header = global_header(path).map_err(VideoRecordError::Create)?;
        for name in names {
            match Self::open(name, config, global_header) {
                Ok((codec, open)) => {
                    return Self::create(path, name, codec, open, config)
                        .map(Some)
                        .map_err(|source| VideoRecordError::Start {
                            codec: config.codec.label(),
                            source,
                        });
                }
                Err(reason) => tried.push(format!("{name} {reason}")),
            }
        }
        Ok(None)
    }

    /// Opens the encoder called `name`, or says why it cannot be used.
    fn open(
        name: &'static str,
        config: &VideoRecorderConfig,
        global_header: bool,
    ) -> Result<(ffmpeg::Codec, OpenEncoder), String> {
        let Some(codec) = ffmpeg::encoder::find_by_name(name) else {
            return Err("is not in this ffmpeg".to_string());
        };
        let Some(input) = negotiate(codec, config.pixel_format.av_pixel()) else {
            return Err("takes no format we can send".to_string());
        };
        Self::open_with(codec, name, input, config, global_header)
            .map(|open| (codec, open))
            .map_err(|error| format!("failed ({error})"))
    }

    fn open_with(
        codec: ffmpeg::Codec,
        name: &'static str,
        input: Input,
        config: &VideoRecorderConfig,
        global_header: bool,
    ) -> Result<OpenEncoder, ffmpeg::Error> {
        let (width, height) = config.encoded_size();
        let mut context = ffmpeg::codec::Context::new_with_codec(codec);
        if global_header {
            context.set_flags(ffmpeg::codec::Flags::GLOBAL_HEADER);
        }
        let mut video = context.encoder().video()?;
        video.set_width(width);
        video.set_height(height);
        video.set_time_base(TIME_BASE);
        video.set_frame_rate(Some(ffmpeg::Rational::from(config.fps)));
        if let Some(interval) = config.keyframe_interval {
            video.set_gop(interval as u32);
        }
        if let Some(bframes) = config.bframes {
            video.set_max_b_frames(bframes as usize);
        }

        let (memory_format, surfaces) = match input {
            Input::Memory(format) => {
                video.set_format(format);
                (format, None)
            }
            Input::Surface(format) => {
                let surfaces = Surfaces::new(format, width, height)?;
                video.set_format(format);
                let frames = unsafe { ffi::av_buffer_ref(surfaces.frames) };
                if frames.is_null() {
                    return Err(ffmpeg::Error::Unknown);
                }
                unsafe {
                    (*video.as_mut_ptr()).hw_frames_ctx = frames;
                }
                (Pixel::NV12, Some(surfaces))
            }
        };
        if memory_format == config.pixel_format.av_pixel() {
            video.set_color_range(ffmpeg::color::Range::JPEG);
            video.set_colorspace(ffmpeg::color::Space::RGB);
        } else {
            video.set_color_range(ffmpeg::color::Range::MPEG);
            video.set_colorspace(ffmpeg::color::Space::BT709);
            unsafe {
                let context = video.as_mut_ptr();
                (*context).color_primaries = ffi::AVColorPrimaries::AVCOL_PRI_BT709;
                (*context).color_trc = ffi::AVColorTransferCharacteristic::AVCOL_TRC_BT709;
            }
        }

        let mut options = HashMap::new();
        match rating(name) {
            Rating::Quality(default) => {
                let crf = config.crf.unwrap_or(default);
                match name {
                    "libx264" | "libx265" => {
                        options.insert("crf", crf.to_string());
                        let preset = config.preset.as_deref().unwrap_or("medium");
                        options.insert("preset", preset.to_string());
                        if config.low_latency {
                            options.insert("tune", "zerolatency".to_string());
                        }
                    }
                    "libvpx-vp9" => {
                        // quality alone rates it once the bitrate is zero
                        video.set_bit_rate(0);
                        match crf {
                            0 => options.insert("lossless", "1".to_string()),
                            crf => options.insert("crf", crf.to_string()),
                        };
                        options.insert("row-mt", "1".to_string());
                        options.insert("cpu-used", "4".to_string());
                        if config.low_latency {
                            options.insert("deadline", "realtime".to_string());
                        }
                    }
                    "libsvtav1" => {
                        // it reads zero as no quality given
                        options.insert("crf", crf.max(1).to_string());
                        options.insert("preset", "8".to_string());
                    }
                    _ => {
                        video.set_bit_rate(0);
                        options.insert("crf", crf.to_string());
                        options.insert("cpu-used", "6".to_string());
                        options.insert("row-mt", "1".to_string());
                    }
                }
            }
            Rating::Bitrate => {
                let bitrate = config.bitrate.unwrap_or_else(|| config.auto_bitrate());
                video.set_bit_rate(bitrate as usize);
                if config.crf.is_some() || config.preset.is_some() {
                    info!("recorder: {name} ignores crf and preset; it is rated by bitrate");
                }
            }
        }
        let options: ffmpeg::Dictionary = options.iter().map(|(k, v)| (*k, &**v)).collect();

        Ok(OpenEncoder {
            encoder: video.open_with(options)?,
            memory_format,
            surfaces,
        })
    }

    /// Creates the file for an encoder that opened.
    fn create(
        path: &Path,
        name: &'static str,
        codec: ffmpeg::Codec,
        open: OpenEncoder,
        config: &VideoRecorderConfig,
    ) -> Result<Self, ffmpeg::Error> {
        let OpenEncoder {
            encoder,
            memory_format,
            surfaces,
        } = open;
        let (width, height) = config.encoded_size();
        let encoder_time_base: ffmpeg::Rational = unsafe { (*encoder.0.as_ptr()).time_base.into() };
        let frame_duration = (encoder_time_base.denominator() as f64
            / (encoder_time_base.numerator() as f64 * config.fps))
            .round() as i64;

        let mut output = ffmpeg::format::output(&path)?;
        let container = output.format().name().to_string();
        let stream_index = {
            let mut stream = output.add_stream(codec)?;
            stream.set_parameters(&encoder);
            // Apple players only open HEVC tagged hvc1
            if config.codec == RecorderCodec::Hevc
                && ["mp4", "mov"].iter().any(|kind| container.contains(kind))
            {
                unsafe {
                    (*(*stream.as_mut_ptr()).codecpar).codec_tag = u32::from_le_bytes(*b"hvc1");
                }
            }
            stream.index()
        };
        if let Err(error) = output.write_header() {
            drop(output);
            let _ = std::fs::remove_file(path);
            return Err(error);
        }

        let source = config.pixel_format.av_pixel();
        let scaler = if source == memory_format {
            None
        } else {
            let mut scaler = ffmpeg::software::scaling::Context::get(
                source,
                width,
                height,
                memory_format,
                width,
                height,
                ffmpeg::software::scaling::Flags::empty(),
            )?;
            // full range RGB in, limited range BT.709 out
            unsafe {
                // the constant's type differs between platforms
                #[allow(clippy::unnecessary_cast)]
                let bt709 = ffi::sws_getCoefficients(ffi::SWS_CS_ITU709 as i32);
                ffi::sws_setColorspaceDetails(
                    scaler.as_mut_ptr(),
                    bt709,
                    1,
                    bt709,
                    0,
                    0,
                    1 << 16,
                    1 << 16,
                );
            }
            Some(scaler)
        };

        Ok(Self {
            name,
            output,
            encoder,
            stream_index,
            encoder_time_base,
            frame_duration,
            width,
            height,
            memory_format,
            scaler,
            surfaces,
        })
    }

    /// Encodes one frame of tightly packed pixels, shown from `slot / fps` seconds.
    fn encode(
        &mut self,
        pixels: &[u8],
        slot: u64,
        config: &VideoRecorderConfig,
    ) -> Result<(), ffmpeg::Error> {
        let source = config.pixel_format.av_pixel();
        let mut frame = ffmpeg::frame::Video::new(source, self.width, self.height);
        if unsafe { frame.is_empty() } {
            return Err(ffmpeg::Error::Unknown);
        }
        copy_packed_rows(&mut frame, pixels, config);
        if let Some(scaler) = &mut self.scaler {
            let mut converted =
                ffmpeg::frame::Video::new(self.memory_format, self.width, self.height);
            scaler.run(&frame, &mut converted)?;
            frame = converted;
        }
        if let Some(surfaces) = &self.surfaces {
            frame = surfaces.upload(&frame)?;
        }

        let tb = self.encoder_time_base;
        let pts = (slot as f64 / config.fps * tb.denominator() as f64 / tb.numerator() as f64)
            .round() as i64;
        frame.set_pts(Some(pts));

        self.encoder.send_frame(&frame)?;
        self.drain_packets()
    }

    fn drain_packets(&mut self) -> Result<(), ffmpeg::Error> {
        let stream_time_base = self
            .output
            .stream(self.stream_index)
            .expect("output stream exists")
            .time_base();
        loop {
            let mut packet = ffmpeg::Packet::empty();
            match self.encoder.receive_packet(&mut packet) {
                Ok(()) => {
                    packet.set_stream(self.stream_index);
                    packet.set_position(-1);
                    // without a duration the container cuts the last frame short
                    if packet.duration() == 0 {
                        packet.set_duration(self.frame_duration);
                    }
                    packet.rescale_ts(self.encoder_time_base, stream_time_base);
                    packet.write_interleaved(&mut self.output)?;
                }
                Err(ffmpeg::Error::Other { errno }) if errno == ffmpeg::util::error::EAGAIN => {
                    return Ok(());
                }
                Err(ffmpeg::Error::Eof) => return Ok(()),
                Err(e) => return Err(e),
            }
        }
    }

    fn finish(mut self) -> Result<(), ffmpeg::Error> {
        self.encoder.send_eof()?;
        self.drain_packets()?;
        self.output.write_trailer()
    }
}

/// Copies tightly packed source rows into a frame that may be narrower, shorter, or padded.
fn copy_packed_rows(frame: &mut ffmpeg::frame::Video, pixels: &[u8], config: &VideoRecorderConfig) {
    let bpp = config.pixel_format.bytes_per_pixel();
    let src_stride = config.width as usize * bpp;
    let row = frame.width() as usize * bpp;
    let height = frame.height() as usize;
    let dst_stride = frame.stride(0);
    let data = frame.data_mut(0);
    for y in 0..height {
        data[y * dst_stride..y * dst_stride + row]
            .copy_from_slice(&pixels[y * src_stride..y * src_stride + row]);
    }
}

/// Encodes frames into a video file; the path's extension picks the container.
pub struct VideoRecorder {
    frame_tx: Option<SyncSender<(u64, Vec<u8>)>>,
    handle: Option<thread::JoinHandle<Result<u64, VideoRecordError>>>,
    expected_len: usize,
    config: VideoRecorderConfig,
    encoder: &'static str,
    frames_sent: u64,
    next_slot: u64,
}

impl VideoRecorder {
    pub fn new(
        path: impl AsRef<Path>,
        config: VideoRecorderConfig,
    ) -> Result<Self, VideoRecordError> {
        config.validate()?;
        load_ffmpeg()?;

        let dest = path.as_ref().to_path_buf();
        if dest.to_str().is_none() {
            return Err(VideoRecordError::InvalidConfig(format!(
                "the path {} is not valid UTF-8",
                dest.display()
            )));
        }
        check_container(&dest, config.codec)?;
        let partial = Partial::reserve(&dest)?;

        let (frame_tx, frame_rx) = sync_channel(QUEUE_DEPTH);
        let (opened_tx, opened_rx) = sync_channel(1);
        let worker_config = config.clone();
        // the encoder is opened, used and closed on one thread, which some of them require
        let handle = thread::Builder::new()
            .name("processing_video_encode".to_string())
            .spawn(move || {
                let mut partial = partial;
                let encoder = match FrameEncoder::new(partial.path(), &worker_config) {
                    Ok(encoder) => {
                        let _ = opened_tx.send(Ok(encoder.name));
                        encoder
                    }
                    Err(error) => {
                        let _ = opened_tx.send(Err(error));
                        return Err(VideoRecordError::WorkerDied);
                    }
                };
                let frames = encode_main(encoder, worker_config, frame_rx)?;
                partial.publish(&dest)?;
                info!("recorder: wrote {frames} frames to {}", dest.display());
                Ok(frames)
            })
            .map_err(|source| VideoRecordError::File {
                path: "the encoder thread".to_string(),
                source,
            })?;
        let name = match opened_rx.recv() {
            Ok(Ok(name)) => name,
            Ok(Err(error)) => {
                let _ = handle.join();
                return Err(error);
            }
            Err(_) => {
                let _ = handle.join();
                return Err(VideoRecordError::WorkerDied);
            }
        };
        info!(
            "recorder: {}x{} at {} fps with {name} to {}",
            config.width,
            config.height,
            config.fps,
            path.as_ref().display()
        );

        let expected_len =
            config.width as usize * config.height as usize * config.pixel_format.bytes_per_pixel();
        Ok(Self {
            frame_tx: Some(frame_tx),
            handle: Some(handle),
            expected_len,
            config,
            encoder: name,
            frames_sent: 0,
            next_slot: 0,
        })
    }

    /// Queues the next frame of tightly packed rows, top row first; blocks while the encoder is behind.
    pub fn record_frame(&mut self, pixels: Vec<u8>) -> Result<(), VideoRecordError> {
        self.record_frame_at(self.next_slot, pixels)
    }

    /// Queues a frame shown from `slot / fps` seconds; slots must increase, and a skipped one holds the frame before it.
    pub fn record_frame_at(&mut self, slot: u64, pixels: Vec<u8>) -> Result<(), VideoRecordError> {
        if slot < self.next_slot {
            return Err(VideoRecordError::SlotOrder(slot));
        }
        let next_slot = slot.checked_add(1).ok_or_else(|| {
            VideoRecordError::InvalidConfig(format!("frame slot {slot} is out of range"))
        })?;
        if pixels.len() != self.expected_len {
            return Err(VideoRecordError::FrameSize {
                expected: self.expected_len,
                got: pixels.len(),
                width: self.config.width,
                height: self.config.height,
                format: self.config.pixel_format,
            });
        }
        let tx = self.frame_tx.as_ref().ok_or(VideoRecordError::WorkerDied)?;
        if tx.send((slot, pixels)).is_err() {
            // the worker only stops early on an error
            return Err(self
                .join_worker()
                .err()
                .unwrap_or(VideoRecordError::WorkerDied));
        }
        self.frames_sent += 1;
        self.next_slot = next_slot;
        Ok(())
    }

    pub fn pixel_format(&self) -> RecorderPixelFormat {
        self.config.pixel_format
    }

    /// The slot the next frame takes.
    pub fn next_slot(&self) -> u64 {
        self.next_slot
    }

    /// The ffmpeg encoder that was opened.
    pub fn encoder(&self) -> &'static str {
        self.encoder
    }

    pub fn frames_recorded(&self) -> u64 {
        self.frames_sent
    }

    pub fn width(&self) -> u32 {
        self.config.width
    }

    pub fn height(&self) -> u32 {
        self.config.height
    }

    pub fn fps(&self) -> f64 {
        self.config.fps
    }

    /// Finalizes the file and returns the number of frames encoded.
    pub fn finish(mut self) -> Result<u64, VideoRecordError> {
        self.join_worker()
    }

    fn join_worker(&mut self) -> Result<u64, VideoRecordError> {
        drop(self.frame_tx.take());
        match self.handle.take() {
            Some(handle) => handle.join().map_err(|_| VideoRecordError::WorkerDied)?,
            None => Err(VideoRecordError::WorkerDied),
        }
    }
}

impl Drop for VideoRecorder {
    fn drop(&mut self) {
        if self.handle.is_some() {
            let _ = self.join_worker();
        }
    }
}

fn encode_main(
    mut encoder: FrameEncoder,
    config: VideoRecorderConfig,
    frame_rx: Receiver<(u64, Vec<u8>)>,
) -> Result<u64, VideoRecordError> {
    let mut frame_index: u64 = 0;

    while let Ok((slot, pixels)) = frame_rx.recv() {
        encoder
            .encode(&pixels, slot, &config)
            .map_err(|source| VideoRecordError::Encode {
                frame: frame_index,
                source,
            })?;
        frame_index += 1;
    }

    if frame_index == 0 {
        return Err(VideoRecordError::NoFrames);
    }

    encoder.finish().map_err(VideoRecordError::Finish)?;
    Ok(frame_index)
}

/// The licence of the ffmpeg that was opened.
pub fn ffmpeg_license() -> Result<&'static str, VideoRecordError> {
    load_ffmpeg()?;
    Ok(ffmpeg::util::license())
}

/// How the ffmpeg that was opened was configured.
pub fn ffmpeg_configuration() -> Result<&'static str, VideoRecordError> {
    load_ffmpeg()?;
    Ok(ffmpeg::util::configuration())
}

/// Opens the ffmpeg libraries and starts ffmpeg, once. They come from `PROCESSING_FFMPEG_DIR`
/// when it is set, and from where the system keeps shared libraries otherwise.
pub fn load_ffmpeg() -> Result<(), VideoRecordError> {
    static FFMPEG_INIT: Once = Once::new();
    let opened = match std::env::var_os("PROCESSING_FFMPEG_DIR") {
        Some(directory) => ffi::runtime::load_from(Path::new(&directory)),
        None => ffi::runtime::load(),
    };
    opened.map_err(|error| {
        VideoRecordError::NoFfmpeg(match error {
            ffi::runtime::LoadError::Open { library, .. } => {
                format!("{} could not be opened", library.display())
            }
            other => other.to_string(),
        })
    })?;
    FFMPEG_INIT.call_once(|| {
        let _ = video_rs::init();
    });
    Ok(())
}

/// The file a recording is written to until it is complete: beside the one it becomes, under a
/// name no other recording has, and removed unless the recording finishes.
struct Partial {
    path: PathBuf,
    published: bool,
}

impl Partial {
    /// `clip.mp4` is written as `clip.<id>.partial.mp4`.
    fn reserve(dest: &Path) -> Result<Self, VideoRecordError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let stem = dest.file_stem().unwrap_or_default();
        let mut failure = None;
        for _ in 0..16 {
            let mut name = stem.to_os_string();
            name.push(format!(
                ".{}-{}.partial",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            if let Some(extension) = dest.extension() {
                name.push(".");
                name.push(extension);
            }
            let path = dest.with_file_name(name);
            // never an existing file, nor through a link to one
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => {
                    return Ok(Self {
                        path,
                        published: false,
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    failure = Some((path, error));
                }
                Err(source) => {
                    return Err(VideoRecordError::File {
                        path: path.display().to_string(),
                        source,
                    });
                }
            }
        }
        let (path, source) = failure.expect("the loop ran");
        Err(VideoRecordError::File {
            path: path.display().to_string(),
            source,
        })
    }

    fn path(&self) -> &Path {
        &self.path
    }

    /// Makes the recording the file it was written for.
    fn publish(&mut self, dest: &Path) -> Result<(), VideoRecordError> {
        std::fs::rename(&self.path, dest).map_err(|source| VideoRecordError::File {
            path: dest.display().to_string(),
            source,
        })?;
        self.published = true;
        Ok(())
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        if !self.published {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(path: &Path, mut encoder: FrameEncoder, config: &VideoRecorderConfig) {
        let pixels = vec![128u8; config.width as usize * config.height as usize * 4];
        for slot in 0..10 {
            encoder.encode(&pixels, slot, config).unwrap();
        }
        encoder.finish().unwrap();
        let mut decoder = video_rs::Decoder::new(path).unwrap();
        assert_eq!(decoder.size(), config.encoded_size());
        assert!(decoder.decode_raw().is_ok());
    }

    #[test]
    fn negotiation_prefers_the_source_format_then_420() {
        load_ffmpeg().unwrap();
        if let Some(codec) = ffmpeg::encoder::find_by_name("libx264") {
            assert_eq!(
                negotiate(codec, Pixel::RGBA),
                Some(Input::Memory(Pixel::NV12))
            );
        }
        if let Some(codec) = ffmpeg::encoder::find_by_name("hevc_videotoolbox") {
            assert_eq!(
                negotiate(codec, Pixel::BGRA),
                Some(Input::Memory(Pixel::BGRA))
            );
            assert_eq!(
                negotiate(codec, Pixel::RGBA),
                Some(Input::Memory(Pixel::NV12))
            );
        }
    }

    #[test]
    fn frames_upload_to_hardware_surfaces() {
        load_ffmpeg().unwrap();
        let Some(codec) = ffmpeg::encoder::find_by_name("h264_videotoolbox") else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("surfaces.mp4");
        let config = VideoRecorderConfig::new(320, 240, 30.0).with_hardware(true);
        let name = "h264_videotoolbox";
        let input = Input::Surface(Pixel::VIDEOTOOLBOX);
        let open = FrameEncoder::open_with(codec, name, input, &config, true).unwrap();
        let encoder = FrameEncoder::create(&path, name, codec, open, &config).unwrap();
        round_trip(&path, encoder, &config);
    }

    /// An encoder that will not open is reported; one that opens must encode.
    #[test]
    fn every_encoder_that_opens_round_trips() {
        load_ffmpeg().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let codecs = [
            RecorderCodec::H264,
            RecorderCodec::Hevc,
            RecorderCodec::Vp9,
            RecorderCodec::Av1,
        ];
        for codec in codecs {
            for name in [codec.software(), codec.hardware()].concat() {
                let config = VideoRecorderConfig::new(640, 360, 30.0).with_codec(codec);
                match FrameEncoder::open(name, &config, true) {
                    Err(reason) => {
                        let shipped = matches!(name, "libvpx-vp9" | "libsvtav1");
                        assert!(!(cfg!(feature = "bundled") && shipped), "{name} {reason}");
                        eprintln!("{name} {reason}");
                    }
                    Ok((found, open)) => {
                        eprintln!("{name} opened, fed {:?}", open.memory_format);
                        let path = dir.path().join(format!("{name}.mp4"));
                        let encoder =
                            FrameEncoder::create(&path, name, found, open, &config).unwrap();
                        round_trip(&path, encoder, &config);
                    }
                }
            }
        }
    }
}
