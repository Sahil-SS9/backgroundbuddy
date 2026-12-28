//! The laptop's own ear: small models that run on its processor (ONNX Runtime).
//!
//! It knows when somebody speaks (Silero VAD, MIT), whether a sentence begins with the name he has
//! given it, and roughly what is being said (Moonshine Tiny, MIT). Nothing that it hears leaves the
//! computer here. The files are in the folder `ears` next to the program.

use crate::audio::SPEECH_RATE;
use ort::environment::Environment;
use ort::session::{Session, SessionInputValue, SessionInputs};
use ort::value::{Tensor, ValueType};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const RATE: usize = SPEECH_RATE as usize;
/// The tokens around a sentence.
const START: i64 = 1;
const END: i64 = 2;
/// How much less likely than its own guess the name may be. Measured on 27 December 2026 with 21
/// voices and an hour of people reading aloud: 176 of 189 found, no false one.
const FITS: f32 = -3.0;

fn say(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Where the files are. Tests say it with BB_EARS.
fn folder(dir: &Path) -> PathBuf {
    std::env::var_os("BB_EARS").map_or_else(|| dir.join("ears"), PathBuf::from)
}

/// Loads the runtime once for the whole program. A second try gives the first answer.
fn runtime(dir: &Path) -> Result<Environment, String> {
    static DONE: OnceLock<Result<Environment, String>> = OnceLock::new();
    DONE.get_or_init(|| {
        let name = if cfg!(windows) {
            "onnxruntime.dll"
        } else {
            "libonnxruntime.so"
        };
        let file = dir.join(name);
        if !file.exists() {
            return Err(format!("{name} is missing in the folder “ears”"));
        }
        let ready = ort::environment::init_from(&file).map_err(say)?;
        // it would tell Microsoft that it is used
        ready
            .with_name("ears")
            .with_telemetry(false)
            .build()
            .map_err(say)
    })
    .clone()
}

fn open(ears: &Environment, file: &Path, threads: usize) -> Result<Session, String> {
    let builder = Session::builder(ears).map_err(say)?;
    let builder = builder.with_intra_threads(threads).map_err(say)?;
    let mut builder = builder.with_intra_op_spinning(false).map_err(say)?;
    builder.commit_from_file(file).map_err(say)
}

// ------------------------------------------------------------------ is somebody speaking?

/// Says for every 32 ms how likely it is that somebody speaks.
pub struct Vad {
    net: Session,
    state: Vec<f32>,
    /// The end of the last piece: it wants to hear that again.
    before: Vec<f32>,
}

impl Vad {
    pub const PIECE: usize = 512;
    const BEFORE: usize = 64;

    pub fn load(dir: &Path) -> Result<Self, String> {
        let dir = folder(dir);
        let ears = runtime(&dir)?;
        Ok(Self {
            net: open(&ears, &dir.join("vad.onnx"), 1)?,
            state: vec![0.0; 256],
            before: vec![0.0; Self::BEFORE],
        })
    }

    /// `piece`: 512 samples at 16 kHz.
    pub fn hear(&mut self, piece: &[f32]) -> Result<f32, String> {
        let mut sound = std::mem::take(&mut self.before);
        sound.extend_from_slice(piece);
        self.before = sound[sound.len() - Self::BEFORE..].to_vec();
        let state = std::mem::take(&mut self.state);
        let out = self
            .net
            .run(ort::inputs![
                "input" => Tensor::from_array(([1, sound.len()], sound)).map_err(say)?,
                "state" => Tensor::from_array(([2_usize, 1, 128], state)).map_err(say)?,
                "sr" => Tensor::from_array(([1_usize], vec![RATE as i64])).map_err(say)?,
            ])
            .map_err(say)?;
        self.state = out["stateN"]
            .try_extract_tensor::<f32>()
            .map_err(say)?
            .1
            .to_vec();
        let chance = out["output"].try_extract_tensor::<f32>().map_err(say)?.1;
        chance.first().copied().ok_or_else(|| "no answer".into())
    }
}

// ------------------------------------------------------------------ what is being said?

/// What the decoder remembers: a shape and numbers for each of its layers.
type Past = Vec<(String, Vec<i64>, Vec<f32>)>;

pub struct Words {
    encoder: Session,
    decoder: Session,
    /// The names and the fixed sizes of what the decoder remembers.
    layers: Vec<(String, i64, i64)>,
    letters: HashMap<i64, Vec<u8>>,
    pieces: HashMap<String, i64>,
    /// The name, in all the ways that it may be written.
    name: (String, Vec<Vec<i64>>),
}

struct Heard {
    shape: Vec<i64>,
    data: Vec<f32>,
}

impl Words {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let dir = folder(dir);
        let ears = runtime(&dir)?;
        let decoder = open(&ears, &dir.join("decoder.onnx"), 2)?;
        let mut layers = Vec::new();
        for input in decoder.inputs() {
            if !input.name().starts_with("past") {
                continue;
            }
            let ValueType::Tensor { shape, .. } = input.dtype() else {
                return Err("the speech model is not the right one".into());
            };
            layers.push((input.name().to_string(), shape[1], shape[3]));
        }
        let text = std::fs::read_to_string(dir.join("words.json")).map_err(say)?;
        let all: serde_json::Value = serde_json::from_str(&text).map_err(say)?;
        let special: Vec<i64> = all["added_tokens"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t["id"].as_i64())
            .collect();
        let (mut letters, mut pieces) = (HashMap::new(), HashMap::new());
        for (piece, number) in all["model"]["vocab"].as_object().into_iter().flatten() {
            let Some(number) = number.as_i64() else {
                continue;
            };
            let byte = piece
                .strip_prefix("<0x")
                .and_then(|p| p.strip_suffix('>'))
                .and_then(|p| u8::from_str_radix(p, 16).ok());
            let shown = match byte {
                Some(byte) => vec![byte],
                None if special.contains(&number) => Vec::new(),
                None => piece.replace('\u{2581}', " ").into_bytes(),
            };
            letters.insert(number, shown);
            pieces.insert(piece.clone(), number);
        }
        Ok(Self {
            encoder: open(&ears, &dir.join("encoder.onnx"), 2)?,
            decoder,
            layers,
            letters,
            pieces,
            name: (String::new(), Vec::new()),
        })
    }

    /// The words, or an empty text if there are none. `sound`: 16 kHz, one channel.
    pub fn read(&mut self, sound: &[f32]) -> Result<String, String> {
        // now and then it hears nothing in clear speech, and a moment of quiet in front helps
        for quiet in [0, RATE / 10] {
            let heard = self.listen(sound, quiet)?;
            // nobody speaks faster than this; without an end it could repeat itself for ever
            let most = sound.len() * 13 / (RATE * 2) + 8;
            let (tokens, _) = self.go_on(&heard, None, most)?;
            let bytes: Vec<u8> = tokens
                .iter()
                .filter_map(|t| self.letters.get(t))
                .flatten()
                .copied()
                .collect();
            let text = String::from_utf8_lossy(&bytes);
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            // music and noise come out as notes
            if text.chars().any(char::is_alphabetic) {
                return Ok(text);
            }
        }
        Ok(String::new())
    }

    /// Does this begin with his name for it? Compares how likely the name is with how likely the
    /// best guess is, so it does not matter how the model would have written it.
    pub fn begins_with(&mut self, sound: &[f32], name: &str) -> Result<bool, String> {
        if self.name.0 != name {
            self.name = (name.to_string(), self.spellings(name));
        }
        let ways = self.name.1.clone();
        if ways.is_empty() {
            return Ok(false);
        }
        let part = &sound[..sound.len().min(RATE * 22 / 10)];
        let heard = self.listen(part, RATE / 5)?;
        let longest = ways.iter().map(Vec::len).max().unwrap_or_default();
        let (_, best) = self.go_on(&heard, None, longest)?;
        for way in &ways {
            let (_, chances) = self.go_on(&heard, Some(way), way.len())?;
            let guess: f32 = best.iter().take(way.len()).sum();
            if chances.iter().sum::<f32>() - guess > FITS {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// "Hey Buddy", "Hey, buddy", "Hey buddy".
    fn spellings(&self, name: &str) -> Vec<Vec<i64>> {
        let words: Vec<String> = name.split_whitespace().map(str::to_lowercase).collect();
        let Some((first, rest)) = words.split_first() else {
            return Vec::new();
        };
        let first = crate::ui::upper_first(first);
        let high: Vec<String> = rest.iter().map(|w| crate::ui::upper_first(w)).collect();
        let mut ways = vec![
            format!("{first} {}", rest.join(" ")),
            format!("{first}, {}", rest.join(" ")),
            format!("{first} {}", high.join(" ")),
        ];
        ways.dedup();
        ways.iter()
            .filter_map(|way| self.tokens(way.trim()))
            .collect()
    }

    /// The longest pieces first, which is right for a few plain words.
    fn tokens(&self, text: &str) -> Option<Vec<i64>> {
        let marked = format!("\u{2581}{}", text.replace(' ', "\u{2581}"));
        let letters: Vec<char> = marked.chars().collect();
        let (mut at, mut out) = (0, Vec::new());
        while at < letters.len() {
            let found = (at + 1..=letters.len()).rev().find_map(|end| {
                let piece: String = letters[at..end].iter().collect();
                self.pieces.get(&piece).map(|n| (*n, end))
            });
            let (number, end) = found?;
            out.push(number);
            at = end;
        }
        Some(out)
    }

    fn listen(&mut self, sound: &[f32], quiet: usize) -> Result<Heard, String> {
        // quiet speech is heard badly
        let top = sound.iter().fold(0.01f32, |t, s| t.max(s.abs()));
        let mut all = vec![0.0; quiet];
        all.extend(sound.iter().map(|s| s * 0.9 / top));
        // less than this is too short for its first layers
        all.resize(all.len().max(RATE / 4), 0.0);
        let input = Tensor::from_array(([1, all.len()], all)).map_err(say)?;
        let out = self
            .encoder
            .run(ort::inputs!["input_values" => input])
            .map_err(say)?;
        let (shape, data) = out[0].try_extract_tensor::<f32>().map_err(say)?;
        Ok(Heard {
            shape: shape.to_vec(),
            data: data.to_vec(),
        })
    }

    /// Token after token, with how likely each of them was. `given`: these ones and no others.
    fn go_on(
        &mut self,
        heard: &Heard,
        given: Option<&[i64]>,
        most: usize,
    ) -> Result<(Vec<i64>, Vec<f32>), String> {
        let mut past: Past = self
            .layers
            .iter()
            .map(|(name, a, b)| (name.clone(), vec![1, *a, 0, *b], Vec::new()))
            .collect();
        let (mut token, mut tokens, mut chances) = (START, Vec::new(), Vec::new());
        for n in 0..most {
            let mut inputs: Vec<(String, SessionInputValue)> = vec![
                (
                    "input_ids".into(),
                    Tensor::from_array(([1_i64, 1], vec![token]))
                        .map_err(say)?
                        .into(),
                ),
                (
                    "encoder_hidden_states".into(),
                    Tensor::from_array((heard.shape.clone(), heard.data.clone()))
                        .map_err(say)?
                        .into(),
                ),
                (
                    "use_cache_branch".into(),
                    Tensor::from_array(([1_i64], vec![n > 0]))
                        .map_err(say)?
                        .into(),
                ),
            ];
            for (name, shape, data) in &past {
                let value = Tensor::from_array((shape.clone(), data.clone())).map_err(say)?;
                inputs.push((name.clone(), value.into()));
            }
            let out = self.decoder.run(SessionInputs::from(inputs)).map_err(say)?;
            let (shape, all) = out["logits"].try_extract_tensor::<f32>().map_err(say)?;
            let size = shape.last().copied().unwrap_or(1).max(1) as usize;
            let last = &all[all.len() - size..];
            let top = last.iter().copied().fold(f32::MIN, f32::max);
            let sum = last.iter().map(|l| (l - top).exp()).sum::<f32>().ln() + top;
            let next = match given {
                Some(given) => given[n],
                None => last.iter().position(|l| *l == top).unwrap_or(0) as i64,
            };
            chances.push(last.get(next as usize).copied().unwrap_or(f32::MIN) - sum);
            for (name, shape, data) in &mut past {
                // what it has heard stays the same after the first step
                if n == 0 || name.contains(".decoder.") {
                    let new = out[name.replace("past_key_values", "present").as_str()]
                        .try_extract_tensor::<f32>()
                        .map_err(say)?;
                    (*shape, *data) = (new.0.to_vec(), new.1.to_vec());
                }
            }
            if next == END {
                break;
            }
            tokens.push(next);
            token = next;
        }
        Ok((tokens, chances))
    }
}

/// The one for the whole program: it is loaded when it is first needed, and takes its turns.
static WORDS: Mutex<Option<Words>> = Mutex::new(None);

pub fn with_words<R>(
    dir: &Path,
    ask: impl FnOnce(&mut Words) -> Result<R, String>,
) -> Result<R, String> {
    let mut words = WORDS.lock().unwrap_or_else(|e| e.into_inner());
    if words.is_none() {
        *words = Some(Words::load(dir)?);
    }
    words.as_mut().map_or_else(|| Err("not loaded".into()), ask)
}

/// Can this be a name? A short one is said all day long.
pub fn usable(name: &str) -> Result<(), &'static str> {
    let words: Vec<&str> = name.split_whitespace().collect();
    let letters = name.chars().filter(|c| c.is_alphabetic()).count();
    if words.len() < 2 || letters < 6 {
        return Err("That name is too short. Take two words, for example “Hey Buddy”");
    }
    if words.len() > 4 || name.chars().count() > 30 {
        return Err("That name is too long. Two or three words are best");
    }
    let plain = |c: char| c.is_ascii_alphabetic() || c == ' ' || c == '\'';
    if !name.chars().all(plain) {
        return Err("Only plain letters can be in the name");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_not_something_that_is_said_all_day() {
        for good in ["Hey Buddy", "okay computer", "Hello Jarvis"] {
            assert!(usable(good).is_ok(), "{good}");
        }
        for bad in ["Buddy", "hi yo", "", "Hey 2 You", "one two three four five"] {
            assert!(usable(bad).is_err(), "{bad}");
        }
    }

    /// BB_EARS=<folder> BB_SOUNDS=<folder of 16 kHz wavs>: prints what it hears, and whether it
    /// begins with the name.
    #[test]
    #[ignore = "needs the speech models"]
    fn read_real_sounds() {
        let dir = PathBuf::new();
        let mut files: Vec<_> = std::fs::read_dir(std::env::var("BB_SOUNDS").unwrap())
            .unwrap()
            .map(|f| f.unwrap().path())
            .collect();
        files.sort();
        for file in files {
            let mut wav = hound::WavReader::open(&file).unwrap();
            let sound: Vec<f32> = wav
                .samples::<i16>()
                .flatten()
                .map(|s| f32::from(s) / 32768.0)
                .collect();
            let at = std::time::Instant::now();
            let text = with_words(&dir, |w| w.read(&sound)).unwrap();
            let (read, at) = (at.elapsed().as_millis(), std::time::Instant::now());
            let named = with_words(&dir, |w| w.begins_with(&sound, "Hey Buddy")).unwrap();
            let mut vad = Vad::load(&dir).unwrap();
            let (pieces, _) = sound.as_chunks::<{ Vad::PIECE }>();
            let speech = pieces.iter().filter(|p| vad.hear(*p).unwrap() > 0.5);
            let speech = speech.count();
            println!(
                "{}|{named}|{}|{speech}|{read}|{}",
                file.file_stem().unwrap().to_string_lossy(),
                text,
                at.elapsed().as_millis()
            );
        }
    }

    /// BB_EARS=<folder> BB_SOUND=<wav>: what it hears of the first 1, 2, 3 ... seconds, and the first step.
    #[test]
    #[ignore = "needs the speech models"]
    fn read_it_while_it_is_said() {
        let mut wav = hound::WavReader::open(std::env::var("BB_SOUND").unwrap()).unwrap();
        let sound: Vec<f32> = wav
            .samples::<i16>()
            .flatten()
            .map(|s| f32::from(s) / 32768.0)
            .collect();
        for end in (RATE..sound.len()).step_by(RATE * 64 / 100) {
            let text = with_words(&PathBuf::new(), |w| w.read(&sound[..end])).unwrap();
            println!(
                "{:.1} s|{text}|{:?}",
                end as f32 / RATE as f32,
                crate::live::first_step(&text)
            );
        }
    }
}
