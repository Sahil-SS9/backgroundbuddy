//! Microphone capture and WAV encoding.

use crate::backend::{Capture, Peek};
use crate::senses;
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

/// A 16-bit mono WAV from mono float samples.
pub fn encode_wav(samples: &[f32], sample_rate: u32) -> Result<Vec<u8>, String> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec).map_err(|e| e.to_string())?;
        for &sample in samples {
            writer
                .write_sample((sample.clamp(-1.0, 1.0) * 32767.0) as i16)
                .map_err(|e| e.to_string())?;
        }
        writer.finalize().map_err(|e| e.to_string())?;
    }
    Ok(cursor.into_inner())
}

/// How long a WAV file plays for, in milliseconds.
pub fn wav_duration_ms(wav: &[u8]) -> Option<u64> {
    let reader = hound::WavReader::new(Cursor::new(wav)).ok()?;
    let spec = reader.spec();
    let frames = reader.len() as u64 / u64::from(spec.channels.max(1));
    Some(frames * 1000 / u64::from(spec.sample_rate.max(1)))
}

/// The loudest sample in a 16-bit WAV as a fraction of full scale (0.0-1.0).
pub fn wav_peak(wav: &[u8]) -> Option<f32> {
    let mut reader = hound::WavReader::new(Cursor::new(wav)).ok()?;
    let mut peak: i32 = 0;
    for v in reader.samples::<i16>().flatten() {
        peak = peak.max(i32::from(v).abs());
    }
    Some(peak as f32 / 32767.0)
}

/// Below this share of full scale a recording is digital silence: a muted or blocked mic.
const SILENT_PEAK: f32 = 0.005;
/// Speech recognition works at this rate, so more would only take longer to send.
pub const SPEECH_RATE: u32 = 16_000;

/// What a recording holds, judged from its loudness alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// Nothing at all: the microphone is muted or blocked.
    Silent,
    /// A room, but nobody speaking. Speech models make up words from this ("Thank you.").
    Room,
    Speech,
}

/// Is there anything worth sending to a speech model? When in doubt it is speech:
/// losing words is worse than one needless request.
/// Was somebody already talking when the recording began? Then the first words are missing.
pub fn starts_in_the_middle(wav: &[u8]) -> bool {
    let Ok(mut reader) = hound::WavReader::new(Cursor::new(wav)) else {
        return false;
    };
    let frame = (reader.spec().sample_rate as usize * 40 / 1000).max(1);
    let samples: Vec<f32> = reader
        .samples::<i16>()
        .flatten()
        .map(|s| f32::from(s) / 32768.0)
        .collect();
    let rms = |part: &[f32]| (part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32).sqrt();
    let levels: Vec<f32> = samples.chunks(frame).map(rms).collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    let Some(voice) = sorted.get(sorted.len() * 8 / 10) else {
        return false;
    };
    // two moments in a row: a click at the start is no voice
    let begin = levels.iter().take(2).copied().fold(f32::MAX, f32::min);
    begin > (voice * 0.3).max(0.004)
}

pub fn listen_for_speech(wav: &[u8]) -> Sound {
    let Ok(mut reader) = hound::WavReader::new(Cursor::new(wav)) else {
        return Sound::Speech;
    };
    let rate = reader.spec().sample_rate.max(1) as usize;
    let samples: Vec<f32> = reader
        .samples::<i16>()
        .flatten()
        .map(|s| f32::from(s) / 32768.0)
        .collect();
    let peak = samples.iter().fold(0.0f32, |p, s| p.max(s.abs()));
    if peak < SILENT_PEAK {
        return Sound::Silent;
    }
    let rms = |part: &[f32]| (part.iter().map(|s| s * s).sum::<f32>() / part.len() as f32).sqrt();
    if rms(&samples) >= 0.01 {
        return Sound::Speech;
    }
    // 32 ms at a time: a voice stands out from the quietest moments of the recording
    let frame = (rate * 32 / 1000).max(1);
    let levels: Vec<f32> = samples.chunks(frame).map(rms).collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    let ambient = sorted[sorted.len() / 8];
    let loud = levels
        .iter()
        .filter(|l| **l > (2.0 * ambient).max(0.004))
        .count();
    if loud >= 3 {
        Sound::Speech
    } else {
        Sound::Room
    }
}

/// Brings a recording down to `SPEECH_RATE` (never up), without folding high tones back in.
pub fn for_speech(mono: Vec<f32>, rate: u32) -> (Vec<f32>, u32) {
    if rate <= SPEECH_RATE || mono.is_empty() {
        return (mono, rate);
    }
    // Every output sample needs a weighted sum of its neighbours. The weights repeat after a
    // few samples (at once for 48 kHz), so they are worked out only once.
    let shared = gcd(rate, SPEECH_RATE);
    let (up, down) = ((SPEECH_RATE / shared) as usize, (rate / shared) as usize);
    let step = down as f64 / up as f64;
    let reach = (16.0 * step).ceil() as isize; // sixteen zero crossings to each side
    let tables: Vec<Vec<f32>> = (0..up)
        .map(|phase| {
            let offset = (phase * down % up) as f64 / up as f64;
            let weights: Vec<f64> = (-reach..=reach)
                .map(|n| {
                    let x = (n as f64 - offset) / step;
                    if x.abs() >= 16.0 {
                        return 0.0;
                    }
                    let turn = std::f64::consts::PI * x;
                    let sinc = if x.abs() < 1e-9 {
                        1.0
                    } else {
                        turn.sin() / turn
                    };
                    sinc * (0.5 + 0.5 * (turn / 16.0).cos())
                })
                .collect();
            let sum: f64 = weights.iter().sum();
            weights.iter().map(|w| (w / sum) as f32).collect()
        })
        .collect();
    let out = (0..mono.len() * up / down)
        .map(|i| {
            let first = (i * down / up) as isize - reach;
            let table = &tables[i % up];
            let skip = (-first).max(0) as usize; // before the recording there is silence
            let from = first.max(0) as usize;
            table[skip..]
                .iter()
                .zip(&mono[from.min(mono.len())..])
                .map(|(w, s)| w * s)
                .sum()
        })
        .collect();
    (out, SPEECH_RATE)
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Average the channels into one, so mono and stereo microphones sound the same.
pub fn to_mono(interleaved: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return interleaved.to_vec();
    }
    interleaved
        .chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / frame.len() as f32)
        .collect()
}

/// A microphone can need more than half a second to wake up, and what is said by then is lost. So
/// it stays open for a while after it was used. What it hears in that time is not kept.
const STAYS_OPEN: Duration = Duration::from_secs(600);

enum Ask {
    /// Answered once sound comes in. If it is dropped instead, the microphone has to be opened anew.
    Start(mpsc::Sender<()>),
    Stop(mpsc::Sender<Result<Vec<u8>, String>>),
    /// What was recorded so far. It goes on.
    Peek(mpsc::Sender<Result<Vec<u8>, String>>),
    /// Is it still there?
    Ping,
}

/// A sharp sound that was heard while nobody talked: the sound around it, one channel.
pub struct Sharp {
    pub sound: Vec<f32>,
    pub rate: u32,
    pub at: Instant,
}

/// Whoever wants to know about sharp sounds. While there is somebody, the microphone stays open.
static WATCHER: Mutex<Option<mpsc::Sender<Sharp>>> = Mutex::new(None);

fn is_watched() -> bool {
    WATCHER.lock().unwrap().is_some()
}

/// Watches for sharp sounds from now on, or no more.
pub fn watch_for_sharp_sounds(watcher: Option<mpsc::Sender<Sharp>>) {
    let on = watcher.is_some();
    let was = std::mem::replace(&mut *WATCHER.lock().unwrap(), watcher).is_some();
    if !on || was {
        return;
    }
    keep();
}

/// Is the microphone to stay open all the time, so that no first word is lost?
static READY: AtomicBool = AtomicBool::new(false);
/// He has switched that off: whoever holds the microphone lets go of it.
static LET_GO: AtomicBool = AtomicBool::new(false);
/// Somebody looks after it already.
static KEPT: AtomicBool = AtomicBool::new(false);

/// The room is listened to from now on, so the microphone has to be open.
pub fn open_for_the_room() {
    if is_wanted() {
        keep();
    }
}

pub fn stay_ready(on: bool) {
    if READY.swap(on, Ordering::SeqCst) != on {
        crate::logging::note(if on {
            "the microphone stays ready"
        } else {
            "the microphone closes when it is not used"
        });
        LET_GO.store(!on, Ordering::SeqCst);
        if on {
            keep();
        }
    }
}

fn is_wanted() -> bool {
    is_watched() || READY.load(Ordering::SeqCst) || crate::room::is_on()
}

fn keep() {
    if KEPT.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(|| {
        let mut told = false;
        // opened again when it is gone: it may have been pulled out
        while is_wanted() {
            if let Err(e) = keep_open()
                && !std::mem::replace(&mut told, true)
            {
                crate::logging::note(&format!("the microphone cannot stay open: {e}"));
            }
            thread::sleep(Duration::from_secs(3));
        }
        KEPT.store(false, Ordering::SeqCst);
        // it may have been wanted again in this very moment
        if is_wanted() {
            keep();
        }
    });
}

fn keep_open() -> Result<(), String> {
    if std::env::var_os("BB_ROOM_FILE").is_some() {
        return pretend_to_be_a_room();
    }
    if std::env::var_os("BB_AUDIO_FILE").is_some() {
        return pretend_to_watch();
    }
    let mut open = OPEN.lock().unwrap();
    if open.as_ref().is_some_and(|m| m.send(Ask::Ping).is_ok()) {
        return Ok(());
    }
    let mic = open_mic(true)?;
    let _ = mic.send(Ask::Stop(mpsc::channel().0));
    *open = Some(mic);
    Ok(())
}

/// Rehearsal: a quiet room, in which BB_ROOM_FILE is heard each time that this file appears.
fn pretend_to_be_a_room() -> Result<(), String> {
    let file = std::env::var("BB_ROOM_FILE").unwrap_or_default();
    let quiet = |i: usize| ((i * 7919 % 101) as f32 / 101.0 - 0.5) * 0.002;
    let room: Vec<f32> = (0..160).map(quiet).collect();
    while is_wanted() {
        let mut sound = Vec::new();
        if let Ok(wav) = std::fs::read(&file) {
            let _ = std::fs::remove_file(&file);
            let mut reader = hound::WavReader::new(Cursor::new(wav)).map_err(|e| e.to_string())?;
            let all = reader.samples::<i16>().flatten();
            sound = all.map(|s| f32::from(s) / 32768.0).collect();
        }
        for chunk in sound.chunks(160).chain([&room[..]]) {
            crate::room::hear(chunk, 1, SPEECH_RATE);
            thread::sleep(Duration::from_millis(10));
        }
    }
    Ok(())
}

/// Rehearsal: the sounds of BB_SHARP_FILE are heard each time that this file appears.
fn pretend_to_watch() -> Result<(), String> {
    let Ok(file) = std::env::var("BB_SHARP_FILE") else {
        return Ok(());
    };
    while is_watched() {
        if let Ok(wav) = std::fs::read(&file) {
            let _ = std::fs::remove_file(&file);
            let mut reader = hound::WavReader::new(Cursor::new(wav)).map_err(|e| e.to_string())?;
            let rate = reader.spec().sample_rate;
            let sound = reader.samples::<i16>().flatten();
            let sound: Vec<f32> = sound.map(|s| f32::from(s) / 32768.0).collect();
            let mut watch = senses::Watch::new(rate);
            for chunk in sound.chunks(rate as usize / 100) {
                hand_on(watch.hear(chunk, 1), rate);
                thread::sleep(Duration::from_millis(10));
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn hand_on(sound: Option<Vec<f32>>, rate: u32) {
    let Some(sound) = sound else { return };
    let at = Instant::now()
        .checked_sub(Duration::from_millis(350))
        .unwrap_or_else(Instant::now);
    if let Some(watcher) = &*WATCHER.lock().unwrap() {
        let _ = watcher.send(Sharp { sound, rate, at });
    }
}

/// The microphone that is open, recording or not.
static OPEN: Mutex<Option<mpsc::Sender<Ask>>> = Mutex::new(None);

struct MicCapture(mpsc::Sender<Ask>);

impl Capture for MicCapture {
    fn stop(self: Box<Self>) -> Result<Vec<u8>, String> {
        let (tx, rx) = mpsc::channel();
        let _ = self.0.send(Ask::Stop(tx));
        rx.recv()
            .unwrap_or_else(|_| Err("the microphone thread stopped unexpectedly".into()))
    }

    fn peek(&self) -> Option<Peek> {
        let mic = Mutex::new(self.0.clone());
        Some(Arc::new(move || {
            let (tx, rx) = mpsc::channel();
            mic.lock().unwrap().send(Ask::Peek(tx)).ok()?;
            rx.recv_timeout(Duration::from_secs(1)).ok()?.ok()
        }))
    }
}

/// Whoever forgets to stop does not leave it recording.
impl Drop for MicCapture {
    fn drop(&mut self) {
        let _ = self.0.send(Ask::Stop(mpsc::channel().0));
    }
}

/// How loud it is right now, as the bits of an f32 from 0 to 1.
static LOUDNESS: AtomicU32 = AtomicU32::new(0);

pub fn loudness() -> f32 {
    f32::from_bits(LOUDNESS.load(Ordering::Relaxed))
}

pub fn set_loudness(level: f32) {
    LOUDNESS.store(level.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

/// Speech is quiet in numbers: a normal voice should fill most of the picture.
pub fn loudness_of(chunk: &[f32]) -> f32 {
    if chunk.is_empty() {
        return 0.0;
    }
    let power = chunk.iter().map(|s| s * s).sum::<f32>() / chunk.len() as f32;
    (power.sqrt() * 7.0).min(1.0)
}

/// Notices that somebody has stopped talking, for when no key is held. It is told how loud it
/// is, again and again, and learns two things by itself: how loud the room is (what is left in
/// the short gaps between two syllables), and how loud this voice is. Somebody else who talks
/// further away is quieter, and does not keep it listening.
#[derive(Debug, Default)]
pub struct Pause {
    lately: std::collections::VecDeque<f32>,
    voice: f32,
    talked: u32,
    /// For how long it has been much quieter than the voice, and for how long just quieter.
    quiet: u32,
    lower: u32,
    all: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// Somebody talked and has stopped.
    Finished,
    /// Nobody said anything.
    Nothing,
}

impl Pause {
    /// A pause for breath or for thinking is shorter than this.
    const STOPPED_MS: u32 = 1300;
    const NOBODY_MS: u32 = 7000;
    /// A click of the mouse is shorter than a word, and stands alone.
    const WORD_MS: u32 = 180;
    const ALONE_MS: u32 = 320;
    const ROOM_MS: u32 = 1500;
    /// He may have finished: from here on the words are worked out already.
    const MAYBE_MS: u32 = 400;
    /// Under a quarter of his own loudness it is not him any more. Up to a half it may be, so
    /// that takes longer.
    const MUCH_QUIETER: f32 = 0.25;
    const QUIETER: f32 = 0.55;
    const LOWER_MS: u32 = 2600;
    /// With a television in the room it would never be quiet.
    const LONGEST_MS: u32 = 60_000;

    pub fn hear(&mut self, level: f32, ms: u32) -> Option<Heard> {
        self.all += ms;
        self.lately.push_back(level);
        if self.lately.len() as u32 * ms > Self::ROOM_MS {
            self.lately.pop_front();
        }
        let room = self.lately.iter().copied().fold(f32::MAX, f32::min);
        // a click is loud, but it does not last
        let lasting = self.lately.iter().rev().take(3).sum::<f32>() / 3.0;
        self.voice = (self.voice * 0.9985).max(lasting);
        let sound = (room * 2.2).max(0.05);
        self.lower = if level > sound.max(self.voice * Self::QUIETER) {
            0
        } else {
            self.lower + ms
        };
        if level > sound.max(self.voice * Self::MUCH_QUIETER) {
            self.talked += ms;
            self.quiet = 0;
        } else {
            self.quiet += ms;
            if self.talked < Self::WORD_MS && self.quiet >= Self::ALONE_MS {
                self.talked = 0;
            }
        }
        let stopped = self.quiet >= Self::STOPPED_MS
            || self.lower >= Self::LOWER_MS
            || self.all >= Self::LONGEST_MS;
        if self.talked >= Self::WORD_MS && stopped {
            return Some(Heard::Finished);
        }
        (self.talked < Self::WORD_MS && self.all >= Self::NOBODY_MS).then_some(Heard::Nothing)
    }

    /// Has he perhaps finished?
    pub fn maybe(&self) -> bool {
        self.talked >= Self::WORD_MS && self.quiet >= Self::MAYBE_MS
    }
}

/// Longer than anybody dictates; a key that got stuck must not fill the memory.
const MOST_SECONDS: usize = 15 * 60;

/// Takes what the microphone gives.
struct Ear {
    /// None: only the loudness is wanted, and not one sample is kept.
    samples: Option<Mutex<Vec<f32>>>,
    /// Somebody is talking to it. Otherwise it is only open.
    on: AtomicBool,
    live: AtomicBool,
    most: usize,
    channels: usize,
    rate: u32,
    watch: Mutex<senses::Watch>,
}

impl Ear {
    fn take(&self, chunk: &[f32]) {
        self.live.store(true, Ordering::Relaxed);
        if !self.on.load(Ordering::Relaxed) {
            if is_watched() {
                let sound = self.watch.lock().unwrap().hear(chunk, self.channels);
                hand_on(sound, self.rate);
            }
            crate::room::hear(chunk, self.channels, self.rate);
            return;
        }
        set_loudness(loudness_of(chunk));
        if let Some(samples) = &self.samples {
            let mut samples = samples.lock().unwrap();
            if samples.len() < self.most {
                samples.extend_from_slice(chunk);
            }
        }
    }

    /// Waits until sound comes in from now on.
    fn wakes(&self, within: Duration) -> bool {
        self.live.store(false, Ordering::Relaxed);
        let until = Instant::now() + within;
        while !self.live.load(Ordering::Relaxed) {
            if Instant::now() > until {
                return false;
            }
            thread::sleep(Duration::from_millis(5));
        }
        true
    }

    /// Records and stops as often as it is asked, until nobody has asked for a while.
    fn serve(
        &self,
        asks: &mpsc::Receiver<Ask>,
        stays_open: Duration,
        still_the_one: impl Fn() -> bool,
        finish: impl Fn(Vec<f32>) -> Result<Vec<u8>, String>,
    ) {
        while let Ok(ask) = asks.recv() {
            if let Ask::Peek(reply) = &ask {
                let samples = self.samples.as_ref().map(|s| s.lock().unwrap().clone());
                let _ = reply.send(samples.map_or(Ok(Vec::new()), &finish));
            }
            let Ask::Stop(reply) = ask else { continue };
            self.on.store(false, Ordering::Relaxed);
            set_loudness(0.0);
            let samples = self.samples.as_ref();
            let data = samples.map(|s| std::mem::take(&mut *s.lock().unwrap()));
            let _ = reply.send(data.map_or(Ok(Vec::new()), &finish));
            let idle = Instant::now();
            let started = loop {
                match asks.recv_timeout(stays_open.min(Duration::from_secs(5))) {
                    Ok(Ask::Start(started)) => break started,
                    Ok(Ask::Stop(_) | Ask::Ping | Ask::Peek(_)) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    Err(mpsc::RecvTimeoutError::Timeout) if is_wanted() => {
                        if !still_the_one() || !self.wakes(Duration::from_millis(300)) {
                            return;
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Timeout)
                        if idle.elapsed() >= stays_open || LET_GO.swap(false, Ordering::SeqCst) =>
                    {
                        return;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            };
            // another one may have been plugged in, or this one pulled out
            if !still_the_one() || !self.wakes(Duration::from_millis(300)) {
                return;
            }
            self.on.store(true, Ordering::Relaxed);
            crate::logging::note("listening at once, the microphone was still open");
            let _ = started.send(());
        }
    }
}

/// Starts recording from the default microphone and returns once sound comes in.
pub fn start_mic() -> Result<Box<dyn Capture>, String> {
    let mut open = OPEN.lock().unwrap();
    if let Some(mic) = open.take() {
        let (tx, rx) = mpsc::channel();
        if mic.send(Ask::Start(tx)).is_ok() && rx.recv().is_ok() {
            *open = Some(mic.clone());
            return Ok(Box::new(MicCapture(mic)));
        }
    }
    let mic = open_mic(true)?;
    *open = Some(mic.clone());
    Ok(Box::new(MicCapture(mic)))
}

/// Only measures how loud it is. Nothing is recorded.
pub fn start_meter() -> Result<Box<dyn Capture>, String> {
    Ok(Box::new(MicCapture(open_mic(false)?)))
}

fn open_mic(record: bool) -> Result<mpsc::Sender<Ask>, String> {
    let (ready_tx, ready_rx) = mpsc::channel::<()>();
    let (ask, asks) = mpsc::channel::<Ask>();
    let join = thread::spawn(move || -> Result<(), String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| "no microphone was found".to_string())?;
        let supported = device
            .default_input_config()
            .map_err(|e| format!("the microphone could not be opened: {e}"))?;
        let sample_rate = supported.sample_rate();
        let channels = supported.channels() as usize;
        crate::logging::note(&format!(
            "microphone: {} ({} Hz, {} ch, {:?})",
            device,
            sample_rate,
            channels,
            supported.sample_format()
        ));
        let ear = Arc::new(Ear {
            samples: record.then(Mutex::default),
            on: AtomicBool::new(true),
            live: AtomicBool::new(false),
            most: MOST_SECONDS * sample_rate as usize * channels,
            channels,
            rate: sample_rate,
            watch: Mutex::new(senses::Watch::new(sample_rate)),
        });
        let opened = std::time::Instant::now();
        let on_error = move |e| {
            let after = opened.elapsed().as_millis();
            crate::logging::note(&format!("microphone, {after} ms after opening: {e}"));
        };
        let config: cpal::StreamConfig = supported.into();
        let hears = ear.clone();
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(
                config,
                move |data: &[f32], _: &cpal::InputCallbackInfo| hears.take(data),
                on_error,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_input_stream(
                config,
                move |data: &[i16], _: &cpal::InputCallbackInfo| {
                    let data: Vec<f32> = data.iter().map(|&s| f32::from(s) / 32768.0).collect();
                    hears.take(&data);
                },
                on_error,
                None,
            ),
            cpal::SampleFormat::U16 => device.build_input_stream(
                config,
                move |data: &[u16], _: &cpal::InputCallbackInfo| {
                    let level = |&s: &u16| (f32::from(s) - 32768.0) / 32768.0;
                    hears.take(&data.iter().map(level).collect::<Vec<f32>>());
                },
                on_error,
                None,
            ),
            other => return Err(format!("unsupported microphone format: {other:?}")),
        }
        .map_err(|e| format!("the microphone could not start: {e}"))?;
        stream
            .play()
            .map_err(|e| format!("the microphone could not start: {e}"))?;
        // Opened is not listening: some microphones need a while until the first sound comes.
        // Whoever is told "Listening" starts talking, so that has to wait for it.
        ear.wakes(Duration::from_millis(1500));
        crate::logging::note(&format!(
            "listening after {} ms",
            opened.elapsed().as_millis()
        ));
        let _ = ready_tx.send(());
        let name = device.to_string();
        let same = || {
            host.default_input_device()
                .is_some_and(|d| d.to_string() == name)
        };
        let stays_open = if record { STAYS_OPEN } else { Duration::ZERO };
        ear.serve(&asks, stays_open, same, |data| {
            let (mono, rate) = for_speech(to_mono(&data, channels), sample_rate);
            encode_wav(&mono, rate)
        });
        drop(stream);
        Ok(())
    });
    if ready_rx.recv().is_err() {
        // it ended before it was ready, so it knows why
        return Err(match join.join() {
            Ok(Err(why)) => why,
            _ => "the microphone could not start".into(),
        });
    }
    Ok(ask)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_roundtrip_and_duration() {
        let samples: Vec<f32> = (0..16_000)
            .map(|i| (i as f32 / 16_000.0).sin() * 0.5)
            .collect();
        let wav = encode_wav(&samples, 16_000).unwrap();
        assert_eq!(wav_duration_ms(&wav), Some(1000));
        let reader = hound::WavReader::new(Cursor::new(&wav)).unwrap();
        assert_eq!(reader.spec().channels, 1);
        assert_eq!(reader.spec().sample_rate, 16_000);
    }

    #[test]
    fn short_audio_reports_short_duration() {
        let wav = encode_wav(&vec![0.0; 1600], 16_000).unwrap();
        assert_eq!(wav_duration_ms(&wav), Some(100));
    }

    fn tone(hz: f32, level: f32, rate: u32, ms: u32) -> Vec<f32> {
        (0..rate * ms / 1000)
            .map(|i| (i as f32 * hz * std::f32::consts::TAU / rate as f32).sin() * level)
            .collect()
    }

    /// Noise that is the same on every run.
    fn hiss(level: f32, count: usize) -> Vec<f32> {
        let mut seed = 7u32;
        (0..count)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed as f32 / u32::MAX as f32 * 2.0 - 1.0) * level
            })
            .collect()
    }

    fn heard(samples: &[f32]) -> Sound {
        listen_for_speech(&encode_wav(samples, 16_000).unwrap())
    }

    /// From his first try with 0.5.0: the microphone took 1.5 s, and "open up BBC News" arrived as
    /// something else.
    #[test]
    fn a_beginning_that_was_missed_is_noticed() {
        let wav = |quiet_ms: usize| {
            let quiet = (0..quiet_ms * 16).map(|i| ((i * 7919 % 13) as f32 - 6.0) * 0.0002);
            let voice = (0..24_000).map(|i| (i as f32 / 9.0).sin() * 0.1);
            encode_wav(&quiet.chain(voice).collect::<Vec<_>>(), 16_000).unwrap()
        };
        assert!(starts_in_the_middle(&wav(0)));
        assert!(!starts_in_the_middle(&wav(120)));
        assert!(!starts_in_the_middle(&wav(600)));
        assert!(!starts_in_the_middle(&[]));
    }

    #[test]
    fn a_muted_microphone_and_an_empty_room_are_no_speech() {
        assert_eq!(heard(&vec![0.0; 32_000]), Sound::Silent);
        assert_eq!(heard(&hiss(0.002, 32_000)), Sound::Silent);
        assert_eq!(heard(&hiss(0.012, 32_000)), Sound::Room);
    }

    #[test]
    fn a_voice_counts_even_when_it_is_soft_or_short() {
        assert_eq!(heard(&tone(180.0, 0.13, 16_000, 1500)), Sound::Speech);
        // one soft word in a quiet room
        let mut samples = hiss(0.003, 32_000);
        for (i, s) in tone(180.0, 0.03, 16_000, 250).into_iter().enumerate() {
            samples[12_000 + i] += s;
        }
        assert_eq!(heard(&samples), Sound::Speech);
        // talking all the way through leaves no quiet moment to compare with
        assert_eq!(heard(&hiss(0.08, 32_000)), Sound::Speech);
    }

    #[test]
    fn unreadable_audio_is_never_thrown_away() {
        assert_eq!(listen_for_speech(b"not a wav"), Sound::Speech);
    }

    #[test]
    fn a_recording_shrinks_to_what_speech_needs() {
        let level = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
        for rate in [48_000, 44_100] {
            let voice = tone(300.0, 0.5, rate, 1000);
            let before = level(&voice);
            let (small, now) = for_speech(voice, rate);
            assert_eq!(now, 16_000);
            assert!((small.len() as i64 - 16_000).abs() <= 1, "{}", small.len());
            assert!((level(&small) - before).abs() < 0.01);
            // a tone that 16 kHz cannot hold must vanish, not come back as another one
            let (gone, _) = for_speech(tone(12_000.0, 0.5, rate, 1000), rate);
            assert!(level(&gone) < 0.01, "{}", level(&gone));
        }
        let (same, rate) = for_speech(vec![0.1, 0.2], 16_000);
        assert_eq!((same, rate), (vec![0.1, 0.2], 16_000));
    }

    #[test]
    fn shrinking_a_recording_takes_no_time_worth_noticing() {
        for rate in [48_000, 44_100] {
            let long = tone(300.0, 0.5, rate, 10_000);
            let start = std::time::Instant::now();
            let _ = for_speech(long, rate);
            // unoptimised; it was several seconds before the weights were kept
            assert!(start.elapsed().as_millis() < 900, "{:?}", start.elapsed());
        }
    }

    #[test]
    fn a_normal_voice_fills_the_picture_and_a_quiet_room_does_not() {
        assert_eq!(loudness_of(&[]), 0.0);
        assert!(loudness_of(&hiss(0.004, 480)) < 0.05);
        let voice = loudness_of(&tone(180.0, 0.13, 48_000, 30));
        assert!((0.4..0.95).contains(&voice), "{voice}");
        assert_eq!(loudness_of(&[1.0; 100]), 1.0);
    }

    #[test]
    fn the_meter_keeps_nothing_and_a_recording_has_an_end() {
        let ear = |samples, most| Ear {
            samples,
            on: AtomicBool::new(true),
            live: AtomicBool::new(false),
            most,
            channels: 1,
            rate: 16_000,
            watch: Mutex::new(senses::Watch::new(16_000)),
        };
        let meter = ear(None, 0);
        meter.take(&[0.5; 480]);
        assert!(meter.samples.is_none() && meter.live.load(Ordering::Relaxed));
        let recording = ear(Some(Mutex::default()), 1000);
        for _ in 0..50 {
            recording.take(&[0.5; 480]);
        }
        assert_eq!(recording.samples.unwrap().lock().unwrap().len(), 1440);
        set_loudness(0.0);
    }

    /// Plays "talk, pause, talk ..." and says when it was taken for the end, in ms.
    fn ends(parts: &[(f32, u32)]) -> (Option<Heard>, u32) {
        let (mut pause, mut now) = (Pause::default(), 0);
        for (level, ms) in parts {
            for i in 0..ms / 40 {
                now += 40;
                // a voice goes up and down all the time
                let level = if *level > 0.1 && i % 5 == 4 {
                    0.04
                } else {
                    *level
                };
                if let Some(heard) = pause.hear(level, 40) {
                    return (Some(heard), now);
                }
            }
        }
        (None, now)
    }

    #[test]
    fn it_waits_for_the_end_and_not_for_a_breath() {
        // the level of the owner's laptop: a peak of 13 to 19 percent is about 0.18 here
        let sentence = [
            (0.02, 600),
            (0.18, 1500),
            (0.02, 900),
            (0.2, 2000),
            (0.02, 3000),
        ];
        let (heard, at) = ends(&sentence);
        assert_eq!(heard, Some(Heard::Finished));
        assert!((6200..=6800).contains(&at), "after the second part: {at}");
        // a loud fan in the room
        let fan = [(0.07, 1500), (0.3, 2000), (0.07, 3000)];
        assert_eq!(ends(&fan).0, Some(Heard::Finished));
        // a click is no word, and nobody talking has an end as well
        let click = [(0.02, 1000), (0.5, 80), (0.02, 9000)];
        assert_eq!(ends(&click), (Some(Heard::Nothing), 7000));
        assert_eq!(
            ends(&[(0.18, 9000)]).0,
            None,
            "never in the middle of a sentence"
        );
        // somebody else goes on talking further away
        let room = [(0.02, 600), (0.3, 2000), (0.12, 9000)];
        let (heard, at) = ends(&room);
        assert_eq!(heard, Some(Heard::Finished));
        assert!((4600..=5600).contains(&at), "{at}");
        // a television that is never quiet does not keep it listening for ever
        assert_eq!(ends(&[(0.18, 90_000)]), (Some(Heard::Finished), 60_000));
    }

    /// Real recordings, as loud as given in percent and with the noise of a room:
    /// BB_WAVS=a.wav:b.wav BB_PEAK=13 cargo test the_end_of_real_speech -- --ignored --nocapture
    /// BB_BACK=c.wav lets somebody else talk on in the room, BB_BACK_PEAK percent loud.
    #[test]
    #[ignore = "needs recordings"]
    fn the_end_of_real_speech() {
        let peak: f32 = std::env::var("BB_PEAK").unwrap().parse().unwrap();
        for file in std::env::var("BB_WAVS").unwrap().split(':') {
            let mut reader = hound::WavReader::open(file).unwrap();
            let rate = reader.spec().sample_rate as usize * reader.spec().channels as usize;
            let mut sound: Vec<f32> = reader
                .samples::<i16>()
                .map(|s| f32::from(s.unwrap()) / 32768.0)
                .collect();
            let most = sound.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            let mut seed = 7u32;
            let length = sound.len() * 1000 / rate;
            let back = std::env::var("BB_BACK").ok().map(|file| {
                let mut reader = hound::WavReader::open(file).unwrap();
                let back: Vec<f32> = reader
                    .samples::<i16>()
                    .map(|s| f32::from(s.unwrap()) / 32768.0)
                    .collect();
                let most = back.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                let percent: f32 = std::env::var("BB_BACK_PEAK").unwrap().parse().unwrap();
                (back, percent / 100.0 / most)
            });
            sound.extend(vec![0.0; rate * if back.is_some() { 12 } else { 3 }]);
            for (i, s) in sound.iter_mut().enumerate() {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (seed >> 16) as f32 / 65536.0 - 0.5;
                *s = *s / most * peak / 100.0 + noise * 0.006;
                if let Some((back, gain)) = &back {
                    *s += back[i % back.len()] * gain;
                }
            }
            let mut pause = Pause::default();
            let end = sound
                .chunks(rate / 25)
                .position(|c| pause.hear(loudness_of(c), 40).is_some());
            println!(
                "{file}: {length} ms long, taken for the end at {:?} ms",
                end.map(|i| (i + 1) * 40)
            );
        }
    }

    /// Talks into an open microphone twice, and in between when nobody asked it to listen.
    #[test]
    fn a_microphone_that_stays_open_keeps_only_what_is_meant_for_it() {
        let ear = Arc::new(Ear {
            samples: Some(Mutex::default()),
            on: AtomicBool::new(true),
            live: AtomicBool::new(false),
            most: 1000,
            channels: 1,
            rate: 16_000,
            watch: Mutex::new(senses::Watch::new(16_000)),
        });
        let (ask, asks) = mpsc::channel();
        let (serving, plugged) = (ear.clone(), Arc::new(AtomicBool::new(true)));
        let same = plugged.clone();
        let server = thread::spawn(move || {
            let finish = |data: Vec<f32>| Ok(data.iter().map(|s| (s * 10.0) as u8).collect());
            let same = || same.load(Ordering::Relaxed);
            serving.serve(&asks, Duration::from_secs(5), same, finish);
        });
        let stop = || {
            let (tx, rx) = mpsc::channel();
            ask.send(Ask::Stop(tx)).unwrap();
            rx.recv().unwrap().unwrap()
        };
        let start = || {
            let (tx, rx) = mpsc::channel();
            ask.send(Ask::Start(tx)).unwrap();
            loop {
                ear.take(&[0.9]); // the room, all the time
                match rx.recv_timeout(Duration::from_millis(10)) {
                    Ok(()) => return true,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => return false,
                }
            }
        };
        ear.take(&[0.1, 0.2]);
        assert_eq!(stop(), [1, 2]);
        ear.take(&[0.5, 0.5]);
        assert!(start());
        ear.take(&[0.3]);
        assert_eq!(stop(), [3], "nothing from the time in between");
        plugged.store(false, Ordering::Relaxed);
        assert!(!start(), "another microphone has to be opened anew");
        server.join().unwrap();
    }

    #[test]
    fn garbage_is_not_a_wav() {
        assert_eq!(wav_duration_ms(b"not a wav"), None);
    }

    #[test]
    fn stereo_is_averaged_to_mono() {
        let mono = to_mono(&[1.0, 0.0, 0.0, 1.0], 2);
        assert_eq!(mono, vec![0.5, 0.5]);
        assert_eq!(to_mono(&[0.25, -0.25], 1), vec![0.25, -0.25]);
    }
}
