use thiserror::Error;

pub type Result<T> = std::result::Result<T, ProcessingError>;

#[derive(Error, Debug)]
pub enum ProcessingError {
    #[error("App was accessed from multiple threads")]
    AppAccess,
    #[error("Not initialized yet; call size() first")]
    AppNotInitialized,
    #[error("Error initializing tracing: {0}")]
    Tracing(#[from] tracing::subscriber::SetGlobalDefaultError),
    #[error("Surface not found")]
    SurfaceNotFound,
    #[error("Handle error: {0}")]
    HandleError(#[from] raw_window_handle::HandleError),
    #[error("Invalid window handle provided")]
    InvalidWindowHandle,
    #[error("Could not open a window: {0}")]
    WindowError(String),
    #[error("Image not found")]
    ImageNotFound,
    #[error("Image load error: {0}")]
    ImageLoadError(String),
    #[error("Unsupported texture format")]
    UnsupportedTextureFormat,
    #[error("Invalid argument: {0}")]
    InvalidArgument(String),
    #[error("Graphics not found")]
    GraphicsNotFound,
    #[error("Invalid entity")]
    InvalidEntity,
    #[error("Geometry not found")]
    GeometryNotFound,
    #[error("Layout not found")]
    LayoutNotFound,
    #[error("Transform not found")]
    TransformNotFound,
    #[error("Material not found")]
    MaterialNotFound,
    #[error("Light not found")]
    LightNotFound,
    #[error("Light belongs to another graphics")]
    LightOnOtherGraphics,
    #[error("Unknown shader property: {0}")]
    UnknownShaderProperty(String),
    #[error("GLTF load error: {0}")]
    GltfLoadError(String),
    #[error("SVG load error: {0}")]
    SvgLoadError(String),
    #[error("Model load error: {0}")]
    ModelLoadError(String),
    #[error("Webcam not connected")]
    WebcamNotConnected,
    #[error("Video not loaded")]
    VideoNotLoaded,
    #[error("Video failed to load: {0}")]
    VideoLoadError(String),
    #[error("Video recording: {0}")]
    VideoRecordError(String),
    #[error("Shader compilation error: {0}")]
    ShaderCompilationError(String),
    #[error("Shader not found")]
    ShaderNotFound,
    #[error("MIDI port {0} not found")]
    MidiPortNotFound(usize),
    #[error("No MIDI port matching {0:?}; available ports: {1}")]
    MidiPortNameNotFound(String, String),
    #[error("No MIDI input connected; call midi_connect_input() first")]
    MidiInputNotConnected,
    #[error("MIDI connection failed: {0}")]
    MidiConnectionFailed(String),
    #[error("DMX output not found")]
    DmxNotFound,
    #[error("DMX channel {0} with {1} values exceeds channels 1–512")]
    DmxChannelRange(u16, usize),
    #[error("Could not open DMX output: {0}")]
    DmxOpenFailed(String),
    #[error("Could not send DMX: {0}")]
    DmxSendFailed(String),
    #[error("Could not listen for OSC on port {0}: {1}")]
    OscListenFailed(u16, String),
    #[error("OSC endpoint not found")]
    OscNotFound,
    #[error("OSC receive failed: {0}")]
    OscReceiveFailed(String),
    #[error("Invalid OSC address {0:?}; addresses look like \"/mouse/x\"")]
    OscInvalidAddress(String),
    #[error("OSC send failed: {0}")]
    OscSendFailed(String),
    #[error("Serial port not found")]
    SerialNotFound,
    #[error("Could not list serial ports: {0}")]
    SerialList(String),
    #[error("Could not open serial port {0:?}: {1}")]
    SerialOpen(String, String),
    #[error("Serial worker failed: {0}")]
    SerialWorker(std::io::Error),
    #[error("Serial port disconnected")]
    SerialDisconnected,
    #[error("Serial write queue is full")]
    SerialWriteQueueFull,
    #[error("Serial writes are limited to {0} bytes")]
    SerialWriteTooLarge(usize),
    #[error("serial destination needs {0} bytes")]
    SerialBufferTooSmall(usize),
    #[error("CUDA error: {0}")]
    CudaError(String),
    #[error("Compute shader not found")]
    ComputeNotFound,
    #[error("Filter not found")]
    FilterNotFound,
    #[error("Buffer not found")]
    BufferNotFound,
    #[error("Buffer map error: {0}")]
    BufferMapError(String),
    #[error("Pipeline compile error: {0}")]
    PipelineCompileError(String),
    #[error("Pipeline not ready after {0} frames")]
    PipelineNotReady(u32),
    #[error("`{0}` isn't on the GPU yet")]
    ResourceNotReady(String),
    #[error("Particles not found")]
    ParticlesNotFound,
    #[error("Grid not found")]
    GridNotFound,
    #[error("Font not found")]
    FontNotFound,
    #[error("Font load error: {0}")]
    FontLoadError(String),
    #[error("No audio device matching {0:?}; available devices: {1}")]
    AudioDeviceNotFound(String, String),
    #[error("Audio device {0} not found")]
    AudioDeviceIndexNotFound(usize),
    #[error("Audio isn't enabled; set ConfigKey::AudioEnabled to \"true\" before init()")]
    AudioNotEnabled,
    #[error("Audio node not found")]
    AudioNodeNotFound,
    #[error("Audio port {port} out of range on {side}; the node has {count}")]
    AudioPortOutOfRange {
        side: &'static str,
        port: u32,
        count: u32,
    },
    #[error("Audio node has no parameter {0:?}")]
    AudioParamNotFound(String),
    #[error("Audio sample load error: {0}")]
    AudioSampleLoad(String),
}
