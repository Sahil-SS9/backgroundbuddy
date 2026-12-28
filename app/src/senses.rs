//! Hearing a click of the fingers or a clap.
//!
//! The microphone thread looks only for sharp sounds, which costs next to nothing. A sharp sound
//! goes to the hidden page `sense`, where a small model (YAMNet, on this computer) says how much
//! it is like each of 521 kinds of sound. What that means is decided here, with the help of a
//! few examples of his own if he has taught it some. The sound itself is thrown away.

use crate::shortcuts::Trigger;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::Path;
use std::time::Instant;

/// Seconds of sound that the model looks at, and how much of it lies after the sharp moment.
const LOOK_S: f32 = 0.975;
const TAIL_MS: u32 = 350;
#[cfg(test)]
const RATE: u32 = crate::audio::SPEECH_RATE;
pub const SAMPLES: usize = 15_600;

/// Finds sharp sounds: a moment that is much louder than the ones just before it.
pub struct Watch {
    block: usize,
    ring: VecDeque<f32>,
    most: usize,
    filled: usize,
    peak: f32,
    lately: VecDeque<f32>,
    since: u32,
    /// Blocks to wait until the sound is complete, for each sharp moment that was found.
    due: VecDeque<u32>,
}

impl Watch {
    const BLOCK_MS: u32 = 10;
    const LOUD: f32 = 0.02;
    const LOUDER: f32 = 4.0;
    /// Two clicks of the fingers are further apart than this.
    const APART: u32 = 25;

    pub fn new(rate: u32) -> Self {
        let block = (rate * Self::BLOCK_MS / 1000).max(1) as usize;
        Self {
            block,
            ring: VecDeque::new(),
            most: (LOOK_S * rate as f32).ceil() as usize + block,
            filled: 0,
            peak: 0.0,
            lately: VecDeque::new(),
            since: Self::APART + 1,
            due: VecDeque::new(),
        }
    }

    /// Takes what the microphone gives, and gives back the sound around a sharp moment.
    pub fn hear(&mut self, chunk: &[f32], channels: usize) -> Option<Vec<f32>> {
        let mut found = None;
        for frame in chunk.chunks(channels.max(1)) {
            let sample = frame.iter().sum::<f32>() / frame.len() as f32;
            self.ring.push_back(sample);
            if self.ring.len() > self.most {
                self.ring.pop_front();
            }
            self.peak = self.peak.max(sample.abs());
            self.filled += 1;
            if self.filled == self.block {
                if self.block_is_over() {
                    found = Some(self.ring.iter().copied().collect());
                }
                (self.filled, self.peak) = (0, 0.0);
            }
        }
        found
    }

    fn block_is_over(&mut self) -> bool {
        let calm = self.lately.iter().sum::<f32>() / self.lately.len().max(1) as f32;
        self.since = self.since.saturating_add(1);
        let sharp = self.peak > Self::LOUD && self.peak > calm * Self::LOUDER;
        if sharp && self.since > Self::APART && self.lately.len() == 15 {
            self.since = 0;
            self.due.push_back(TAIL_MS / Self::BLOCK_MS);
        }
        self.lately.push_back(self.peak);
        if self.lately.len() > 15 {
            self.lately.pop_front();
        }
        for left in &mut self.due {
            *left = left.saturating_sub(1);
        }
        if self.due.front() == Some(&0) {
            self.due.pop_front();
            return true;
        }
        false
    }
}

/// Makes the sound as the model wants it: 16 kHz, always the same length and loudness.
pub fn for_the_model(sound: Vec<f32>, rate: u32) -> Vec<f32> {
    let (mut sound, _) = crate::audio::for_speech(sound, rate);
    let extra = sound.len().saturating_sub(SAMPLES);
    sound.drain(..extra);
    let mut out = vec![0.0; SAMPLES - sound.len()];
    out.append(&mut sound);
    let top = out.iter().fold(0.0f32, |t, s| t.max(s.abs()));
    if top > 0.0 {
        for s in &mut out {
            *s *= 0.5 / top;
        }
    }
    out
}

// The model's numbers for the kinds of sound that matter here.
const KINDS: usize = 521;
const HANDS: usize = 56;
pub const SNAP: usize = 57;
pub const CLAP: usize = 58;
const SLAP: usize = 461;

/// His own clicks and claps: not the sounds, only what the model said about them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    pub snap: Vec<Vec<f32>>,
    pub clap: Vec<Vec<f32>>,
}

impl Known {
    pub const FILE: &str = "sounds.json";
    pub const EXAMPLES: usize = 5;

    pub fn load(dir: &Path) -> Self {
        let read = std::fs::read_to_string(dir.join(Self::FILE)).ok();
        let known: Self = read
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let whole = known
            .snap
            .iter()
            .chain(&known.clap)
            .all(|e| e.len() == KINDS);
        if whole { known } else { Self::default() }
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(Self::FILE), text).map_err(|e| e.to_string())
    }

    fn of(&self, kind: &Trigger) -> &[Vec<f32>] {
        match kind {
            Trigger::Clap => &self.clap,
            _ => &self.snap,
        }
    }

    pub fn learn(&mut self, kind: &Trigger, examples: Vec<Vec<f32>>) {
        match kind {
            Trigger::Clap => self.clap = examples,
            _ => self.snap = examples,
        }
    }

    pub fn knows(&self, kind: &Trigger) -> bool {
        !self.of(kind).is_empty()
    }

    /// Was that a click of the fingers, a clap, or neither?
    pub fn which(&self, scores: &[f32]) -> Option<Trigger> {
        if scores.len() != KINDS {
            return None;
        }
        let this = shape(scores);
        let hands = scores[SNAP].max(scores[CLAP]).max(scores[SLAP]);
        let sure = |kind: &Trigger| -> f32 {
            let (score, enough) = match kind {
                Trigger::Clap => (scores[CLAP], 0.12),
                _ => (scores[SNAP], 0.15),
            };
            let examples = self.of(kind);
            if examples.is_empty() {
                return if score > enough { score } else { 0.0 };
            }
            let near = examples
                .iter()
                .map(|e| alike(&this, e))
                .fold(0.0f32, f32::max);
            let yes = near > 0.85 || (near > 0.7 && hands > 0.05) || (near > 0.4 && score > enough);
            if yes { near.max(score) } else { 0.0 }
        };
        let (snap, clap) = (sure(&Trigger::Snap), sure(&Trigger::Clap));
        match (snap > 0.0, clap > 0.0) {
            (false, false) => None,
            _ if clap > snap => Some(Trigger::Clap),
            _ => Some(Trigger::Snap),
        }
    }
}

/// What the model said, so that two sounds can be compared. The loud kinds do not drown the rest.
pub fn shape(scores: &[f32]) -> Vec<f32> {
    let mut out: Vec<f32> = scores.iter().map(|s| s.max(0.0).sqrt()).collect();
    let length = out.iter().map(|s| s * s).sum::<f32>().sqrt();
    if length > 0.0 {
        for s in &mut out {
            *s /= length;
        }
    }
    out
}

fn alike(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// He shows it his click or clap a few times.
pub struct Lesson {
    pub kind: Trigger,
    pub examples: Vec<Vec<f32>>,
    pub until: Instant,
}

impl Lesson {
    /// Takes one more example. False: it is so unlike the others that it was something else.
    pub fn take(&mut self, scores: &[f32]) -> bool {
        if scores.len() != KINDS {
            return false;
        }
        let this = shape(scores);
        let fits = |e: &Vec<f32>| alike(&this, e) > 0.45;
        let speech = scores[0] > 0.5 && scores[HANDS].max(scores[SNAP]).max(scores[CLAP]) < 0.1;
        let good = !speech && (self.examples.is_empty() || self.examples.iter().any(fits));
        if good {
            self.examples.push(this);
        }
        good
    }

    pub fn done(&self) -> bool {
        self.examples.len() >= Known::EXAMPLES
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Quiet noise, with a short loud moment at each of these times (ms).
    fn room(rate: u32, ms: u32, sharp: &[u32], loud: f32) -> Vec<f32> {
        let mut seed = 9u32;
        (0..rate * ms / 1000)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = ((seed >> 16) as f32 / 65536.0 - 0.5) * 0.004;
                let now = i as f32 * 1000.0 / rate as f32;
                let hit = sharp
                    .iter()
                    .find(|s| now >= **s as f32 && now < **s as f32 + 12.0);
                hit.map_or(noise, |_| if i % 2 == 0 { loud } else { -loud })
            })
            .collect()
    }

    fn found(sound: &[f32], rate: u32, channels: usize) -> Vec<Vec<f32>> {
        let mut watch = Watch::new(rate);
        sound
            .chunks(480 * channels)
            .filter_map(|c| watch.hear(c, channels))
            .collect()
    }

    #[test]
    fn sharp_sounds_are_found_once_each_and_whole() {
        let sound = room(48_000, 4000, &[1500, 1900], 0.3);
        let got = found(&sound, 48_000, 1);
        assert_eq!(got.len(), 2);
        let first = for_the_model(got[0].clone(), 48_000);
        assert_eq!(first.len(), SAMPLES);
        let top = first.iter().fold(0.0f32, |t, s| t.max(s.abs()));
        assert!((0.49..=0.51).contains(&top), "always as loud: {top}");
        // the sharp moment lies where the model saw it in the trials: 0.35 s before the end
        let at = first.iter().position(|s| s.abs() > 0.3).unwrap() as f32 / 16.0;
        assert!((600.0..650.0).contains(&at), "{at} ms");
        // two channels are the same sound
        let both: Vec<f32> = sound.iter().flat_map(|s| [*s, *s]).collect();
        assert_eq!(found(&both, 48_000, 2).len(), 2);
    }

    #[test]
    fn quiet_rooms_and_steady_noise_ask_nobody() {
        assert!(found(&room(48_000, 4000, &[], 0.0), 48_000, 1).is_empty());
        assert!(found(&room(48_000, 4000, &[2000], 0.01), 48_000, 1).is_empty());
        let fan: Vec<f32> = room(48_000, 4000, &[], 0.0)
            .iter()
            .map(|s| s * 60.0)
            .collect();
        assert!(found(&fan, 48_000, 1).is_empty());
    }

    /// Scores with these kinds above nothing.
    fn scores(some: &[(usize, f32)]) -> Vec<f32> {
        let mut all = vec![0.0; KINDS];
        for (i, s) in some {
            all[*i] = *s;
        }
        all
    }

    #[test]
    fn it_knows_a_click_by_itself_and_his_own_after_a_lesson() {
        let mut known = Known::default();
        assert_eq!(known.which(&scores(&[(SNAP, 0.6)])), Some(Trigger::Snap));
        // a real recording: the model hears a slap in it as well
        let click = scores(&[(HANDS, 0.96), (SLAP, 0.8), (SNAP, 0.74), (CLAP, 0.03)]);
        assert_eq!(known.which(&click), Some(Trigger::Snap));
        let clap = scores(&[(CLAP, 0.4), (SNAP, 0.1)]);
        assert_eq!(known.which(&clap), Some(Trigger::Clap));
        // his clap sounds like a door to the model
        let his = |x: f32| scores(&[(348, 0.3 + x), (352, 0.2), (461, 0.03), (CLAP, 0.04)]);
        assert_eq!(known.which(&his(0.0)), None);
        let mut lesson = Lesson {
            kind: Trigger::Clap,
            examples: Vec::new(),
            until: Instant::now() + Duration::from_secs(9),
        };
        assert!(lesson.take(&his(0.0)));
        assert!(
            !lesson.take(&scores(&[(0, 0.9), (1, 0.4)])),
            "he only said something"
        );
        for x in [0.02, 0.05, 0.08, 0.01] {
            assert!(!lesson.done());
            assert!(lesson.take(&his(x)));
        }
        assert!(lesson.done());
        known.learn(&Trigger::Clap, lesson.examples);
        assert_eq!(known.which(&his(0.04)), Some(Trigger::Clap));
        assert_eq!(
            known.which(&scores(&[(379, 0.7), (380, 0.4)])),
            None,
            "typing"
        );
        assert_eq!(known.which(&[]), None);
    }

    #[test]
    fn what_it_learned_survives_a_restart_and_a_broken_file_does_not_matter() {
        let dir = std::env::temp_dir().join(format!("bb-known-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut known = Known::default();
        known.learn(&Trigger::Snap, vec![shape(&scores(&[(SNAP, 0.5)]))]);
        known.save(&dir).unwrap();
        assert_eq!(Known::load(&dir), known);
        std::fs::write(dir.join(Known::FILE), r#"{"snap": [[1.0, 2.0]]}"#).unwrap();
        assert_eq!(Known::load(&dir), Known::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Cuts the sharp sounds out of recordings with the app's own code, for the model:
    /// BB_RAW=dir with 16 kHz .f32 files, BB_CUTS=dir for the result
    #[test]
    #[ignore = "needs recordings"]
    fn cut_real_recordings() {
        let (raw, cuts) = (
            std::env::var("BB_RAW").unwrap(),
            std::env::var("BB_CUTS").unwrap(),
        );
        let mut count = 0;
        for file in std::fs::read_dir(raw).unwrap().flatten() {
            let bytes = std::fs::read(file.path()).unwrap();
            let sound: Vec<f32> = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect();
            let name = file.file_name().to_string_lossy().replace(".wav.f32", "");
            // an open microphone has always heard something before
            let sound = [room(RATE, 1000, &[], 0.0), sound, vec![0.0; 8000]].concat();
            for (i, cut) in found(&sound, RATE, 1).into_iter().take(14).enumerate() {
                let cut = for_the_model(cut, RATE);
                let bytes: Vec<u8> = cut.iter().flat_map(|s| s.to_le_bytes()).collect();
                std::fs::write(format!("{cuts}/{name}.{i}.f32"), bytes).unwrap();
                count += 1;
            }
        }
        println!("{count} sharp sounds");
    }

    /// The other half: what the page said about them (one JSON list of [name, scores]) is judged
    /// with the app's own rules, with and without a lesson.
    #[test]
    #[ignore = "needs what the page said"]
    fn judge_real_recordings() {
        let text = std::fs::read_to_string(std::env::var("BB_SCORES").unwrap()).unwrap();
        let all: Vec<(String, Vec<f32>)> = serde_json::from_str(&text).unwrap();
        let kind = |name: &str| name.split('_').next().unwrap_or("").to_string();
        let recording = |name: &str| name.rsplit_once('.').map_or("", |p| p.0).to_string();
        let trigger = |k: &str| match k {
            "snap" => Some(Trigger::Snap),
            "clap" => Some(Trigger::Clap),
            _ => None,
        };
        let plain = Known::default();
        let mut table = std::collections::BTreeMap::new();
        for (name, scores) in &all {
            let row = table.entry(kind(name)).or_insert([0; 3]);
            row[0] += 1;
            row[1] += usize::from(plain.which(scores) == Some(Trigger::Snap));
            row[2] += usize::from(plain.which(scores) == Some(Trigger::Clap));
        }
        println!("without a lesson, single sounds [all, click, clap]: {table:?}");
        for wanted in ["snap", "clap"] {
            let mut by: std::collections::BTreeMap<String, Vec<&Vec<f32>>> = Default::default();
            for (name, scores) in all.iter().filter(|(n, _)| kind(n) == wanted) {
                by.entry(recording(name)).or_default().push(scores);
            }
            let (mut right, mut asked, mut false_ones, mut others, mut people) = (0, 0, 0, 0, 0);
            for sounds in by.values().filter(|s| s.len() >= Known::EXAMPLES + 2) {
                let mut lesson = Lesson {
                    kind: trigger(wanted).unwrap(),
                    examples: Vec::new(),
                    until: Instant::now(),
                };
                let mut rest = Vec::new();
                for s in sounds {
                    if lesson.done() || !lesson.take(s) {
                        rest.push(s);
                    }
                }
                if !lesson.done() || rest.is_empty() {
                    continue;
                }
                people += 1;
                let mut known = Known::default();
                known.learn(&lesson.kind, lesson.examples);
                asked += rest.len();
                right += rest
                    .iter()
                    .filter(|s| known.which(s) == Some(lesson.kind.clone()))
                    .count();
                for (_, s) in all.iter().filter(|(n, _)| trigger(&kind(n)).is_none()) {
                    others += 1;
                    false_ones += usize::from(known.which(s) == Some(lesson.kind.clone()));
                }
            }
            println!(
                "{wanted} after a lesson: {right} of {asked} found, {people} recordings; \
                 {:.2}% of other sharp sounds taken for it",
                false_ones as f32 * 100.0 / others as f32
            );
        }
    }
}
