use processing_video::{
    RecorderCodec, RecorderPixelFormat, VideoRecordError, VideoRecorder, VideoRecorderConfig,
    ffmpeg_configuration, ffmpeg_license,
};

const WIDTH: u32 = 64;
const HEIGHT: u32 = 48;
const FPS: f64 = 30.0;
const FRAMES: u64 = 30;

/// Settings every build can encode: VP9 on the CPU.
fn settings(width: u32, height: u32) -> VideoRecorderConfig {
    VideoRecorderConfig::new(width, height, FPS).with_codec(RecorderCodec::Vp9)
}

fn gradient_frame(index: u64) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(WIDTH as usize * HEIGHT as usize * 4);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let r = (x * 255 / WIDTH) as u8;
            let g = (y * 255 / HEIGHT) as u8;
            let b = ((index * 8) % 256) as u8;
            pixels.extend_from_slice(&[r, g, b, 255]);
        }
    }
    pixels
}

#[test]
fn encode_decode_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.mp4");

    let config = settings(WIDTH, HEIGHT);
    let mut recorder = VideoRecorder::new(&path, config).unwrap();
    for i in 0..FRAMES {
        recorder.record_frame(gradient_frame(i)).unwrap();
    }
    assert_eq!(recorder.finish().unwrap(), FRAMES);

    let mut decoder = video_rs::Decoder::new(path.as_path()).unwrap();
    assert_eq!(decoder.size(), (WIDTH, HEIGHT));
    let time_base = decoder.time_base();
    let (tb_num, tb_den) = (time_base.numerator() as f64, time_base.denominator() as f64);

    let mut decoded = 0u64;
    let mut last_pts = 0.0f64;
    loop {
        match decoder.decode_raw() {
            Ok(frame) => {
                if let Some(pts) = frame.pts() {
                    last_pts = pts as f64 * tb_num / tb_den;
                }
                decoded += 1;
            }
            Err(video_rs::Error::DecodeExhausted | video_rs::Error::ReadExhausted) => break,
            Err(e) => panic!("decode error after {decoded} frames: {e}"),
        }
    }
    assert_eq!(decoded, FRAMES);
    let expected_last = (FRAMES - 1) as f64 / FPS;
    assert!(
        (last_pts - expected_last).abs() < 1.5 / FPS,
        "last pts {last_pts} should be near {expected_last}"
    );
}

fn files_in(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn zero_frames_is_an_error_and_writes_no_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("empty.mp4");
    let recorder = VideoRecorder::new(&path, settings(WIDTH, HEIGHT)).unwrap();
    let err = recorder.finish().unwrap_err();
    assert!(matches!(err, VideoRecordError::NoFrames));
    assert!(files_in(dir.path()).is_empty());
}

#[test]
fn a_recording_with_no_frames_keeps_the_file_already_there() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clip.mp4");
    std::fs::write(&path, b"keep me").unwrap();
    let recorder = VideoRecorder::new(&path, settings(WIDTH, HEIGHT)).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"keep me");
    assert!(recorder.finish().is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"keep me");
    assert_eq!(files_in(dir.path()), ["clip.mp4"]);
}

#[test]
fn a_finished_recording_replaces_the_file_already_there() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clip.mp4");
    std::fs::write(&path, b"old").unwrap();
    let mut recorder = VideoRecorder::new(&path, settings(WIDTH, HEIGHT)).unwrap();
    for index in 0..3 {
        recorder.record_frame(gradient_frame(index)).unwrap();
    }
    assert_eq!(recorder.finish().unwrap(), 3);
    assert_eq!(files_in(dir.path()), ["clip.mp4"]);
    assert!(video_rs::Decoder::new(path.as_path()).is_ok());
}

#[test]
fn a_folder_that_is_not_there_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("missing").join("clip.mp4");
    let error = VideoRecorder::new(&path, settings(WIDTH, HEIGHT))
        .err()
        .expect("recorded into a folder that is not there");
    assert!(matches!(error, VideoRecordError::File { .. }), "{error}");
}

#[test]
fn settings_that_cannot_be_encoded_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clip.mp4");
    let refused = |config: VideoRecorderConfig| {
        matches!(
            VideoRecorder::new(&path, config),
            Err(VideoRecordError::InvalidConfig(_))
        )
    };
    assert!(refused(VideoRecorderConfig::new(WIDTH, HEIGHT, 1e-30)));
    assert!(refused(VideoRecorderConfig::new(WIDTH, HEIGHT, f64::NAN)));
    assert!(refused(VideoRecorderConfig::new(WIDTH, HEIGHT, 2e6)));
    assert!(refused(settings(WIDTH, HEIGHT).with_preset("fast\0")));
    assert!(files_in(dir.path()).is_empty());
}

#[test]
fn a_slot_past_the_last_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clip.mp4");
    let mut recorder = VideoRecorder::new(&path, settings(WIDTH, HEIGHT)).unwrap();
    recorder.record_frame(gradient_frame(0)).unwrap();
    assert!(
        recorder
            .record_frame_at(u64::MAX, gradient_frame(1))
            .is_err()
    );
    assert_eq!(recorder.finish().unwrap(), 1);
}

#[test]
fn crf_controls_output_size() {
    let dir = tempfile::tempdir().unwrap();
    let mut sizes = Vec::new();
    for (name, crf) in [("hi.mp4", 10u8), ("lo.mp4", 50u8)] {
        let path = dir.path().join(name);
        // rated by quality, and in every build
        let config = settings(WIDTH, HEIGHT).with_crf(crf);
        let mut recorder = VideoRecorder::new(&path, config).unwrap();
        assert_eq!(recorder.encoder(), "libvpx-vp9");
        // noise, so quantization decides the file size
        let mut rng: u32 = 1;
        for _ in 0..FRAMES {
            let mut pixels = Vec::with_capacity(WIDTH as usize * HEIGHT as usize * 4);
            for _ in 0..(WIDTH * HEIGHT) {
                rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                let [a, b, c, _] = rng.to_le_bytes();
                pixels.extend_from_slice(&[a, b, c, 255]);
            }
            recorder.record_frame(pixels).unwrap();
        }
        recorder.finish().unwrap();
        sizes.push(std::fs::metadata(&path).unwrap().len());
    }
    assert!(
        sizes[0] > sizes[1] * 2,
        "crf 10 ({}) should be much larger than crf 50 ({})",
        sizes[0],
        sizes[1]
    );
}

/// A machine with no hardware encoder skips; one that has it must round-trip.
fn hardware_roundtrip(codec: RecorderCodec, format: RecorderPixelFormat) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hardware.mp4");
    let config = VideoRecorderConfig::new(WIDTH * 4, HEIGHT * 4, FPS)
        .with_codec(codec)
        .with_hardware(true)
        .with_pixel_format(format)
        .with_bitrate(2_000_000);
    let mut recorder = match VideoRecorder::new(&path, config) {
        Ok(recorder) => recorder,
        Err(error @ VideoRecordError::NoEncoder { .. }) => {
            eprintln!("skipping: {error}");
            return;
        }
        Err(error) => panic!("{error}"),
    };
    eprintln!("{codec:?} {format:?} encodes with {}", recorder.encoder());
    let frame = vec![128u8; (WIDTH * 4 * HEIGHT * 4 * 4) as usize];
    for _ in 0..FRAMES {
        recorder.record_frame(frame.clone()).unwrap();
    }
    assert_eq!(recorder.finish().unwrap(), FRAMES);
    let mut decoder = video_rs::Decoder::new(path.as_path()).unwrap();
    assert_eq!(decoder.size(), (WIDTH * 4, HEIGHT * 4));
    assert!(decoder.decode_raw().is_ok());
}

fn codec_roundtrip(codec: RecorderCodec) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clip.mp4");
    let config = VideoRecorderConfig::new(WIDTH * 4, HEIGHT * 4, FPS).with_codec(codec);
    let mut recorder = match VideoRecorder::new(&path, config) {
        Ok(recorder) => recorder,
        Err(error @ VideoRecordError::NoEncoder { .. }) => {
            let shipped = matches!(codec, RecorderCodec::Vp9 | RecorderCodec::Av1);
            assert!(!(cfg!(feature = "bundled") && shipped), "{error}");
            eprintln!("skipping: {error}");
            return;
        }
        Err(error) => panic!("{error}"),
    };
    eprintln!("{codec:?} encodes with {}", recorder.encoder());
    for index in 0..FRAMES {
        let mut frame = vec![128u8; (WIDTH * 4 * HEIGHT * 4 * 4) as usize];
        frame[0] = index as u8;
        recorder.record_frame(frame).unwrap();
    }
    assert_eq!(recorder.finish().unwrap(), FRAMES);
    let mut decoder = video_rs::Decoder::new(path.as_path()).unwrap();
    assert_eq!(decoder.size(), (WIDTH * 4, HEIGHT * 4));
    let mut decoded = 0;
    while decoder.decode_raw().is_ok() {
        decoded += 1;
    }
    assert_eq!(decoded, FRAMES);
}

#[test]
fn vp9_roundtrip() {
    codec_roundtrip(RecorderCodec::Vp9);
}

#[test]
fn av1_roundtrip() {
    codec_roundtrip(RecorderCodec::Av1);
}

/// With no preference, H.264 takes whichever encoder the machine has.
#[test]
fn h264_roundtrip_with_any_encoder() {
    codec_roundtrip(RecorderCodec::H264);
}

#[test]
fn hardware_h264_roundtrip() {
    hardware_roundtrip(RecorderCodec::H264, RecorderPixelFormat::Rgba8);
    hardware_roundtrip(RecorderCodec::H264, RecorderPixelFormat::Bgra8);
}

#[test]
fn hardware_hevc_roundtrip() {
    hardware_roundtrip(RecorderCodec::Hevc, RecorderPixelFormat::Rgba8);
    hardware_roundtrip(RecorderCodec::Hevc, RecorderPixelFormat::Bgra8);
}

#[test]
fn hardware_hevc_opens_at_8k() {
    let dir = tempfile::tempdir().unwrap();
    for (i, (w, h)) in [(3840u32, 4320u32), (7680, 4320)].into_iter().enumerate() {
        let path = dir.path().join(format!("large_{i}.mp4"));
        let config = VideoRecorderConfig::new(w, h, 60.0)
            .with_codec(RecorderCodec::Hevc)
            .with_hardware(true);
        let mut recorder = match VideoRecorder::new(&path, config) {
            Ok(recorder) => recorder,
            Err(error @ VideoRecordError::NoEncoder { .. }) => {
                eprintln!("skipping: {error}");
                continue;
            }
            Err(error) => panic!("{error}"),
        };
        let frame = vec![128u8; w as usize * h as usize * 4];
        for _ in 0..3 {
            recorder.record_frame(frame.clone()).unwrap();
        }
        assert_eq!(recorder.finish().unwrap(), 3, "{w}x{h}");
    }
}

#[test]
fn an_encoder_that_cannot_open_is_reported_with_what_was_tried() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("huge.mp4");
    std::fs::write(&path, b"keep me").unwrap();
    let config = VideoRecorderConfig::new(200_000, 200_000, 30.0);
    let Err(error) = VideoRecorder::new(&path, config) else {
        panic!("a 200000 pixel wide video opened");
    };
    assert!(
        matches!(error, VideoRecordError::NoEncoder { .. }),
        "{error}"
    );
    assert!(error.to_string().contains("libx264"), "{error}");
    assert_eq!(std::fs::read(&path).unwrap(), b"keep me");
}

#[test]
fn a_skipped_slot_holds_the_frame_before_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("slots.mp4");
    let config = settings(WIDTH, HEIGHT);
    let mut recorder = VideoRecorder::new(&path, config).unwrap();
    for slot in [0u64, 10, 20, 29] {
        recorder
            .record_frame_at(slot, gradient_frame(slot))
            .unwrap();
    }
    assert!(recorder.record_frame_at(5, gradient_frame(5)).is_err());
    assert_eq!(recorder.finish().unwrap(), 4);

    let mut decoder = video_rs::Decoder::new(path.as_path()).unwrap();
    let time_base = decoder.time_base();
    let mut slots = Vec::new();
    while let Ok(frame) = decoder.decode_raw() {
        let pts = frame.pts().expect("a frame with no timestamp");
        let seconds = pts as f64 * time_base.numerator() as f64 / time_base.denominator() as f64;
        slots.push((seconds * FPS).round() as u64);
    }
    assert_eq!(slots, [0, 10, 20, 29]);
}

#[test]
fn an_odd_size_loses_a_row_and_a_column() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("odd.mp4");
    let config = settings(65, 49);
    let mut recorder = VideoRecorder::new(&path, config).unwrap();
    for _ in 0..5 {
        recorder.record_frame(vec![128u8; 65 * 49 * 4]).unwrap();
    }
    assert_eq!(recorder.finish().unwrap(), 5);
    let decoder = video_rs::Decoder::new(path.as_path()).unwrap();
    assert_eq!(decoder.size(), (64, 48));
}

#[test]
fn an_unknown_container_is_refused_before_any_file_exists() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.notavideo");
    let error = VideoRecorder::new(&path, settings(WIDTH, HEIGHT))
        .err()
        .expect("an unknown extension opened");
    assert!(matches!(error, VideoRecordError::Create(_)), "{error}");
    assert!(!path.exists());
}

#[test]
fn hevc_in_mp4_is_tagged_for_apple_players() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tag.mp4");
    for hardware in [false, true] {
        let config = VideoRecorderConfig::new(WIDTH * 4, HEIGHT * 4, FPS)
            .with_codec(RecorderCodec::Hevc)
            .with_hardware(hardware);
        let mut recorder = match VideoRecorder::new(&path, config) {
            Ok(recorder) => recorder,
            Err(VideoRecordError::NoEncoder { .. }) => continue,
            Err(error) => panic!("{error}"),
        };
        let frame = vec![128u8; (WIDTH * 4 * HEIGHT * 4 * 4) as usize];
        for _ in 0..3 {
            recorder.record_frame(frame.clone()).unwrap();
        }
        recorder.finish().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.windows(4).any(|tag| tag == b"hvc1"));
        assert!(!bytes.windows(4).any(|tag| tag == b"hev1"));
    }
}

#[test]
fn a_container_that_cannot_hold_the_codec_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clip.mov");
    let error = VideoRecorder::new(&path, settings(WIDTH, HEIGHT))
        .err()
        .expect("VP9 opened in a .mov file");
    assert!(
        matches!(&error, VideoRecordError::InvalidConfig(reason) if reason.contains(".mov") && reason.contains("VP9")),
        "{error}"
    );
    assert!(files_in(dir.path()).is_empty());
}

#[test]
fn two_recordings_of_one_file_do_not_share_a_partial_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clip.mp4");
    let mut first = VideoRecorder::new(&path, settings(WIDTH, HEIGHT)).unwrap();
    let mut second = VideoRecorder::new(&path, settings(WIDTH, HEIGHT)).unwrap();
    assert_eq!(files_in(dir.path()).len(), 2);
    for index in 0..3 {
        first.record_frame(gradient_frame(index)).unwrap();
    }
    for index in 0..5 {
        second.record_frame(gradient_frame(index)).unwrap();
    }
    assert_eq!(first.finish().unwrap(), 3);
    assert_eq!(second.finish().unwrap(), 5);
    assert_eq!(files_in(dir.path()), ["clip.mp4"]);
    let mut decoder = video_rs::Decoder::new(path.as_path()).unwrap();
    let mut decoded = 0;
    while decoder.decode_raw().is_ok() {
        decoded += 1;
    }
    assert_eq!(decoded, 5);
}

#[cfg(unix)]
#[test]
fn a_recording_does_not_write_through_a_link_left_at_its_partial_name() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("clip.mp4");
    std::fs::write(&path, b"keep me").unwrap();
    // every partial name a recorder in this process could pick next
    for id in 0..64 {
        let name = format!("clip.{}-{id}.partial.mp4", std::process::id());
        let _ = std::os::unix::fs::symlink(&path, dir.path().join(name));
    }
    let recorder = VideoRecorder::new(&path, settings(WIDTH, HEIGHT));
    drop(recorder);
    assert_eq!(std::fs::read(&path).unwrap(), b"keep me");
}

/// What we ship must be LGPL, with no GPL encoder in it.
#[cfg(feature = "bundled")]
#[test]
fn the_shipped_ffmpeg_is_lgpl() {
    let license = ffmpeg_license().unwrap();
    assert!(
        license == "LGPL version 2.1 or later" || license == "LGPL version 3 or later",
        "{license}"
    );
    let configuration = ffmpeg_configuration().unwrap();
    let forbidden = [
        "--enable-gpl",
        "--enable-nonfree",
        "--enable-libx264",
        "--enable-libx265",
    ];
    for forbidden in forbidden {
        assert!(
            !configuration.contains(forbidden),
            "{forbidden} in {configuration}"
        );
    }
}

#[cfg(not(feature = "bundled"))]
#[test]
fn ffmpeg_reports_its_licence() {
    assert!(!ffmpeg_license().unwrap().is_empty());
    assert!(!ffmpeg_configuration().unwrap().is_empty());
}
