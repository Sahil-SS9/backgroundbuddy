//! Its voice. What it has to say goes to the speech service behind the bridge and is played here.
//! The newest thing to say wins, and it is quiet at once when he talks.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Goes up with everything that is said or hushed, so an older one knows that it is over.
static TURN: AtomicU64 = AtomicU64::new(0);
/// Until when the loudspeaker is busy.
static UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
/// What it says all the time, kept so that it comes without a wait.
static KEPT: OnceLock<Mutex<Kept>> = OnceLock::new();
type Kept = Vec<(String, Vec<u8>)>;

/// The last things that it said, in small letters: the microphone hears them too.
static MINE: Mutex<Vec<(Instant, Vec<String>)>> = Mutex::new(Vec::new());
const REMEMBERS: Duration = Duration::from_secs(40);

fn plain(text: &str) -> Vec<String> {
    let text = text.to_lowercase().replace(['\'', '’'], "");
    let words = text.split(|c: char| !c.is_alphanumeric());
    words
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn remember_mine(words: &str) {
    let mut mine = MINE.lock().unwrap();
    mine.retain(|(at, _)| at.elapsed() < REMEMBERS);
    mine.push((Instant::now(), plain(words)));
}

#[cfg(test)]
pub fn remember(words: &str) {
    remember_mine(words);
}

/// Are these words what it has just said itself, as a microphone hears them?
pub fn was_mine(words: &str) -> bool {
    let heard = plain(words);
    let mine = MINE.lock().unwrap();
    let recent = mine.iter().filter(|(at, _)| at.elapsed() < REMEMBERS);
    let said: Vec<&String> = recent.flat_map(|(_, w)| w).collect();
    let same = heard.iter().filter(|w| said.contains(w)).count();
    // a word that was heard wrongly here and there does not make it somebody else
    !heard.is_empty() && same * 10 >= heard.len() * 7
}

/// Longer than this nobody wants to be read to. The rest stands on the glass.
const MOST: usize = 420;

/// Is it talking now? A moment longer than the sound, for the room to be quiet again.
pub fn is_talking() -> bool {
    UNTIL.lock().unwrap().is_some_and(|t| Instant::now() < t)
}

pub fn hush() {
    TURN.fetch_add(1, Ordering::SeqCst);
    if UNTIL.lock().unwrap().take().is_some() {
        crate::platform::play(None);
    }
}

/// `get` makes a WAV file of words. It does not wait for the end.
pub fn say(
    text: &str,
    who: &str,
    get: impl FnOnce(&str) -> Result<Vec<u8>, String> + Send + 'static,
) {
    let words = aloud(text);
    if words.is_empty() {
        return;
    }
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    let key = format!("{who}: {words}");
    std::thread::spawn(move || {
        let start = Instant::now();
        let store = KEPT.get_or_init(Mutex::default);
        let known = store
            .lock()
            .unwrap()
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, w)| w.clone());
        let wav = match known.map_or_else(|| get(&words), Ok) {
            Ok(wav) => wav,
            Err(why) => return crate::logging::note(&format!("no voice: {why}")),
        };
        if key.len() < 40 {
            let mut store = store.lock().unwrap();
            if !store.iter().any(|(k, _)| *k == key) && store.len() < 40 {
                store.push((key, wav.clone()));
            }
        }
        if TURN.load(Ordering::SeqCst) != turn {
            return;
        }
        let ms = crate::audio::wav_duration_ms(&wav).unwrap_or(0);
        *UNTIL.lock().unwrap() = Some(Instant::now() + Duration::from_millis(ms + 350));
        remember_mine(&words);
        crate::platform::play(Some(wav));
        let waited = start.elapsed().as_millis();
        crate::logging::note(&format!(
            "spoke for {ms} ms, {waited} ms after it was ready to"
        ));
    });
}

/// As somebody would say it: no stars, no addresses, and not longer than one listens.
fn aloud(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let word = word.trim_matches(['*', '`', '#', '_', '|', '•']);
        if word.starts_with("http://") || word.starts_with("https://") {
            out.push("a link".into());
        } else if !word.is_empty() && word != "-" {
            out.push(word.to_string());
        }
    }
    let line = out.join(" ");
    if line.chars().count() <= MOST {
        return line;
    }
    let cut: String = line.chars().take(MOST).collect();
    let end = cut.rfind(['.', '!', '?', ';']).filter(|i| *i > MOST / 3);
    match end {
        Some(i) => cut[..=i].to_string(),
        None => cut
            .rsplit_once(' ')
            .map_or(cut.clone(), |(a, _)| a.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_knows_its_own_words() {
        let said = plain("Discord is open, and you are in the war room.");
        MINE.lock().unwrap().push((Instant::now(), said));
        assert!(was_mine("Discord is open and you're in the war room"));
        assert!(was_mine("in the war room"));
        assert!(!was_mine("No, go to the general channel instead"));
        assert!(!was_mine(""));
    }

    #[test]
    fn it_reads_like_a_person_and_stops_at_the_end_of_a_sentence() {
        assert_eq!(
            aloud("**Done.** See https://a.b/c - `ok`"),
            "Done. See a link ok"
        );
        assert_eq!(aloud("  \n "), "");
        let long = "This is a sentence. ".repeat(40);
        let said = aloud(&long);
        assert!(said.len() <= MOST && said.ends_with("sentence."));
        assert!(!aloud(&"word ".repeat(200)).ends_with(' '));
    }
}
