//! Listening without a key.
//!
//! The microphone is open all the time, and this works out what in it is for the program. While it
//! sleeps, every sentence is only checked for his name for it, here on this computer, and thrown
//! away. After the name it listens to the whole sentence. In the mode "always" it then stays awake
//! until nobody has talked to it for some minutes. What is said while it is awake may still be
//! meant for somebody else; that is decided where the words are known (`flow.rs`), which tells it
//! by `for_me`.

use crate::audio::{self, SPEECH_RATE};
use crate::config::Listen;
use crate::ear::{self, Vad};
use crate::{live, router, voice};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

/// Words that are being worked out already while it is not yet sure that he has finished.
#[derive(Clone, Default)]
pub struct Ahead(Arc<(Mutex<Option<Words>>, Condvar)>);

type Words = Result<String, String>;

impl std::fmt::Debug for Ahead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ahead")
    }
}

impl Ahead {
    pub fn is(&self, words: Result<String, String>) {
        *self.0.0.lock().unwrap() = Some(words);
        self.0.1.notify_all();
    }

    /// Waits for them, but not for ever.
    pub fn words(&self, most: Duration) -> Option<Result<String, String>> {
        let guard = self.0.0.lock().unwrap();
        let waited = self.0.1.wait_timeout_while(guard, most, |w| w.is_none());
        waited.ok()?.0.clone()
    }
}

/// Something that he said to it, or perhaps to it.
#[derive(Clone, Debug)]
pub struct Said {
    pub wav: Vec<u8>,
    /// He called it by its name, or was asked something.
    pub named: bool,
    /// Its own voice was in the room at the same time.
    pub over_voice: bool,
    pub ahead: Ahead,
}

#[derive(Debug)]
pub enum Told {
    /// He has called it, and goes on talking or is about to.
    Called,
    /// He is still talking, and it is clear that this app has to be opened first.
    Early(String),
    /// He talks while its own voice is still going on.
    Over,
    /// "Stop", without waiting for the end of anything.
    Stop,
    Said(Said),
    /// He called it and then said nothing.
    Nothing,
    /// It is awake now, or sleeps again.
    Awake(bool),
    /// It cannot listen like this, and why.
    Deaf(String),
}

/// How it listens.
#[derive(Clone, Debug, PartialEq)]
pub struct Manner {
    pub listen: Listen,
    pub name: String,
    pub stays: Duration,
}

enum In {
    /// One channel, as the microphone gives it.
    Sound(Vec<f32>, u32),
    Manner(Manner),
    ForMe(bool),
    /// He may answer without the name for so long.
    Expect(Duration),
    Sleep,
}

/// Whoever knows about sound: the small models, or a test.
trait Judge {
    /// How likely it is that somebody speaks in these 32 ms.
    fn speech(&mut self, piece: &[f32]) -> f32;
    /// Does it begin with the name? 16 kHz.
    fn named(&mut self, sound: &[f32], name: &str) -> bool;
    fn read(&mut self, sound: &[f32]) -> String;
    /// Has the words worked out properly, on his own server, without waiting for them.
    fn ahead(&mut self, wav: Vec<u8>) -> Ahead;
    /// Looks at what was said so far, without waiting. It tells by itself what follows from it.
    fn glimpse(&mut self, sound: Vec<f32>, over_voice: bool);
    fn talking(&self) -> bool;
    /// A new sentence begins.
    fn fresh(&mut self) {}
}

const PIECE_MS: u64 = 32;
/// Somebody speaks above the first, and goes on speaking above the second.
const SPEAKS: f32 = 0.5;
const GOES_ON: f32 = 0.35;
/// What was heard just before somebody spoke belongs to it: the "h" of "hey" is very soft.
const BEFORE_MS: u64 = 450;
/// When a sentence is checked for the name. Most say it within the first of these.
const CHECKS_MS: [u64; 2] = [1300, 2200];
/// After such a pause the name may come, although somebody has been talking all the time.
const BREATH_MS: u64 = 256;
/// He is nearer to the microphone than a television: so much louder than the talk before is a new
/// voice, even without a pause.
const LOUDER: f32 = 1.7;
/// Not more often than this, or a lively film is looked at all the time.
const LOUDER_MS: u64 = 640;
/// The words are worked out from here on, and count if he does not go on.
const MAYBE_MS: u64 = 352;
const FINISHED_MS: u64 = 850;
/// The name alone: he takes a breath, or waits for an answer.
const AFTER_NAME_MS: u64 = 7000;
const LONGEST_MS: u64 = 60_000;
/// The same without his name: that long it is mostly a film, and it should soon sleep again.
const LONGEST_FREE_MS: u64 = 25_000;
/// A cough is shorter.
const WORD_MS: u64 = 160;
const GLIMPSE_MS: u64 = 640;
/// So many sentences for somebody else in a row, and this long without one for it: it sleeps.
const STRANGERS: u32 = 3;
const STRANGE_MS: u64 = 60_000;

#[derive(Clone, Copy)]
struct Perhaps {
    /// The place in `raw`.
    at: usize,
    looks: usize,
    /// How loud the others were until then.
    others: f32,
}

struct Room<J: Judge> {
    judge: J,
    tell: Box<dyn Fn(Told) + Send>,
    manner: Manner,
    rate: u32,
    /// Goes on with the sound, so tests need no waiting.
    clock: u64,
    /// What has not yet made a whole piece.
    rest: Vec<f32>,
    before: VecDeque<f32>,
    /// What is being said now, as the microphone gave it.
    raw: Vec<f32>,
    speaking: bool,
    /// Pieces in a row with speech in them, before it counts as speaking.
    starts: u32,
    spoken: u64,
    quiet: u64,
    checks: usize,
    fresh: bool,
    glimpsed: u64,
    over_voice: bool,
    /// How loud the talk is at the moment, slowly and quickly, and when that jumped last.
    slow: f32,
    quick: f32,
    jumped: u64,
    /// How loud it was before that jump, and before this sentence.
    others: f32,
    earlier: f32,
    /// Where he may have begun in the middle of other talk.
    perhaps: Vec<Perhaps>,
    /// He was called over other talk: how loud that is, and how loud he is.
    over: Option<(f32, f32)>,
    steady: f32,
    loud_for: u64,
    ahead: Option<Ahead>,
    /// He has called it: this one is for it, and until when it waits for him to go on.
    called: Option<u64>,
    awake_until: u64,
    last_for_me: u64,
    strangers: u32,
    was_awake: bool,
}

impl<J: Judge> Room<J> {
    fn new(judge: J, manner: Manner, tell: Box<dyn Fn(Told) + Send>) -> Self {
        Self {
            judge,
            tell,
            manner,
            rate: SPEECH_RATE,
            clock: 0,
            rest: Vec::new(),
            before: VecDeque::new(),
            raw: Vec::new(),
            speaking: false,
            starts: 0,
            spoken: 0,
            quiet: 0,
            checks: 0,
            fresh: false,
            glimpsed: 0,
            over_voice: false,
            slow: 0.0,
            quick: 0.0,
            jumped: 0,
            others: 0.0,
            earlier: 0.0,
            perhaps: Vec::new(),
            over: None,
            steady: 0.0,
            loud_for: 0,
            ahead: None,
            called: None,
            awake_until: 0,
            last_for_me: 0,
            strangers: 0,
            was_awake: false,
        }
    }

    fn samples(&self, ms: u64) -> usize {
        (u64::from(self.rate) * ms / 1000) as usize
    }

    fn is_open(&self) -> bool {
        self.called.is_some() || self.clock < self.awake_until
    }

    /// Forgets what is being said now.
    fn drop_it(&mut self) {
        self.raw.clear();
        (self.speaking, self.starts) = (false, 0);
        (self.spoken, self.quiet, self.glimpsed) = (0, 0, 0);
        (self.checks, self.fresh, self.over_voice) = (0, false, false);
        self.perhaps.clear();
        (self.over, self.loud_for) = (None, 0);
        self.ahead = None;
    }

    /// The key was pressed, or the microphone was away.
    fn interrupted(&mut self) {
        self.drop_it();
        self.rest.clear();
        self.before.clear();
        self.called = None;
    }

    fn sleep(&mut self) {
        self.awake_until = 0;
        self.called = None;
        self.drop_it();
        self.tell_awake();
    }

    fn for_me(&mut self, yes: bool) {
        if yes {
            (self.strangers, self.last_for_me) = (0, self.clock);
            if self.manner.listen == Listen::Always {
                self.expect(self.manner.stays);
            }
            return;
        }
        self.strangers += 1;
        if self.strangers >= STRANGERS && self.clock > self.last_for_me + STRANGE_MS {
            self.sleep();
        }
    }

    fn expect(&mut self, time: Duration) {
        let until = self.clock + time.as_millis() as u64;
        self.awake_until = self.awake_until.max(until);
        self.tell_awake();
    }

    fn tell_awake(&mut self) {
        let awake = self.clock < self.awake_until;
        if awake != self.was_awake {
            self.was_awake = awake;
            if self.manner.listen == Listen::Always {
                (self.tell)(Told::Awake(awake));
            }
        }
    }

    fn hear(&mut self, sound: &[f32], rate: u32) {
        if rate != self.rate {
            self.interrupted();
            self.rate = rate;
        }
        self.rest.extend_from_slice(sound);
        let size = self.samples(PIECE_MS).max(1);
        while self.rest.len() >= size {
            let piece: Vec<f32> = self.rest.drain(..size).collect();
            self.piece(&piece);
        }
    }

    fn piece(&mut self, piece: &[f32]) {
        self.clock += PIECE_MS;
        self.tell_awake();
        if self.called.is_some() {
            audio::set_loudness(audio::loudness_of(piece));
        }
        let chance = self.judge.speech(&thinner(piece));
        if !self.speaking {
            return self.while_quiet(piece, chance > SPEAKS);
        }
        let jumped = self.jumps(piece);
        self.raw.extend_from_slice(piece);
        self.over_voice |= self.judge.talking();
        let long = self.raw.len() as u64 * 1000 / u64::from(self.rate);
        // in a quiet room the beginning is looked at anyway
        if jumped && !self.is_open() && long > 900 {
            let from = self.raw.len().saturating_sub(self.samples(250));
            let others = self.others;
            self.perhaps.push(Perhaps {
                at: from,
                looks: 0,
                others,
            });
        }
        if chance > GOES_ON && self.is_his() {
            self.spoken += PIECE_MS;
            if self.quiet >= BREATH_MS && !self.is_open() {
                // it was not the name so far; perhaps it comes now
                self.start_here(PIECE_MS * 6);
            }
            (self.quiet, self.fresh) = (0, true);
            self.ahead = None;
        } else {
            self.quiet += PIECE_MS;
        }
        if self.is_open() {
            self.listen();
        } else {
            self.look_for_the_name();
        }
    }

    /// Over other talk only what is about as loud as he was counts as him, or it would never end.
    fn is_his(&mut self) -> bool {
        let Some((others, his)) = &mut self.over else {
            return true;
        };
        *his = his.max(self.quick * 0.9);
        self.steady += (self.quick - self.steady) * 0.12;
        let loud = self.steady > (*others * *his).sqrt();
        self.loud_for = if loud { self.loud_for + PIECE_MS } else { 0 };
        // a single loud moment of a film does not mean that he goes on
        loud && (self.quiet == 0 || self.loud_for >= 96)
    }

    /// Somebody may only be beginning now: forgets what was before the last `ms`.
    fn start_here(&mut self, ms: u64) {
        let from = self.raw.len().saturating_sub(self.samples(ms));
        self.raw.drain(..from);
        self.perhaps.clear();
        self.earlier = self.slow;
        (self.checks, self.spoken, self.fresh) = (0, PIECE_MS * 2, true);
    }

    /// Is somebody much louder all at once than those who talked until now?
    fn jumps(&mut self, piece: &[f32]) -> bool {
        let loud = loudness(piece);
        self.quick += (loud - self.quick) * 0.5;
        let louder = self.quick > self.slow * LOUDER && self.quick > 0.005;
        let before = self.slow;
        let jumped = louder && self.slow > 0.0 && self.clock > self.jumped + LOUDER_MS;
        // about a second; it follows a louder voice quickly, and forgets it slowly
        let pace = if loud > self.slow { 0.06 } else { 0.03 };
        self.slow += (loud - self.slow) * pace;
        if jumped {
            self.jumped = self.clock;
            self.others = before;
        }
        jumped
    }

    fn while_quiet(&mut self, piece: &[f32], speech: bool) {
        self.before.extend(piece);
        self.slow += (loudness(piece) - self.slow) * 0.06;
        let most = self.samples(BEFORE_MS);
        let extra = self.before.len().saturating_sub(most);
        self.before.drain(..extra);
        self.starts = if speech { self.starts + 1 } else { 0 };
        if self.starts >= 2 {
            self.drop_it();
            self.judge.fresh();
            self.raw = self.before.drain(..).collect();
            (self.speaking, self.fresh) = (true, true);
            self.spoken = 2 * PIECE_MS;
            self.earlier = self.slow;
            self.over_voice = self.judge.talking();
            return;
        }
        if self.called.is_some_and(|until| self.clock > until) {
            self.called = None;
            audio::set_loudness(0.0);
            (self.tell)(Told::Nothing);
        }
    }

    fn look_for_the_name(&mut self) {
        let long = self.raw.len() as u64 * 1000 / u64::from(self.rate);
        let due = CHECKS_MS.get(self.checks).is_some_and(|ms| long >= *ms);
        let ended = self.quiet == BREATH_MS && self.fresh && self.checks < CHECKS_MS.len();
        if (due || ended) && self.spoken >= WORD_MS {
            self.checks += 1;
            self.fresh = false;
            let (sound, _) = audio::for_speech(self.raw.clone(), self.rate);
            let name = self.manner.name.clone();
            if self.judge.named(&sound, &name) {
                let his = loudness(&self.raw);
                // only if there is other talk behind him at all, and he is louder
                if self.earlier > his * 0.12 && self.earlier < his * 0.7 {
                    (self.over, self.steady) = (Some((self.earlier, his)), his);
                }
                self.called = Some(self.clock + AFTER_NAME_MS);
                self.last_for_me = self.clock;
                (self.tell)(Told::Called);
                return;
            }
        }
        if self.look_where_it_got_louder() {
            return;
        }
        if self.quiet >= FINISHED_MS {
            return self.drop_it();
        }
        // whoever talks for long without the name is not kept
        if long > CHECKS_MS[1] + 400 && self.checks >= CHECKS_MS.len() {
            let from = self.raw.len() - self.samples(400);
            let from = self.perhaps.iter().fold(from, |f, p| f.min(p.at));
            self.raw.drain(..from);
            for p in &mut self.perhaps {
                p.at -= from;
            }
        }
    }

    /// The same check at the places where somebody louder began. True: he has called it.
    fn look_where_it_got_louder(&mut self) -> bool {
        let ended = self.quiet == BREATH_MS;
        for i in 0..self.perhaps.len() {
            let Perhaps { at, looks, others } = self.perhaps[i];
            let long = (self.raw.len() - at) as u64 * 1000 / u64::from(self.rate);
            let due = CHECKS_MS.get(looks).is_some_and(|ms| long >= *ms);
            if !due && !(ended && long > 500) {
                continue;
            }
            self.perhaps[i].looks += 1;
            let (sound, _) = audio::for_speech(self.raw[at..].to_vec(), self.rate);
            let name = self.manner.name.clone();
            if self.judge.named(&sound, &name) {
                let others = others.max(0.0005);
                let his = loudness(&self.raw[at..]).max(others * 1.5);
                self.raw.drain(..at);
                self.perhaps.clear();
                self.over = Some((others, his));
                self.steady = his;
                self.called = Some(self.clock + AFTER_NAME_MS);
                self.last_for_me = self.clock;
                (self.tell)(Told::Called);
                return true;
            }
        }
        self.perhaps.retain(|p| p.looks < CHECKS_MS.len());
        false
    }

    /// This one may be for it, so all of it counts.
    fn listen(&mut self) {
        let named = self.called.is_some();
        if self.spoken >= self.glimpsed + GLIMPSE_MS && self.quiet == 0 {
            self.glimpsed = self.spoken;
            let most = self.samples(9000).min(self.raw.len());
            let (sound, _) = audio::for_speech(self.raw[..most].to_vec(), self.rate);
            self.judge.glimpse(sound, self.over_voice);
        }
        if self.quiet >= MAYBE_MS
            && self.ahead.is_none()
            && self.spoken >= WORD_MS
            && let Ok(wav) = self.wav()
        {
            self.ahead = Some(self.judge.ahead(wav));
        }
        let long = self.raw.len() as u64 * 1000 / u64::from(self.rate);
        let most = if named { LONGEST_MS } else { LONGEST_FREE_MS };
        if self.quiet < FINISHED_MS && long < most {
            return;
        }
        if self.spoken < WORD_MS {
            return self.drop_it();
        }
        // "Hey Buddy." and then a pause: what he wants is still to come
        if named && self.spoken < 1500 {
            let (sound, _) = audio::for_speech(self.raw.clone(), self.rate);
            let words = self.judge.read(&sound);
            if !words.is_empty() && after_name(&words, &self.manner.name).is_empty() {
                self.called = Some(self.clock + AFTER_NAME_MS);
                return self.drop_it();
            }
        }
        if let Ok(wav) = self.wav() {
            let ahead = self.ahead.take();
            let said = Said {
                named,
                over_voice: self.over_voice,
                ahead: ahead.unwrap_or_else(|| self.judge.ahead(wav.clone())),
                wav,
            };
            self.called = None;
            audio::set_loudness(0.0);
            if named {
                self.for_me(true);
            }
            (self.tell)(Told::Said(said));
        }
        self.drop_it();
    }

    fn wav(&self) -> Result<Vec<u8>, String> {
        let (sound, rate) = audio::for_speech(self.raw.clone(), self.rate);
        audio::encode_wav(&sound, rate)
    }
}

fn loudness(sound: &[f32]) -> f32 {
    let power = sound.iter().map(|s| s * s).sum::<f32>() / sound.len().max(1) as f32;
    power.sqrt()
}

/// 32 ms as 512 samples, whatever the microphone gives. Good enough to know that it is speech.
fn thinner(piece: &[f32]) -> Vec<f32> {
    let step = piece.len() as f32 / Vad::PIECE as f32;
    let one = |i: usize| {
        let from = (i as f32 * step) as usize;
        let to = (((i + 1) as f32 * step) as usize).clamp(from + 1, piece.len().max(from + 1));
        let part = piece.get(from..to.min(piece.len())).unwrap_or_default();
        part.iter().sum::<f32>() / part.len().max(1) as f32
    };
    (0..Vad::PIECE).map(one).collect()
}

/// Letters that would have to be changed to make one word of the other.
fn apart(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let new = (corner + usize::from(x != *y))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], new);
        }
    }
    row[b.len()]
}

/// What was said after the name, however the name was written down. Without the name it is all of it.
pub fn after_name(said: &str, name: &str) -> String {
    let clean = |w: &str| {
        let letters = w.chars().filter(|c| c.is_alphanumeric());
        letters.collect::<String>().to_lowercase()
    };
    let name: Vec<String> = name.split_whitespace().map(clean).collect();
    let words: Vec<&str> = said.split_whitespace().collect();
    let last = name.last().map(String::as_str).unwrap_or_default();
    // "Hey, uh, Buddy": the last word of the name is the one that tells it from a greeting
    for at in 0..words.len().min(name.len() + 1) {
        let word = clean(words[at]);
        let near = apart(&word, last) <= last.len().saturating_sub(1) / 3;
        let there = at < name.len() || clean(words[0]) == name[0];
        if near && there && !word.is_empty() {
            let rest = words[at + 1..].join(" ");
            return ui_first(rest.trim_start_matches([',', '.', '!', '?', '-', ' ']));
        }
    }
    said.trim().to_string()
}

fn ui_first(text: &str) -> String {
    crate::ui::upper_first(text)
}

// ------------------------------------------------------------------ the real one

type Transcribe = Arc<dyn Fn(&[u8]) -> Result<String, String> + Send + Sync>;

struct Ears {
    dir: PathBuf,
    vad: Vad,
    transcribe: Transcribe,
    tell: Arc<dyn Fn(Told) + Send + Sync>,
    /// One look at a time.
    looking: Arc<AtomicBool>,
    steps: Arc<Mutex<Steps>>,
    name: String,
}

/// The first step of a sentence that is still being said.
#[derive(Default)]
pub struct Steps {
    told: Vec<String>,
    about: bool,
}

impl Steps {
    /// Is it worth asking the better ear? The one on this computer hears names badly.
    pub fn may_open(rough: &str) -> bool {
        let words = rough.to_lowercase();
        let mut words = words.split(|c: char| !c.is_alphabetic());
        words.any(|w| ["open", "launch", "start", "go"].contains(&w))
    }

    /// The app to open now. Each one is told once.
    pub fn first(&mut self, words: &str) -> Option<String> {
        let now = live::first_step(words)?;
        if self.told.contains(&now) {
            return None;
        }
        self.told.push(now.clone());
        Some(now)
    }
}

impl Judge for Ears {
    fn speech(&mut self, piece: &[f32]) -> f32 {
        self.vad.hear(piece).unwrap_or(0.0)
    }

    fn named(&mut self, sound: &[f32], name: &str) -> bool {
        self.name = name.to_string();
        let yes = ear::with_words(&self.dir, |w| {
            // the same place in two ways: what it would write, and how well the name fits
            Ok(w.begins_with(sound, name)? || is_called(&w.read(sound)?, name))
        });
        *self.steps.lock().unwrap() = Steps::default();
        yes.unwrap_or(false) && !(voice::is_talking() && voice::was_mine(name))
    }

    fn read(&mut self, sound: &[f32]) -> String {
        ear::with_words(&self.dir, |w| w.read(sound)).unwrap_or_default()
    }

    fn ahead(&mut self, wav: Vec<u8>) -> Ahead {
        let ahead = Ahead::default();
        let (told, transcribe) = (ahead.clone(), self.transcribe.clone());
        let (steps, tell, name) = (self.steps.clone(), self.tell.clone(), self.name.clone());
        thread::spawn(move || {
            let words = transcribe(&wav);
            // he may only be taking a breath, and the first step is clear
            let so_far = after_name(words.as_deref().unwrap_or_default(), &name);
            // told first, so that the whole order finds it opening and does not open it again
            if let Some(app) = steps.lock().unwrap().first(&so_far) {
                tell(Told::Early(app));
            }
            told.is(words);
        });
        ahead
    }

    fn glimpse(&mut self, sound: Vec<f32>, over_voice: bool) {
        if self.looking.swap(true, Ordering::SeqCst) {
            return;
        }
        let (dir, tell) = (self.dir.clone(), self.tell.clone());
        let (looking, steps) = (self.looking.clone(), self.steps.clone());
        let (transcribe, name) = (self.transcribe.clone(), self.name.clone());
        thread::spawn(move || {
            let asked = Instant::now();
            let words = ear::with_words(&dir, |w| w.read(&sound)).unwrap_or_default();
            looking.store(false, Ordering::SeqCst);
            crate::logging::note(&format!(
                "a look at {} ms of what he is saying took {} ms, {} words",
                sound.len() * 1000 / SPEECH_RATE as usize,
                asked.elapsed().as_millis(),
                words.split_whitespace().count()
            ));
            if words.is_empty() || over_voice && voice::was_mine(&words) {
                return;
            }
            if over_voice {
                tell(Told::Over);
            }
            if router::is_stop(&words) {
                return tell(Told::Stop);
            }
            // once it was about opening something, it still is, however the next look is heard
            let about = {
                let mut steps = steps.lock().unwrap();
                steps.about |= Steps::may_open(&words);
                steps.about
            };
            if !about {
                return;
            }
            // he has called it, so this sentence goes to his own server anyway
            let better = audio::encode_wav(&sound, SPEECH_RATE).and_then(|wav| transcribe(&wav));
            let words = after_name(&better.unwrap_or_default(), &name);
            if let Some(name) = steps.lock().unwrap().first(&words) {
                tell(Told::Early(name));
            }
        });
    }

    fn talking(&self) -> bool {
        voice::is_talking()
    }

    fn fresh(&mut self) {
        *self.steps.lock().unwrap() = Steps::default();
    }
}

/// "Hey buddy" as somebody else would write it: both words, in their order, at the beginning.
fn is_called(words: &str, name: &str) -> bool {
    let plain = |t: &str| {
        let letters = t.to_lowercase();
        let parts = letters.split(|c: char| !c.is_alphanumeric());
        let parts = parts.filter(|w| !w.is_empty());
        parts.map(str::to_string).collect::<Vec<_>>()
    };
    let (words, name) = (plain(words), plain(name));
    let near = |a: &str, b: &str| apart(a, b) <= b.len().saturating_sub(1) / 4;
    !name.is_empty()
        && (0..2).any(|from| {
            let part = words.get(from..from + name.len());
            part.is_some_and(|p| p.iter().zip(&name).all(|(a, b)| near(a, b)))
        })
}

static ROOM: Mutex<Option<mpsc::Sender<In>>> = Mutex::new(None);
static ON: AtomicBool = AtomicBool::new(false);

/// Does it listen without a key at the moment?
pub fn is_on() -> bool {
    ON.load(Ordering::Relaxed)
}

fn send(what: In) {
    if let Some(room) = &*ROOM.lock().unwrap() {
        let _ = room.send(what);
    }
}

/// From the microphone, while no key is held.
pub fn hear(chunk: &[f32], channels: usize, rate: u32) {
    if is_on() {
        send(In::Sound(audio::to_mono(chunk, channels), rate));
    }
}

/// The last sentence was for it, or for somebody else.
pub fn for_me(yes: bool) {
    send(In::ForMe(yes));
}

/// He may answer, or say how to go on, without the name.
pub fn expect(time: Duration) {
    if is_on() {
        send(In::Expect(time));
    }
}

pub fn sleep() {
    send(In::Sleep);
}

/// Listens in this manner from now on. `tell` is told what happens.
pub fn listen(
    manner: Manner,
    dir: PathBuf,
    transcribe: impl Fn(&[u8]) -> Result<String, String> + Send + Sync + 'static,
    tell: impl Fn(Told) + Send + Sync + 'static,
) {
    let mut room = ROOM.lock().unwrap();
    if manner.listen == Listen::Key {
        ON.store(false, Ordering::Relaxed);
        *room = None; // the thread ends when nobody can send to it
        audio::set_loudness(0.0);
        return;
    }
    ON.store(true, Ordering::Relaxed);
    if let Some(old) = &*room
        && old.send(In::Manner(manner.clone())).is_ok()
    {
        return;
    }
    let (tx, rx) = mpsc::channel();
    *room = Some(tx);
    let tell: Arc<dyn Fn(Told) + Send + Sync> = Arc::new(tell);
    thread::spawn(move || {
        let started = Instant::now();
        let vad = Vad::load(&dir);
        // the first sentence should not have to wait until the model is read from the disk
        let words = ear::with_words(&dir, |w| w.read(&vec![0.0; 8000]));
        let vad = match (vad, words) {
            (Ok(vad), Ok(_)) => vad,
            (Err(why), _) | (_, Err(why)) => {
                ON.store(false, Ordering::Relaxed);
                return tell(Told::Deaf(why));
            }
        };
        crate::logging::note(&format!(
            "listening without a key, it took {} ms to get ready",
            started.elapsed().as_millis()
        ));
        let ears = Ears {
            dir,
            vad,
            transcribe: Arc::new(transcribe),
            tell: tell.clone(),
            looking: Arc::default(),
            steps: Arc::default(),
            name: manner.name.clone(),
        };
        let mut room = Room::new(ears, manner, Box::new(move |told| tell(told)));
        let mut last = Instant::now();
        while let Ok(what) = rx.recv() {
            match what {
                In::Sound(sound, rate) => {
                    if last.elapsed() > Duration::from_millis(600) {
                        room.interrupted();
                    }
                    room.hear(&sound, rate);
                    last = Instant::now();
                }
                In::Manner(new) => {
                    room.manner = new;
                    room.sleep();
                }
                In::ForMe(yes) => room.for_me(yes),
                In::Expect(time) => room.expect(time),
                In::Sleep => room.sleep(),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every 32 ms are one number: 0 is quiet, 1 somebody, 2 the name, 3 its own voice.
    struct Fake {
        aheads: Arc<Mutex<u32>>,
        checks: Arc<Mutex<u32>>,
    }

    fn codes(sound: &[f32]) -> Vec<u8> {
        let codes = sound.chunks(512).map(|c| (c[c.len() / 2] * 10.0) as u8);
        codes.collect()
    }

    impl Judge for Fake {
        fn speech(&mut self, piece: &[f32]) -> f32 {
            if piece[256] > 0.05 { 0.9 } else { 0.0 }
        }
        fn named(&mut self, sound: &[f32], _: &str) -> bool {
            *self.checks.lock().unwrap() += 1;
            // like the real one it forgives a moment of something else in front
            let all = codes(sound).into_iter().skip_while(|c| *c == 0);
            all.take(12).any(|c| c == 2)
        }
        fn read(&mut self, sound: &[f32]) -> String {
            let all = codes(sound);
            let more = if all.contains(&1) { " do it" } else { "" };
            format!("Hey buddy{more}")
        }
        fn ahead(&mut self, _: Vec<u8>) -> Ahead {
            *self.aheads.lock().unwrap() += 1;
            let ahead = Ahead::default();
            ahead.is(Ok("words".into()));
            ahead
        }
        fn glimpse(&mut self, _: Vec<f32>, _: bool) {}
        fn talking(&self) -> bool {
            false
        }
    }

    type Log = Arc<Mutex<Vec<String>>>;
    type Count = Arc<Mutex<u32>>;

    fn room(listen: Listen) -> (Room<Fake>, Log, Count, Count) {
        let log = Log::default();
        let (aheads, checks) = (Arc::default(), Arc::default());
        let fake = Fake {
            aheads: Arc::clone(&aheads),
            checks: Arc::clone(&checks),
        };
        let manner = Manner {
            listen,
            name: "Hey Buddy".into(),
            stays: Duration::from_secs(300),
        };
        let told = log.clone();
        let tell = move |t: Told| {
            let line = match t {
                Told::Said(s) => format!("said{}", if s.named { " to me" } else { "" }),
                other => format!("{other:?}"),
            };
            told.lock().unwrap().push(line);
        };
        (Room::new(fake, manner, Box::new(tell)), log, aheads, checks)
    }

    /// (what, for how many ms), again and again.
    fn play(room: &mut Room<Fake>, parts: &[(u8, u64)]) {
        for (code, ms) in parts {
            let level = f32::from(*code) / 10.0 + if *code > 0 { 0.02 } else { 0.0 };
            for _ in 0..ms / PIECE_MS {
                room.hear(&vec![level; 512], SPEECH_RATE);
            }
        }
    }

    fn told(log: &Log) -> Vec<String> {
        std::mem::take(&mut *log.lock().unwrap())
    }

    #[test]
    fn without_the_name_nothing_is_kept_and_nothing_goes_out() {
        let (mut r, log, aheads, _) = room(Listen::Always);
        play(
            &mut r,
            &[(0, 500), (1, 3000), (0, 400), (1, 20_000), (0, 2000)],
        );
        assert!(told(&log).is_empty());
        assert_eq!(*aheads.lock().unwrap(), 0, "no sound left this computer");
        assert!(r.raw.is_empty());
    }

    #[test]
    fn the_name_and_the_order_in_one_breath() {
        let (mut r, log, aheads, _) = room(Listen::Phrase);
        play(&mut r, &[(0, 500), (2, 700), (1, 2500)]);
        assert_eq!(told(&log), ["Called"], "at once, and not at the end");
        play(&mut r, &[(0, 1500)]);
        assert_eq!(told(&log), ["said to me"]);
        assert_eq!(*aheads.lock().unwrap(), 1);
        // and then it sleeps again
        play(&mut r, &[(1, 2000), (0, 1500)]);
        assert!(told(&log).is_empty());
    }

    #[test]
    fn the_name_alone_waits_for_the_rest() {
        let (mut r, log, ..) = room(Listen::Phrase);
        play(
            &mut r,
            &[(0, 500), (2, 700), (0, 2500), (1, 1500), (0, 1500)],
        );
        assert_eq!(told(&log), ["Called", "said to me"]);
        play(&mut r, &[(2, 700), (0, 9500)]);
        assert_eq!(told(&log), ["Called", "Nothing"]);
    }

    #[test]
    fn the_name_is_found_in_the_middle_of_talk() {
        let (mut r, log, ..) = room(Listen::Phrase);
        play(
            &mut r,
            &[(0, 500), (1, 5000), (0, 320), (2, 700), (1, 900), (0, 1500)],
        );
        assert_eq!(told(&log), ["Called", "said to me"]);
    }

    #[test]
    fn he_is_heard_over_a_television_and_so_is_the_end() {
        // the television is quiet talk all the time, he is louder
        let (mut r, log, ..) = room(Listen::Phrase);
        let tv = |r: &mut Room<Fake>, level: f32, ms: u64| {
            for _ in 0..ms / PIECE_MS {
                r.hear(&vec![level; 512], SPEECH_RATE);
            }
        };
        tv(&mut r, 0.11, 6000);
        assert!(told(&log).is_empty());
        tv(&mut r, 0.29, 700);
        tv(&mut r, 0.29, 1800);
        assert_eq!(told(&log), ["Called"]);
        tv(&mut r, 0.11, 1300);
        assert_eq!(told(&log), ["said to me"], "not a minute later");
        tv(&mut r, 0.11, 20_000);
        assert!(told(&log).is_empty());
    }

    #[test]
    fn a_television_costs_two_looks_for_each_breath() {
        let (mut r, _, _, checks) = room(Listen::Always);
        play(&mut r, &[(0, 500), (1, 60_000)]);
        assert_eq!(*checks.lock().unwrap(), 2);
    }

    #[test]
    fn always_stays_awake_until_nobody_talks_to_it() {
        let (mut r, log, ..) = room(Listen::Always);
        play(&mut r, &[(0, 500), (2, 700), (1, 900), (0, 1500)]);
        assert_eq!(told(&log), ["Called", "Awake(true)", "said to me"]);
        play(&mut r, &[(0, 60_000), (1, 1500), (0, 1500)]);
        assert_eq!(told(&log), ["said"]);
        r.for_me(true);
        play(&mut r, &[(0, 299_000)]);
        assert!(told(&log).is_empty());
        play(&mut r, &[(0, 4000), (1, 1500), (0, 1500)]);
        assert_eq!(told(&log), ["Awake(false)"]);
    }

    #[test]
    fn it_goes_to_sleep_when_he_talks_to_somebody_else() {
        let (mut r, log, ..) = room(Listen::Always);
        play(&mut r, &[(0, 500), (2, 700), (1, 900), (0, 1500)]);
        r.for_me(true);
        told(&log);
        for _ in 0..3 {
            play(&mut r, &[(0, 25_000), (1, 1500), (0, 1500)]);
            r.for_me(false);
        }
        assert_eq!(told(&log), ["said", "said", "said", "Awake(false)"]);
    }

    #[test]
    fn a_question_can_be_answered_without_the_name() {
        let (mut r, log, ..) = room(Listen::Phrase);
        r.expect(Duration::from_secs(20));
        play(&mut r, &[(0, 2000), (1, 400), (0, 1500)]);
        assert_eq!(told(&log), ["said"]);
        play(&mut r, &[(0, 20_000), (1, 400), (0, 1500)]);
        assert!(told(&log).is_empty());
    }

    #[test]
    fn a_pause_for_breath_does_not_end_it_and_a_cough_is_nothing() {
        let (mut r, log, aheads, _) = room(Listen::Phrase);
        play(
            &mut r,
            &[(0, 500), (2, 700), (1, 900), (0, 600), (1, 900), (0, 1500)],
        );
        assert_eq!(told(&log), ["Called", "said to me"]);
        assert_eq!(*aheads.lock().unwrap(), 2, "the first one did not count");
        r.expect(Duration::from_secs(20));
        play(&mut r, &[(0, 500), (1, 96), (0, 1500)]);
        assert!(told(&log).is_empty());
    }

    #[test]
    fn every_microphone_is_understood() {
        for rate in [16_000_u32, 44_100, 48_000] {
            let (mut r, log, ..) = room(Listen::Phrase);
            r.rate = rate;
            let size = r.samples(PIECE_MS);
            for (level, ms) in [(0.0, 500), (0.22, 700), (0.12, 900), (0.0, 1500)] {
                for _ in 0..ms / PIECE_MS {
                    r.hear(&vec![level; size], rate);
                }
            }
            assert!(told(&log).contains(&"Called".into()), "{rate}");
        }
        assert_eq!(thinner(&[0.5; 1411]).len(), Vad::PIECE);
    }

    #[test]
    fn every_app_is_told_once_while_he_talks() {
        assert!(Steps::may_open("Hey body open no"));
        assert!(!Steps::may_open("What is the weather"));
        let mut steps = Steps::default();
        assert_eq!(steps.first("Open Notepad"), None, "perhaps that is all");
        let now = steps.first("Open Notepad and write");
        assert_eq!(now.as_deref(), Some("notepad"));
        assert_eq!(steps.first("Open Notepad and write a list"), None);
    }

    #[test]
    fn what_comes_after_the_name() {
        for (said, rest) in [
            ("Hey Buddy, open Discord.", "Open Discord."),
            ("hey buddy open Discord.", "Open Discord."),
            ("Hey, Budy. What's the time?", "What's the time?"),
            ("Hey Buddy.", ""),
            ("Buddy, stop.", "Stop."),
            ("Open Discord.", "Open Discord."),
            (
                "Tell my buddy that I am late.",
                "Tell my buddy that I am late.",
            ),
        ] {
            assert_eq!(after_name(said, "Hey Buddy"), rest, "{said}");
        }
        assert!(is_called("Hey, buddy! Open it", "Hey Buddy"));
        assert!(is_called("- Hey buddy open it", "Hey Buddy"));
        assert!(!is_called("My buddy Tom is here", "Hey Buddy"));
        assert!(!is_called("Hey, how are you?", "Hey Buddy"));
        assert!(!is_called("Hey body lotion", "Hey Buddy"));
    }

    /// BB_EARS=<folder> BB_SOUNDS=<folder of long 16 kHz wavs>: how often it is called in each of
    /// them, and how much of the processor that takes.
    #[test]
    #[ignore = "needs the speech models"]
    fn how_often_it_is_called() {
        let mut files: Vec<_> = std::fs::read_dir(std::env::var("BB_SOUNDS").unwrap())
            .unwrap()
            .map(|f| f.unwrap().path())
            .collect();
        files.sort();
        for file in files {
            let mut wav = hound::WavReader::open(&file).unwrap();
            let sound = wav.samples::<i16>().flatten();
            let sound: Vec<f32> = sound.map(|s| f32::from(s) / 32768.0).collect();
            let calls = Arc::new(Mutex::new(0));
            let count = calls.clone();
            let lengths = Arc::new(Mutex::new(Vec::new()));
            let long = lengths.clone();
            let ears = Ears {
                dir: PathBuf::new(),
                vad: Vad::load(&PathBuf::new()).unwrap(),
                transcribe: Arc::new(|_| Ok(String::new())),
                tell: Arc::new(|_| {}),
                looking: Arc::new(AtomicBool::new(true)), // no looks ahead
                steps: Arc::default(),
                name: String::new(),
            };
            let manner = Manner {
                listen: Listen::Phrase,
                name: "Hey Buddy".into(),
                stays: Duration::ZERO,
            };
            let tell = move |t: Told| match t {
                Told::Called => *count.lock().unwrap() += 1,
                Told::Said(said) => {
                    long.lock()
                        .unwrap()
                        .push(audio::wav_duration_ms(&said.wav).unwrap_or(0));
                }
                _ => {}
            };
            let mut room = Room::new(ears, manner, Box::new(tell));
            let at = Instant::now();
            for chunk in sound.chunks(160) {
                room.hear(chunk, SPEECH_RATE);
            }
            let long = sound.len() as f32 / SPEECH_RATE as f32;
            println!(
                "{}|{}|{long:.0} s|{:.1}% of the time|sentences {:?}",
                file.file_stem().unwrap().to_string_lossy(),
                calls.lock().unwrap(),
                at.elapsed().as_secs_f32() / long * 100.0,
                {
                    let mut l = lengths.lock().unwrap().clone();
                    l.sort();
                    l
                }
            );
        }
    }
}
