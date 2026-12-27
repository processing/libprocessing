use processing_video::{VideoRecordError, VideoRecorder, VideoRecorderConfig, load_ffmpeg};

#[test]
fn video_without_ffmpeg_is_an_error() {
    let empty = tempfile::tempdir().unwrap();
    unsafe { std::env::set_var("PROCESSING_FFMPEG_DIR", empty.path()) };

    let error = load_ffmpeg().unwrap_err();
    assert!(matches!(error, VideoRecordError::NoFfmpeg(_)), "{error}");
    assert!(
        error.to_string().contains("PROCESSING_FFMPEG_DIR"),
        "{error}"
    );

    let path = empty.path().join("clip.mp4");
    let recorder = VideoRecorder::new(&path, VideoRecorderConfig::new(64, 64, 30.0));
    assert!(matches!(recorder, Err(VideoRecordError::NoFfmpeg(_))));
    assert!(!path.exists());
}
