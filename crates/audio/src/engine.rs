use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, unbounded};
use ringbuf::traits::{Observer, Producer, Split};
use ringbuf::{HeapProd, HeapRb};

use crate::decoder::{DecodedChunk, Decoder};
use crate::output;
use crate::resample::Resampler;
use crate::ring::{map_channels_into, ring_capacity};
use crate::state::Shared;
use crate::{Error, Event, Fetcher, Snapshot, State, TrackRef};

const RING_MS: u32 = 200;

enum Command {
    Play(TrackRef),
    PlayAt(TrackRef, u64),
    Toggle,
    Seek(u64),
    Shutdown,
}

#[derive(Clone)]
pub struct Engine {
    inner: Arc<EngineInner>,
}

struct EngineInner {
    shared: Arc<Shared>,
    cmd_tx: Sender<Command>,
    _stream: cpal::Stream,
}

impl Drop for EngineInner {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(Command::Shutdown);
    }
}

impl Engine {
    pub fn play(&self, track: TrackRef) {
        self.send(Command::Play(track));
    }

    pub fn play_at(&self, track: TrackRef, position_ms: u64) {
        self.send(Command::PlayAt(track, position_ms));
    }

    pub fn toggle(&self) {
        self.send(Command::Toggle);
    }

    pub fn seek(&self, ms: u64) {
        self.send(Command::Seek(ms));
    }

    pub fn set_volume(&self, v: f32) {
        if !v.is_finite() {
            return;
        }
        self.inner.shared.set_volume(v.clamp(0.0, 1.0));
    }

    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let shared = &self.inner.shared;
        Snapshot {
            state: shared.state(),
            track: shared.track(),
            position_ms: shared.position_ms(),
            duration_ms: shared.duration_ms(),
            volume: shared.volume(),
        }
    }

    fn send(&self, cmd: Command) {
        if self.inner.cmd_tx.send(cmd).is_err() {
            self.inner.shared.set_state(State::Idle);
        }
    }
}

pub fn spawn(fetcher: Arc<dyn Fetcher>, events: Box<dyn Fn(Event) + Send + Sync>) -> Result<Engine, Error> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or(Error::NoOutputDevice)?;
    let supported = device
        .default_output_config()
        .map_err(|e| Error::OutputConfig(e.to_string()))?;

    let sample_rate = supported.sample_rate().0;
    let channels = usize::from(supported.channels());
    let sample_format = supported.sample_format();
    let stream_config = supported.config();

    let capacity = ring_capacity(sample_rate, channels, RING_MS);
    let ring = HeapRb::<f32>::new(capacity);
    let (prod, cons) = ring.split();

    let shared = Shared::new();
    let stream = output::build_stream(&device, &stream_config, sample_format, &shared, cons)?;
    output::start(&stream)?;

    let (cmd_tx, cmd_rx) = unbounded();
    let ctx = RunCtx {
        fetcher,
        events,
        cmd_rx,
        prod,
        shared: shared.clone(),
        sample_rate,
        channels,
    };
    thread::Builder::new()
        .name("lyra-audio".into())
        .spawn(move || Player::new(ctx).run())
        .map_err(|e| Error::SpawnThread(e.to_string()))?;

    Ok(Engine {
        inner: Arc::new(EngineInner {
            shared,
            cmd_tx,
            _stream: stream,
        }),
    })
}

struct RunCtx {
    fetcher: Arc<dyn Fetcher>,
    events: Box<dyn Fn(Event) + Send + Sync>,
    cmd_rx: Receiver<Command>,
    prod: HeapProd<f32>,
    shared: Arc<Shared>,
    sample_rate: u32,
    channels: usize,
}

struct Session {
    decoder: Decoder,
    chunk: DecodedChunk,
    track: TrackRef,
    resampler: Option<Resampler>,
    src_channels: usize,
    src_rate: u32,
    dst_channels: usize,
    dst_rate: u32,
    duration_ms: u64,
    resampler_delay_frames: u64,
    resampler_flushed: bool,
    pending: Vec<f32>,
    pending_off: usize,
    resample_buf: Vec<f32>,
    pushed_frames: u64,
}

impl Session {
    fn open(ctx: &RunCtx, track: &TrackRef) -> Result<Self, Error> {
        let reader = ctx.fetcher.open(track).map_err(|e| Error::Decode(e.to_string()))?;
        let decoder = Decoder::open(reader)?;
        let src_channels = decoder.channels();
        let src_rate = decoder.sample_rate();
        let resampler = if src_rate == ctx.sample_rate {
            None
        } else {
            Some(Resampler::new(src_rate, ctx.sample_rate, src_channels)?)
        };
        let resampler_delay_frames = resampler.as_ref().map_or(0, |r| r.output_delay_frames() as u64);
        Ok(Self {
            decoder,
            chunk: DecodedChunk::default(),
            track: track.clone(),
            resampler,
            src_channels,
            src_rate,
            dst_channels: ctx.channels,
            dst_rate: ctx.sample_rate,
            duration_ms: track.duration_ms,
            resampler_delay_frames,
            resampler_flushed: false,
            pending: Vec::new(),
            pending_off: 0,
            resample_buf: Vec::new(),
            pushed_frames: 0,
        })
    }

    fn stage(&mut self) -> Result<(), Error> {
        let channels = self.chunk.channels;
        let sample_rate = self.chunk.sample_rate;
        if channels != self.src_channels || sample_rate != self.src_rate {
            self.src_channels = channels;
            self.src_rate = sample_rate;
            self.resampler = if self.src_rate == self.dst_rate {
                None
            } else {
                Some(Resampler::new(self.src_rate, self.dst_rate, self.src_channels)?)
            };
            self.resampler_delay_frames = self.resampler.as_ref().map_or(0, |r| r.output_delay_frames() as u64);
        }
        if let Some(resampler) = &mut self.resampler {
            resampler.process_into(&self.chunk.samples, &mut self.resample_buf)?;
            map_channels_into(
                &self.resample_buf,
                self.src_channels,
                self.dst_channels,
                &mut self.pending,
            );
        } else {
            map_channels_into(
                &self.chunk.samples,
                self.src_channels,
                self.dst_channels,
                &mut self.pending,
            );
        }
        Ok(())
    }

    fn flush_resampler(&mut self) -> Result<(), Error> {
        if self.resampler_flushed {
            return Ok(());
        }
        self.resampler_flushed = true;
        let Some(resampler) = self.resampler.as_mut() else {
            return Ok(());
        };
        resampler.flush_into(&mut self.resample_buf)?;
        map_channels_into(
            &self.resample_buf,
            self.src_channels,
            self.dst_channels,
            &mut self.pending,
        );
        Ok(())
    }

    fn flush(&mut self, prod: &mut HeapProd<f32>) -> bool {
        let pushed = prod.push_slice(&self.pending[self.pending_off..]);
        self.pending_off += pushed;
        self.pushed_frames += (pushed / self.dst_channels) as u64;
        if self.pending_off >= self.pending.len() {
            self.pending.clear();
            self.pending_off = 0;
            true
        } else {
            false
        }
    }

    fn advance_to(&mut self, ms: u64) -> Result<(), Error> {
        let target = ms.saturating_mul(u64::from(self.decoder.sample_rate())) / 1000;
        let mut skipped = 0_u64;
        while skipped < target {
            if !self.decoder.next_chunk_into(&mut self.chunk)? {
                break;
            }
            skipped += (self.chunk.samples.len() / self.chunk.channels.max(1)) as u64;
        }
        Ok(())
    }

    fn position_ms(&self, prod: &HeapProd<f32>) -> u64 {
        if self.dst_rate == 0 {
            return 0;
        }
        let in_ring = (prod.occupied_len() / self.dst_channels) as u64;
        let played = self
            .pushed_frames
            .saturating_sub(in_ring)
            .saturating_sub(self.resampler_delay_frames);
        played * 1000 / u64::from(self.dst_rate)
    }
}

enum Pump {
    Progress,
    Full,
    Draining,
    Ended,
    Failed(String),
}

struct Player {
    ctx: RunCtx,
    state: State,
    session: Option<Session>,
    last_report: Instant,
}

impl Player {
    fn new(ctx: RunCtx) -> Self {
        Self {
            ctx,
            state: State::Idle,
            session: None,
            last_report: Instant::now(),
        }
    }

    fn run(mut self) {
        while self.tick() {}
    }

    fn tick(&mut self) -> bool {
        let busy = self.state == State::Playing && self.session.is_some();
        if busy {
            let mut latest_seek: Option<u64> = None;
            while let Ok(cmd) = self.ctx.cmd_rx.try_recv() {
                match cmd {
                    Command::Seek(ms) => latest_seek = Some(ms),
                    Command::Shutdown => return false,
                    other => {
                        if !self.handle(other) {
                            return false;
                        }
                    }
                }
            }
            if let Some(ms) = latest_seek {
                self.seek(ms);
            }
        } else {
            match self.ctx.cmd_rx.recv_timeout(Duration::from_millis(20)) {
                Ok(cmd) => {
                    if !self.handle(cmd) {
                        return false;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return false,
            }
        }

        if self.state == State::Playing {
            match self.pump() {
                Pump::Progress => thread::sleep(Duration::from_millis(1)),
                Pump::Full | Pump::Draining => thread::sleep(Duration::from_millis(5)),
                Pump::Ended => {
                    let mut waited = 0_u32;
                    while self.ctx.prod.occupied_len() > 0 && waited < 400 {
                        thread::sleep(Duration::from_millis(5));
                        waited += 1;
                    }
                    if self.ctx.prod.occupied_len() > 0 {
                        self.ctx.shared.request_flush();
                    }
                    let dur = self.session.as_ref().map_or(0, |s| s.duration_ms);
                    self.session = None;
                    self.ctx.shared.set_position(dur, dur);
                    self.emit(Event::Ended);
                    self.set_state(State::Idle);
                }
                Pump::Failed(message) => {
                    self.session = None;
                    self.emit(Event::Failed { message });
                    self.set_state(State::Idle);
                }
            }
        }

        self.report_position();
        true
    }

    fn handle(&mut self, cmd: Command) -> bool {
        match cmd {
            Command::Play(track) => self.start(&track, 0),
            Command::PlayAt(track, ms) => self.start(&track, ms),
            Command::Toggle => match self.state {
                State::Playing => self.set_state(State::Paused),
                State::Paused => self.set_state(State::Playing),
                _ => {}
            },
            Command::Seek(ms) => self.seek(ms),
            Command::Shutdown => return false,
        }
        true
    }

    fn start(&mut self, track: &TrackRef, position_ms: u64) {
        self.set_state(State::Loading);
        self.ctx.shared.set_track(track.clone());

        match Session::open(&self.ctx, track) {
            Ok(mut session) => {
                if position_ms > 0
                    && let Err(error) = session.advance_to(position_ms)
                {
                    self.session = None;
                    self.emit(Event::Failed {
                        message: format!("定位失败: {error}"),
                    });
                    self.set_state(State::Idle);
                    return;
                }
                if position_ms > 0 {
                    session.pushed_frames = position_ms.saturating_mul(u64::from(self.ctx.sample_rate)) / 1000;
                }
                self.session = Some(session);
                self.ctx.shared.set_position(position_ms, track.duration_ms);
                self.ctx.shared.request_flush();
                self.set_state(State::Playing);
            }
            Err(e) => {
                self.session = None;
                self.emit(Event::Failed { message: e.to_string() });
                self.set_state(State::Idle);
            }
        }
    }

    fn seek(&mut self, ms: u64) {
        let dst_rate = self.ctx.sample_rate;
        let Some(track) = self.session.as_ref().map(|session| session.track.clone()) else {
            return;
        };
        self.ctx.shared.request_flush();
        let mut session = match Session::open(&self.ctx, &track) {
            Ok(session) => session,
            Err(error) => {
                self.emit(Event::Failed {
                    message: format!("定位失败: {error}"),
                });
                return;
            }
        };
        if let Err(error) = session.advance_to(ms) {
            self.emit(Event::Failed {
                message: format!("定位失败: {error}"),
            });
            return;
        }
        session.pushed_frames = ms.saturating_mul(u64::from(dst_rate)) / 1000;
        self.session = Some(session);
        self.ctx.shared.set_position(ms, track.duration_ms);
    }

    fn pump(&mut self) -> Pump {
        if self.ctx.shared.flush_pending() {
            return Pump::Progress;
        }
        let Self { ctx, session, .. } = self;
        let Some(session) = session.as_mut() else {
            return Pump::Progress;
        };
        if !session.flush(&mut ctx.prod) {
            return Pump::Full;
        }
        match session.decoder.next_chunk_into(&mut session.chunk) {
            Ok(true) => {
                if let Err(e) = session.stage() {
                    return Pump::Failed(e.to_string());
                }
                session.flush(&mut ctx.prod);
                Pump::Progress
            }
            Ok(false) => {
                if let Err(e) = session.flush_resampler() {
                    return Pump::Failed(e.to_string());
                }
                if !session.flush(&mut ctx.prod) {
                    return Pump::Draining;
                }
                Pump::Ended
            }
            Err(e) => Pump::Failed(e.to_string()),
        }
    }

    fn emit(&self, event: Event) {
        (self.ctx.events)(event);
    }

    fn set_state(&mut self, state: State) {
        if self.state == state {
            return;
        }
        self.state = state;
        self.ctx.shared.set_state(state);
    }

    fn report_position(&mut self) {
        if self.last_report.elapsed() < Duration::from_millis(150) {
            return;
        }
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let position = session.position_ms(&self.ctx.prod);
        let duration = session.duration_ms;
        self.last_report = Instant::now();
        self.ctx.shared.set_position(position, duration);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]
    use super::*;

    #[test]
    fn spawn_smoke_skips_without_device() {
        if cpal::default_host().default_output_device().is_none() {
            return;
        }
        struct NoFetcher;
        impl Fetcher for NoFetcher {
            fn open(&self, _track: &TrackRef) -> crate::FetchResult<Box<dyn crate::ReadSeek + Send>> {
                Err(crate::FetchError::Message("测试不抓取".into()))
            }
        }

        let engine = spawn(Arc::new(NoFetcher), Box::new(|_event| {})).unwrap();
        let snap = engine.snapshot();
        assert_eq!(snap.state, State::Idle);
        assert!(snap.track.is_none());
    }

    #[test]
    fn a_non_finite_volume_is_ignored() {
        if cpal::default_host().default_output_device().is_none() {
            return;
        }
        struct NoFetcher;
        impl Fetcher for NoFetcher {
            fn open(&self, _track: &TrackRef) -> crate::FetchResult<Box<dyn crate::ReadSeek + Send>> {
                Err(crate::FetchError::Message("测试不抓取".into()))
            }
        }

        let engine = spawn(Arc::new(NoFetcher), Box::new(|_event| {})).unwrap();
        engine.set_volume(0.5);
        assert!((engine.snapshot().volume - 0.5).abs() < f32::EPSILON);
        engine.set_volume(f32::NAN);
        assert!(
            (engine.snapshot().volume - 0.5).abs() < f32::EPSILON,
            "NaN 音量必须被忽略，而不是写进引擎"
        );
    }
}
