#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lyra_audio::{Engine, FetchResult, Fetcher, ReadSeek, State, TrackRef, spawn};

struct FileFetcher(PathBuf);

impl Fetcher for FileFetcher {
    fn open(&self, _track: &TrackRef) -> FetchResult<Box<dyn ReadSeek + Send>> {
        Ok(Box::new(std::fs::File::open(&self.0).unwrap()))
    }
}

fn engine_for(path: &Path) -> Option<Engine> {
    spawn(Arc::new(FileFetcher(path.to_path_buf())), Box::new(|_event| {})).ok()
}

fn track(ext: &str, duration_ms: u64) -> TrackRef {
    TrackRef {
        hash: "probe".to_owned(),
        url: "file://probe".to_owned(),
        duration_ms,
        ext: ext.to_owned(),
    }
}

fn write_sine_wav(path: &Path, seconds: u32) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 44_100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for i in 0..44_100 * seconds {
        let sample = ((i as f32 * 0.01).sin() * 12_000.0) as i16;
        writer.write_sample(sample).unwrap();
    }
    writer.finalize().unwrap();
}

#[test]
fn seek_moves_the_position_forward_and_backward() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sine.wav");
    write_sine_wav(&path, 20);
    let Some(engine) = engine_for(&path) else {
        return;
    };

    engine.play(track("wav", 20_000));
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(engine.snapshot().state, State::Playing);

    engine.seek(6_000);
    std::thread::sleep(Duration::from_millis(400));
    let forward = engine.snapshot().position_ms;
    assert!((6_000..7_500).contains(&forward), "前进定位后进度 {forward}");

    engine.seek(1_000);
    std::thread::sleep(Duration::from_millis(400));
    let backward = engine.snapshot().position_ms;
    assert!((1_000..3_000).contains(&backward), "回退定位后进度 {backward}");
}

#[test]
fn play_at_starts_from_the_requested_position() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sine.wav");
    write_sine_wav(&path, 20);
    let Some(engine) = engine_for(&path) else {
        return;
    };

    engine.play_at(track("wav", 20_000), 8_000);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(engine.snapshot().state, State::Playing);
    let position = engine.snapshot().position_ms;
    assert!(
        (8_000..10_000).contains(&position),
        "play_at 应从 8s 起播，实际 {position}"
    );
}

#[test]
fn seek_on_a_real_ogg_file_keeps_the_engine_alive() {
    let Ok(path) = std::env::var("LYRA_PROBE_OGG") else {
        return;
    };
    let Some(engine) = engine_for(Path::new(&path)) else {
        return;
    };

    engine.play(track("ogg", 100_000));
    std::thread::sleep(Duration::from_millis(800));
    for ms in [0_u64, 30_000, 60_000] {
        let started = Instant::now();
        engine.seek(ms);
        while started.elapsed() < Duration::from_secs(30) && engine.snapshot().position_ms < ms {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            engine.snapshot().position_ms >= ms,
            "定位 {ms} ms 未完成，进度 {}",
            engine.snapshot().position_ms
        );
    }
    assert_eq!(engine.snapshot().state, State::Playing);
}
