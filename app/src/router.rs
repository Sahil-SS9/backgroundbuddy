//! One key for everything: works out what somebody means.
//!
//! What the words say comes first, and where the cursor is second. Clear cases are decided here
//! at once. For the others a model is asked, and if that does not help, the words are written
//! down: a sentence too much in a text box is undone in a second, an order that nobody gave
//! is not.

use crate::{local, shortcuts};

/// What is in front while somebody talks. `None`: this app does not tell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub app: String,
    /// The cursor is in something that can be written in.
    pub writable: Option<bool>,
    /// Some text is selected.
    pub selected: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meant {
    /// Write the words down.
    Write,
    /// Change the selected text.
    Rewrite,
    /// Answer about what is on the screen.
    See,
    /// Do something, or answer a question.
    Act,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    /// None: the words alone do not settle it.
    pub meant: Option<Meant>,
    /// The words without the name that was called.
    pub words: String,
}

/// Names that call the assistant. They stand first, and never belong to a text.
/// The first ones are also what speech recognition makes of "Hermes".
const NAMES: [&str; 8] = [
    "hermes",
    "hermès",
    "hermis",
    "herms",
    "jarvis",
    "buddy",
    "backgroundbuddy",
    "computer",
];
const CALLS: [&str; 5] = ["hey", "hi", "ok", "okay", "hello"];

/// Said about a text that is selected.
const CHANGE: [&str; 24] = [
    "make",
    "rewrite",
    "rephrase",
    "fix",
    "correct",
    "translate",
    "shorten",
    "shorter",
    "longer",
    "turn",
    "change",
    "format",
    "simplify",
    "expand",
    "cut",
    "replace",
    "add",
    "remove",
    "put",
    "say",
    "convert",
    "tidy",
    "polish",
    "summarise",
];

/// What a shortcut can be set off by, as he would say it.
const GESTURES: [&str; 17] = [
    "shortcut",
    "shortcuts",
    "gesture",
    "gestures",
    "click",
    "clicks",
    "snap",
    "clap",
    "claps",
    "swipe",
    "swipes",
    "nod",
    "wave",
    "shake",
    "fingers",
    "finger",
    "clapping",
];

/// How an order or a question begins, in a text box as well.
const ORDERS: [&str; 87] = [
    "put",
    "enter",
    "untick",
    "uncheck",
    "choose",
    "click",
    "fill",
    "press",
    "select",
    "tick",
    "any",
    "did",
    "learn",
    "every",
    "forget",
    "hide",
    "if",
    "let",
    "maximise",
    "maximize",
    "minimise",
    "minimize",
    "scroll",
    "skip",
    "whenever",
    "add",
    "answer",
    "archive",
    "ask",
    "book",
    "bring",
    "buy",
    "calculate",
    "call",
    "can",
    "cancel",
    "check",
    "close",
    "copy",
    "could",
    "create",
    "delete",
    "do",
    "does",
    "download",
    "email",
    "explain",
    "find",
    "get",
    "give",
    "go",
    "how",
    "is",
    "launch",
    "list",
    "look",
    "make",
    "message",
    "move",
    "mute",
    "open",
    "order",
    "pause",
    "play",
    "please",
    "print",
    "read",
    "remind",
    "reply",
    "run",
    "schedule",
    "search",
    "send",
    "set",
    "show",
    "start",
    "stop",
    "summarise",
    "switch",
    "take",
    "tell",
    "text",
    "turn",
    "what",
    "whats",
    "when",
    "who",
];

fn plain(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace(['\'', '’'], "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// "Hey Hermes, open Spotify" is called, and "open Spotify" is what is left.
fn called(text: &str) -> Option<String> {
    let mut rest = text.trim_start();
    for _ in 0..2 {
        let end = rest
            .find(|c: char| !c.is_alphanumeric())
            .unwrap_or(rest.len());
        let word = rest[..end].to_lowercase();
        let after = rest[end..].trim_start_matches(|c: char| !c.is_alphanumeric());
        if NAMES.contains(&word.as_str()) {
            return (!after.is_empty()).then(|| after.to_string());
        }
        if !CALLS.contains(&word.as_str()) {
            return None;
        }
        rest = after;
    }
    None
}

/// "Can you tell me what's on my screen?" is "what's on my screen?" with good manners.
fn politely(words: &[String]) -> &[String] {
    let manners = [
        "can", "could", "would", "will", "you", "please", "just", "quickly", "tell", "show", "me",
    ];
    let start = words
        .iter()
        .position(|w| !manners.contains(&w.as_str()))
        .unwrap_or(words.len());
    &words[start..]
}

/// Does this sentence point at something on the screen?
fn points(words: &[String]) -> bool {
    let words = politely(words);
    let has = |list: &[&str]| words.iter().any(|w| list.contains(&w.as_str()));
    let screen = words.windows(2).any(|w| {
        ["my", "the"].contains(&w[0].as_str())
            && ["screen", "window", "page"].contains(&w[1].as_str())
    });
    let this = has(&["this", "these", "here"]);
    let asks = words.first().is_some_and(|w| {
        [
            "what",
            "whats",
            "which",
            "who",
            "whos",
            "where",
            "why",
            "how",
            "is",
            "are",
            "does",
            "explain",
            "summarise",
            "summarize",
            "read",
            "describe",
            "translate",
            "look",
        ]
        .contains(&w.as_str())
    });
    asks && (this || screen)
}

fn words_of_screen(words: &[String]) -> bool {
    words.windows(3).any(|w| {
        ["on", "at"].contains(&w[0].as_str())
            && ["my", "the", "this"].contains(&w[1].as_str())
            && w[2] == "screen"
    })
}

pub fn decide(text: &str, place: &Place) -> Decision {
    let name = called(text);
    let was_called = name.is_some();
    let words = name.unwrap_or_else(|| text.trim().to_string());
    let said = plain(&words);
    let done = |meant| Decision {
        meant,
        words: words.clone(),
    };
    let first = said.first().map_or("", String::as_str);
    let selected = place.selected == Some(true);

    if selected {
        let polite = ["can", "could", "please"].contains(&first);
        let near = if polite { 4 } else { 1 };
        if said.iter().take(near).any(|w| CHANGE.contains(&w.as_str())) {
            return done(Some(Meant::Rewrite));
        }
    }
    if local::match_open(&words).is_some()
        || shortcuts::direct(&words).is_some()
        || shortcuts::asks_what_was_missed(&words)
        || shortcuts::asks_to_undo(&words)
    {
        return done(Some(Meant::Act));
    }
    // "on my screen" leaves no doubt, wherever the cursor is
    let screen = words_of_screen(&said);
    if screen && points(&said) {
        return done(Some(Meant::See));
    }
    // "what shortcuts do I have", "forget my clap shortcut"
    let has = |w: &str| said.iter().any(|s| s == w);
    if (has("shortcut") || has("shortcuts")) && (has("my") || has("i")) && !selected {
        return done(Some(Meant::Act));
    }
    // "learn my finger click", "forget the swipe"
    let keeps = ["learn", "teach", "forget", "remove", "delete", "pause"].contains(&first);
    if keeps && said.len() <= 8 && !selected && said.iter().any(|w| GESTURES.contains(&w.as_str()))
    {
        return done(Some(Meant::Act));
    }
    if ["type", "dictate"].contains(&first) && place.writable != Some(false) {
        return done(Some(Meant::Write));
    }
    if was_called {
        return done(Some(if points(&said) {
            Meant::See
        } else {
            Meant::Act
        }));
    }
    // nowhere to write: it can only be a question or an order
    if place.writable == Some(false) && !selected {
        if points(&said) {
            return done(Some(Meant::See));
        }
        let asks = [
            "what", "whats", "which", "who", "where", "why", "how", "is", "explain",
        ];
        if !asks.contains(&first) {
            return done(Some(Meant::Act));
        }
    }
    // "Click the link I sent you" is for somebody else. Doing it would be worse than typing an
    // order: a word too many is quickly deleted.
    let line = said.join(" ");
    let to_somebody = ["i sent you", "let me know", "what you think", "i sent over"];
    if place.writable == Some(true) && !selected && to_somebody.iter().any(|p| line.contains(p)) {
        return done(Some(Meant::Write));
    }
    // Most of what is dictated begins like neither an order nor a question. That needs no model,
    // so it is not made to wait for one.
    if place.writable == Some(true) && !selected && !ORDERS.contains(&first) {
        return done(Some(Meant::Write));
    }
    done(None)
}

/// The same without a key. Only what nobody would say to somebody else is decided at once.
pub fn decide_free(text: &str, named: bool, place: &Place) -> Decision {
    let nowhere = Place {
        writable: None,
        ..place.clone()
    };
    let decision = decide(text, &nowhere);
    let sure = shortcuts::direct(&decision.words).is_some()
        || shortcuts::asks_what_was_missed(&decision.words)
        || words_of_screen(&plain(&decision.words));
    if named || sure || decision.meant.is_none() {
        return decision;
    }
    Decision {
        meant: None,
        ..decision
    }
}

pub const SYSTEM: &str = "A person talks to their computer. Decide what the words are for. \
Answer with one word, or with OPEN and a name.\n\
WRITE: the words are text to be typed where the cursor is, for example a message to somebody \
else, a sentence of a document, a note, or a search. A request that they would send to the person \
they are writing to is WRITE.\n\
REWRITE: an instruction for changing the text that is selected.\n\
SEE: a question or request that can only be answered by looking at what is on the screen now.\n\
OPEN name: an order to open or start one app or website and nothing more, for example OPEN \
Spotify or OPEN bbc.co.uk.\n\
DO: an order to operate an app or a website on this computer, as the person would with mouse and \
keyboard: going somewhere in it, looking for, playing or writing something in it, pressing \
something or filling in a field that they name, or several things one after the other. Also when something is to be opened and then \
more is to happen.\n\
ACT: any other order or question for the assistant itself, such as finding, playing, sending, \
reminding, scheduling, or a fact to look up; changing the windows, scrolling, music and sound; \
or saying what the computer should do when they click their fingers, clap, swipe, nod, say something \
or get a message.\n\
If the cursor is in a text box and the sentence could be a part of a text, answer WRITE.";

pub fn question(text: &str, place: &Place) -> String {
    let cursor = match (place.writable, place.selected) {
        (_, Some(true)) => "in a text box, and some text is selected",
        (Some(true), _) => "in a text box, nothing is selected",
        (Some(false), _) => "not in a text box, so nothing can be typed",
        (None, _) => "unknown",
    };
    format!(
        "App in front: {}\nCursor: {cursor}\nWords: {text}",
        place.app
    )
}

/// The same without a key. That the cursor is in a text says nothing then: nobody dictates by accident.
pub fn question_free(text: &str, place: &Place) -> String {
    let nowhere = Place {
        writable: None,
        ..place.clone()
    };
    question(text, &nowhere)
}

/// "OPEN Brave" is "open Brave", as somebody would say it. Only a name that was really said counts.
pub fn opens(answer: &str, said: &str) -> Option<String> {
    let name = answer.trim().strip_prefix("OPEN ")?.trim();
    let (named, said) = (plain(name), plain(said));
    let order = format!("open {name}");
    // "Open Discord and go to the war room" is more than opening Discord. Whatever else was said
    // must not get lost.
    let small = [
        "open", "up", "start", "launch", "the", "a", "an", "my", "app", "browser", "website",
        "site", "page", "please", "can", "could", "you", "hey", "hermes", "for", "me", "now",
        "just", "go", "to", "i", "want", "need", "would", "like", "lets", "let", "us", "ok",
        "okay", "so", "bring", "show", "get", "on", "computer", "laptop", "it", "again", "window",
        "new", "pull", "load",
    ];
    let more = said
        .iter()
        .filter(|w| !named.contains(w) && !small.contains(&w.as_str()))
        .count();
    let joined = said.iter().any(|w| w == "and" || w == "then");
    let all = named.iter().any(|w| said.contains(w)) && local::match_open(&order).is_some();
    (all && more <= if joined { 0 } else { 2 }).then_some(order)
}

/// "Stop", and nothing else.
pub fn is_stop(said: &str) -> bool {
    let words = plain(said);
    let extra = [
        "hey", "okay", "ok", "buddy", "hermes", "please", "now", "it", "that", "no",
    ];
    let left: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .filter(|w| !extra.contains(w))
        .collect();
    let stops = [
        "stop",
        "cancel",
        "halt",
        "abort",
        "stop stop",
        "never mind",
        "nevermind",
    ];
    words.len() <= 5 && stops.contains(&left.join(" ").as_str())
}

/// He is done with it for now.
pub fn is_goodbye(said: &str) -> bool {
    let line = plain(said).join(" ");
    let line = line.trim_end_matches(" buddy").trim_end_matches(" hermes");
    let byes = [
        "go to sleep",
        "stop listening",
        "goodbye",
        "good bye",
        "bye",
        "bye bye",
        "sleep",
        "sleep now",
        "thats all",
        "that is all",
        "thats all for now",
        "thanks thats all",
        "thank you thats all",
        "you can sleep now",
        "good night",
    ];
    byes.contains(&line)
}

/// Added to what the model knows when no key was held: the words may be for anybody.
pub const FREE: &str = "\n\
NOT: the words are not meant for the computer. The microphone is open all the time, so it hears talk with \
other people, phone calls, meetings, films, music and somebody thinking aloud. A sentence is for the \
computer if it asks for something that a computer or an assistant can do or answer.\n\
No key was held. So answer WRITE only if they say that something is to be written, typed or dictated, and NOT \
for anything else that is only a statement or part of a conversation.";

/// Without a key: what is it for? None: for somebody else. `named`: he called it, so it is for it.
pub fn settle_free(answer: &str, said: &str, named: bool, place: &Place) -> Option<Meant> {
    let word = answer.trim().to_uppercase();
    let word = word.trim_matches(|c: char| !c.is_alphabetic());
    let first = plain(said).into_iter().next().unwrap_or_default();
    let dictates = ["type", "write", "dictate"].contains(&first.as_str());
    match word {
        "NOT" | "" if !named => None,
        // a message to somebody is work for it, and nothing that is typed where the cursor is
        "WRITE"
            if ["reply", "answer", "send", "email", "message", "text"]
                .contains(&first.as_str()) =>
        {
            Some(Meant::Act)
        }
        // plain talk must never end up in the text that he is working on
        "WRITE" if !dictates && !named => None,
        "WRITE" if !dictates => Some(Meant::Act),
        "NOT" | "" => Some(Meant::Act),
        _ => Some(settle(answer, place)),
    }
}

/// The answer to a question of ours. Only a sentence that is nothing else counts: "yes, and then
/// tell Anna" is no answer to be sure of.
pub fn yes_or_no(said: &str) -> Option<bool> {
    let line = plain(said).join(" ");
    let yes = [
        "yes",
        "yes please",
        "yeah",
        "yep",
        "yes do it",
        "do it",
        "go ahead",
        "yes go ahead",
        "sure",
        "yes send it",
        "send it",
        "confirm",
        "approve",
        "ok",
        "okay",
        "yes you can",
        "please do",
    ];
    let no = [
        "no",
        "nope",
        "no thanks",
        "no thank you",
        "dont",
        "do not",
        "no dont",
        "cancel",
        "stop",
        "leave it",
        "no leave it",
        "never mind",
        "nevermind",
        "not now",
    ];
    if yes.contains(&line.as_str()) {
        Some(true)
    } else if no.contains(&line.as_str()) {
        Some(false)
    } else {
        None
    }
}

/// Something to do with the mouse and the keyboard. An order that only opens something, but with
/// more words than that needs, is one as well.
pub fn operates(answer: &str, said: &str) -> bool {
    let answer = answer.trim();
    if let Some(name) = answer.strip_prefix("OPEN ") {
        let said = plain(said);
        return plain(name).iter().any(|w| said.contains(w));
    }
    answer
        .trim_matches(|c: char| !c.is_alphabetic())
        .eq_ignore_ascii_case("do")
}

/// The model's word, unless it is impossible here. Without a usable one the words are written
/// down where that can be done.
pub fn settle(answer: &str, place: &Place) -> Meant {
    let answer = answer.trim().to_uppercase();
    let nowhere = place.writable == Some(false);
    match answer.trim_matches(|c: char| !c.is_alphabetic()) {
        "REWRITE" if place.selected != Some(false) => Meant::Rewrite,
        "SEE" => Meant::See,
        "ACT" | "DO" => Meant::Act,
        open if open.starts_with("OPEN ") => Meant::Act,
        "WRITE" if !nowhere => Meant::Write,
        _ if nowhere => Meant::Act,
        _ => Meant::Write,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(app: &str, cursor: &str) -> Place {
        Place {
            app: app.into(),
            writable: Some(cursor != "nothing"),
            selected: Some(cursor.contains("selected")),
        }
    }

    fn sentences() -> Vec<(String, Place, Meant, String)> {
        include_str!("../testdata/routes.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .map(|line| {
                let p: Vec<&str> = line.split('|').collect();
                let meant = match p[3] {
                    "write" => Meant::Write,
                    "rewrite" => Meant::Rewrite,
                    "see" => Meant::See,
                    "act" => Meant::Act,
                    other => panic!("{other}"),
                };
                (p[0].into(), place(p[1], p[2]), meant, p[4].into())
            })
            .collect()
    }

    #[test]
    fn stop_and_goodbye_are_short() {
        for said in [
            "Stop!",
            "Hey Buddy, stop.",
            "Okay stop now",
            "Cancel that.",
            "Never mind.",
        ] {
            assert!(is_stop(said), "{said}");
        }
        for said in [
            "Stop the music",
            "Don't stop",
            "When does the bus stop?",
            "No",
            "Yes",
        ] {
            assert!(!is_stop(said), "{said}");
        }
        assert!(is_goodbye("That's all, thanks.") || is_goodbye("Thanks, that's all."));
        assert!(is_goodbye("Go to sleep, buddy") && !is_goodbye("Say goodbye to Anna"));
    }

    #[test]
    fn without_a_key_plain_talk_is_never_written_anywhere() {
        let doc = place("Word", "text");
        for (answer, said, named, meant) in [
            ("NOT", "I'll be home at six", false, None),
            ("WRITE", "I'll be home at six", false, None),
            ("", "whatever", false, None),
            (
                "WRITE",
                "Type I'll be home at six",
                false,
                Some(Meant::Write),
            ),
            ("ACT", "What's the weather?", false, Some(Meant::Act)),
            ("DO", "Go to the war room", false, Some(Meant::Act)),
            (
                "WRITE",
                "Reply to Tom that one is fine",
                false,
                Some(Meant::Act),
            ),
            ("NOT", "Send me a card, love", false, None),
            ("NOT", "What's the weather?", true, Some(Meant::Act)),
            ("WRITE", "the weather tomorrow", true, Some(Meant::Act)),
        ] {
            assert_eq!(
                settle_free(answer, said, named, &doc),
                meant,
                "{answer} {said}"
            );
        }
    }

    #[test]
    fn only_a_plain_yes_is_a_yes() {
        for (said, meant) in [
            ("Yes.", Some(true)),
            ("Yes, please!", Some(true)),
            ("Go ahead.", Some(true)),
            ("No, don't.", Some(false)),
            ("Stop!", Some(false)),
            ("Yes, and then tell Anna.", None),
            ("Yesterday", None),
            ("", None),
        ] {
            assert_eq!(yes_or_no(said), meant, "{said}");
        }
    }

    /// Three of his requests on 27 December ended with an open app and nothing else.
    #[test]
    fn what_comes_after_opening_is_never_lost() {
        for said in [
            "Open Discord and go to the war room.",
            "Can you open up Chrome, then find me a video about Rust?",
            "Open YouTube and play lo-fi beats",
        ] {
            let name = ["Discord", "Chrome", "YouTube"]
                .iter()
                .find(|n| said.contains(*n));
            let answer = format!("OPEN {}", name.unwrap());
            assert_eq!(opens(&answer, said), None, "{said}");
            assert!(operates(&answer, said), "{said}");
        }
        assert!(opens("OPEN Brave", "Get me a fresh Brave going, would you?").is_some());
        assert!(
            !operates("OPEN Calculator", "Get me Brave"),
            "nobody said that"
        );
        assert!(operates("DO.", "x") && !operates("DOCUMENT", "x") && !operates("ACT", "x"));
    }

    /// Whatever is decided without a model has to be right: nobody checks it afterwards.
    #[test]
    fn what_is_decided_at_once_is_never_wrong() {
        for (_, place, meant, said) in sentences() {
            if let Some(found) = decide(&said, &place).meant {
                assert_eq!(found, meant, "{said} ({place:?})");
            }
        }
    }

    #[test]
    fn calling_it_by_name_is_never_written_down() {
        let slack = place("Slack", "text");
        let d = decide("Hey Hermes, what's on my calendar today?", &slack);
        assert_eq!(d.meant, Some(Meant::Act));
        assert_eq!(d.words, "what's on my calendar today?");
        // talking about it is not calling it
        assert_eq!(
            decide("Hermes is great, try it.", &slack).words,
            "is great, try it."
        );
        assert_eq!(
            decide("I told Hermes about it.", &slack).meant,
            Some(Meant::Write)
        );
    }

    /// The sentences of scripts/TEST-STEPS.txt, also where an app does not tell about its cursor.
    #[test]
    fn the_test_sheet_needs_no_model() {
        let notepad = place("Notepad", "text");
        let selected = place("Notepad", "text, some of it selected");
        let page = place("Google Chrome", "nothing");
        for (said, place, meant) in [
            ("Hello, this is a test.", &notepad, Meant::Write),
            ("Make this more polite.", &selected, Meant::Rewrite),
            ("Open Chrome.", &notepad, Meant::Act),
            (
                "Open a new Brave browser. Open a new Brave browser.",
                &notepad,
                Meant::Act,
            ),
            ("Go to youtube.com.", &Place::default(), Meant::Act),
            ("What's on my screen?", &page, Meant::See),
            ("What’s on my screen?", &Place::default(), Meant::See),
            ("Hermès, add a note saying hello.", &notepad, Meant::Act),
        ] {
            assert_eq!(decide(said, place).meant, Some(meant), "{said}");
        }
    }

    #[test]
    fn without_a_usable_answer_nothing_is_done() {
        let box_ = place("Slack", "text");
        for nonsense in ["", "I think it is a message", "DELETE"] {
            assert_eq!(settle(nonsense, &box_), Meant::Write, "{nonsense}");
        }
        assert_eq!(
            settle("rewrite", &box_),
            Meant::Write,
            "nothing is selected"
        );
        assert_eq!(settle(" Act.\n", &box_), Meant::Act);
        assert_eq!(
            settle("WRITE", &place("the desktop", "nothing")),
            Meant::Act
        );
        assert_eq!(settle("", &Place::default()), Meant::Write);
    }

    /// The score, with the real model behind the bridge:
    /// BB_PAIRING=pairing.json cargo test the_hundred_sentences -- --ignored --nocapture
    #[test]
    #[ignore = "needs a bridge with a model"]
    fn the_hundred_sentences() {
        let file = std::env::var("BB_PAIRING").expect("BB_PAIRING");
        let p: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let bridge =
            crate::bridge::Bridge::new(p["url"].as_str().unwrap(), p["token"].as_str().unwrap());
        let (mut right, mut all) = (std::collections::BTreeMap::new(), 0);
        let (mut asked, mut slow, mut risky) = (0, Vec::new(), 0);
        for (set, place, meant, said) in sentences() {
            let d = decide(&said, &place);
            let found = d.meant.unwrap_or_else(|| {
                asked += 1;
                let start = std::time::Instant::now();
                let answer = bridge
                    .chat(SYSTEM, &question(&d.words, &place), None)
                    .unwrap_or_default();
                slow.push(start.elapsed().as_millis());
                settle(&answer, &place)
            });
            all += 1;
            let score = right.entry(set.clone()).or_insert((0, 0));
            score.1 += 1;
            if found == meant {
                score.0 += 1;
            } else {
                risky += usize::from(found == Meant::Act && meant == Meant::Write);
                println!(
                    "wrong [{set}] {said} -> {found:?}, meant {meant:?} ({})",
                    place.app
                );
            }
        }
        slow.sort_unstable();
        println!(
            "right {right:?} of {all}; model asked {asked} times, middle {} ms, slowest {} ms; \
             text taken for an order: {risky}",
            slow[slow.len() / 2],
            slow[slow.len() - 1]
        );
    }

    /// BB_PAIRING=<file> cargo test open_microphone -- --ignored --nocapture
    #[test]
    #[ignore = "asks a real model"]
    fn open_microphone() {
        let file = std::env::var("BB_PAIRING").expect("BB_PAIRING");
        let pair: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let text = |k: &str| pair[k].as_str().unwrap().to_string();
        let bridge = crate::bridge::Bridge::new(&text("url"), &text("token"));
        let mut wrong = [0, 0];
        let lines = include_str!("../testdata/room.txt").lines();
        let lines: Vec<_> = lines.filter_map(|l| l.split_once('|')).collect();
        for where_ in [place("Chrome", "nothing"), place("Word", "text")] {
            for (whom, said) in &lines {
                let system = format!("{SYSTEM}{FREE}");
                let decision = decide_free(said, false, &where_);
                let answer = bridge.chat(&system, &question_free(said, &where_), None);
                let answer = answer.unwrap();
                let meant = decision
                    .meant
                    .or_else(|| settle_free(&answer, said, false, &where_));
                if meant.is_some() != (*whom == "for") {
                    wrong[usize::from(*whom == "for")] += 1;
                    println!(
                        "{whom}, taken for {meant:?} ({answer}), in {}: {said}",
                        where_.app
                    );
                }
            }
        }
        println!(
            "{} sentences: {} acted on by mistake, {} missed",
            lines.len() * 2,
            wrong[0],
            wrong[1]
        );
        let mut bad = 0;
        let lines = include_str!("../testdata/remarks.txt").lines().skip(1);
        let lines: Vec<Vec<&str>> = lines.map(|l| l.split('|').collect()).collect();
        for line in &lines {
            let [goal, said, right] = line[..] else {
                continue;
            };
            let found = crate::live::remark(said).unwrap_or_else(|| {
                let ask = format!("It is doing: {goal}\nThey say: {said}");
                let answer = bridge.chat(crate::live::REMARK_SYSTEM, &ask, None);
                crate::live::remark_from(&answer.unwrap())
            });
            let found = match found {
                crate::live::Remark::More => "more",
                crate::live::Remark::New => "new",
                crate::live::Remark::Stranger => "other",
                crate::live::Remark::Stop => "stop",
            };
            if found != right {
                bad += 1;
                println!("{right}, taken for {found}: {said} (while: {goal})");
            }
        }
        println!("remarks: {bad} wrong of {}", lines.len());
    }
}
