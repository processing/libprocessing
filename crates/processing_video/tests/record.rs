use processing_video::{
    RecorderCodec, RecorderPixelFormat, VideoRecordError, VideoRecorder, VideoRecorderConfig,
};

const WIDTH: u32 = 64;
const HEIGHT: u32 = 48;
const FPS: f64 = 30.0;
const FRAMES: u64 = 30;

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

    let config = VideoRecorderConfig::new(WIDTH, HEIGHT, FPS);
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

#[test]
fn zero_frames_is_an_error_and_removes_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("empty.mp4");
    let recorder = VideoRecorder::new(&path, VideoRecorderConfig::new(WIDTH, HEIGHT, FPS)).unwrap();
    let err = recorder.finish().unwrap_err();
    assert!(matches!(err, VideoRecordError::NoFrames));
    assert!(!path.exists());
}

#[test]
fn crf_controls_output_size() {
    let dir = tempfile::tempdir().unwrap();
    let mut sizes = Vec::new();
    for (name, crf) in [("hi.mp4", 18u8), ("lo.mp4", 40u8)] {
        let path = dir.path().join(name);
        let config = VideoRecorderConfig::new(WIDTH, HEIGHT, FPS).with_crf(crf);
        let mut recorder = VideoRecorder::new(&path, config).unwrap();
        if recorder.encoder() != "libx264" {
            eprintln!("skipping: {} has no crf", recorder.encoder());
            return;
        }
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
        "crf 18 ({}) should be much larger than crf 40 ({})",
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
            assert!(!cfg!(target_os = "macos"), "{error}");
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
                assert!(!cfg!(target_os = "macos"), "{error}");
                eprintln!("skipping: {error}");
                return;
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
    let config = VideoRecorderConfig::new(WIDTH, HEIGHT, FPS);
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
    let mut last = 0.0;
    let mut decoded = 0;
    while let Ok(frame) = decoder.decode_raw() {
        if let Some(pts) = frame.pts() {
            last = pts as f64 * time_base.numerator() as f64 / time_base.denominator() as f64;
        }
        decoded += 1;
    }
    assert_eq!(decoded, 4);
    assert!(
        (last - 29.0 / FPS).abs() < 1.5 / FPS,
        "last frame at {last}"
    );
}

#[test]
fn an_odd_size_loses_a_row_and_a_column() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("odd.mp4");
    let config = VideoRecorderConfig::new(65, 49, FPS);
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
    let error = VideoRecorder::new(&path, VideoRecorderConfig::new(WIDTH, HEIGHT, FPS))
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
        let Ok(mut recorder) = VideoRecorder::new(&path, config) else {
            continue;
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
