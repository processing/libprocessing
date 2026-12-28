use bevy::prelude::Entity;
use processing_video::{
    PlaybackMode, RecordSettings, RecorderCodec, recorder_add_frame, recorder_close,
    recorder_create, recorder_encoder, video_create, video_destroy, video_image, video_is_loaded,
    video_load, video_position, video_resolution, video_seek, video_set_mode, video_set_paused,
    video_set_speed,
};
use pyo3::{
    exceptions::{PyRuntimeError, PyValueError},
    prelude::*,
};

pub const H264: u8 = 0;
pub const HEVC: u8 = 1;
pub const VP9: u8 = 2;
pub const AV1: u8 = 3;

pub(crate) fn codec(value: u8) -> PyResult<RecorderCodec> {
    match value {
        H264 => Ok(RecorderCodec::H264),
        HEVC => Ok(RecorderCodec::Hevc),
        VP9 => Ok(RecorderCodec::Vp9),
        AV1 => Ok(RecorderCodec::Av1),
        _ => Err(PyValueError::new_err(
            "codec must be H264, HEVC, VP9 or AV1",
        )),
    }
}

#[pyclass(unsendable)]
pub struct Video {
    entity: Entity,
}

impl Video {
    pub(crate) fn image_entity(&self) -> PyResult<Entity> {
        video_image(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }
}

#[pymethods]
impl Video {
    /// Opaque id for this object.
    pub fn id(&self) -> u64 {
        self.entity.to_bits()
    }

    #[new]
    pub fn new(path: &str) -> PyResult<Self> {
        let handle = video_load(path).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        let entity = video_create(handle).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(Self { entity })
    }

    pub fn is_loaded(&self) -> PyResult<bool> {
        video_is_loaded(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn resolution(&self) -> PyResult<(u32, u32)> {
        video_resolution(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn position(&self) -> PyResult<f64> {
        video_position(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn seek(&self, seconds: f64) -> PyResult<()> {
        video_seek(self.entity, seconds).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn play(&self) -> PyResult<()> {
        video_set_paused(self.entity, false).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn pause(&self) -> PyResult<()> {
        video_set_paused(self.entity, true).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(name = "loop")]
    pub fn loop_(&self) -> PyResult<()> {
        video_set_mode(self.entity, PlaybackMode::Loop)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        video_set_paused(self.entity, false).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn no_loop(&self) -> PyResult<()> {
        video_set_mode(self.entity, PlaybackMode::Once)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn speed(&self, rate: f32) -> PyResult<()> {
        video_set_speed(self.entity, rate).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        let _ = video_destroy(self.entity);
    }
}

/// Settings shared by `create_recorder` and `begin_record`; `fps` defaults to the sketch's `frame_rate()`.
pub(crate) fn record_settings(
    fps: Option<f64>,
    codec: u8,
    hardware: Option<bool>,
    crf: Option<u8>,
    bitrate: Option<u64>,
    realtime: bool,
) -> PyResult<RecordSettings> {
    let declared = crate::LOOP_STATE
        .with(|state| state.get().frame_interval)
        .map(|interval| (1000.0 / interval.as_secs_f64()).round() / 1000.0);
    Ok(RecordSettings {
        fps: fps.or(declared).unwrap_or(60.0),
        codec: self::codec(codec)?,
        hardware,
        crf,
        bitrate,
        realtime,
    })
}

/// A video file written one frame at a time.
#[pyclass(unsendable)]
pub struct Recorder {
    entity: Option<Entity>,
}

impl Recorder {
    pub(crate) fn create(path: &str, settings: RecordSettings) -> PyResult<Self> {
        let entity = recorder_create(path, settings).map_err(runtime)?;
        Ok(Self {
            entity: Some(entity),
        })
    }

    fn entity(&self) -> PyResult<Entity> {
        self.entity
            .ok_or_else(|| PyRuntimeError::new_err("the recorder is closed"))
    }
}

#[pymethods]
impl Recorder {
    /// Adds a frame: the canvas, or the `Graphics`, `Image`, `Video` or `Webcam` given.
    #[pyo3(signature = (source=None))]
    pub fn add_frame(&self, py: Python<'_>, source: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        let source = match source {
            None => crate::graphics::main_graphics(py)?,
            Some(source) => match source.extract::<PyRef<crate::graphics::Graphics>>() {
                Ok(graphics) => graphics.entity,
                Err(_) => source.extract::<crate::graphics::ImageRef>()?.texture()?,
            },
        };
        recorder_add_frame(self.entity()?, source).map_err(runtime)
    }

    /// The ffmpeg encoder in use, once a frame has been added.
    #[getter]
    pub fn encoder(&self) -> PyResult<Option<&'static str>> {
        recorder_encoder(self.entity()?).map_err(runtime)
    }

    /// Finishes the file and returns the number of frames in it.
    pub fn close(&mut self) -> PyResult<u64> {
        let entity = self.entity()?;
        self.entity = None;
        recorder_close(entity).map_err(runtime)
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        if let Some(entity) = self.entity.take() {
            let _ = recorder_close(entity);
        }
    }
}

fn runtime(error: impl std::fmt::Display) -> PyErr {
    PyRuntimeError::new_err(format!("{error}"))
}
