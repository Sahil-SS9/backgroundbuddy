//! The shortcut book: "when X happens, do Y", kept in the owner's own words.
//!
//! He makes, changes and removes shortcuts by voice. A model turns the sentence into operations;
//! everything it says is checked here, and what is not understood changes nothing. The same steps
//! are used when he wants something done right now.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    Snap,
    DoubleSnap,
    Clap,
    DoubleClap,
    SwipeDown,
    SwipeUp,
    SwipeLeft,
    SwipeRight,
    Nod,
    ShakeHead,
    Wave,
    /// He says exactly this.
    Said(String),
    MessageFrom(String),
    MessageIn(String),
    MessageAbout(String),
}

/// What has to be switched on for a trigger to be noticed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sense {
    Sounds,
    Camera,
    Messages,
}

impl Trigger {
    pub fn sense(&self) -> Option<Sense> {
        match self {
            Self::Snap | Self::DoubleSnap | Self::Clap | Self::DoubleClap => Some(Sense::Sounds),
            Self::Said(_) => None,
            Self::MessageFrom(_) | Self::MessageIn(_) | Self::MessageAbout(_) => {
                Some(Sense::Messages)
            }
            _ => Some(Sense::Camera),
        }
    }

    /// "When you click your fingers", without the "when".
    pub fn words(&self) -> String {
        match self {
            Self::Snap => "you click your fingers".into(),
            Self::DoubleSnap => "you click your fingers twice".into(),
            Self::Clap => "you clap".into(),
            Self::DoubleClap => "you clap twice".into(),
            Self::SwipeDown => "you swipe down".into(),
            Self::SwipeUp => "you swipe up".into(),
            Self::SwipeLeft => "you swipe left".into(),
            Self::SwipeRight => "you swipe right".into(),
            Self::Nod => "you nod".into(),
            Self::ShakeHead => "you shake your head".into(),
            Self::Wave => "you wave".into(),
            Self::Said(phrase) => format!("you say “{phrase}”"),
            Self::MessageFrom(name) => format!("{name} writes"),
            Self::MessageIn(app) => format!("a message comes in {app}"),
            Self::MessageAbout(words) => format!("a message is about “{words}”"),
        }
    }

    /// The same trigger, however it is spelled.
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Said(a), Self::Said(b))
            | (Self::MessageFrom(a), Self::MessageFrom(b))
            | (Self::MessageIn(a), Self::MessageIn(b))
            | (Self::MessageAbout(a), Self::MessageAbout(b)) => plain(a) == plain(b),
            _ => self == other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    MinimiseAll,
    MinimiseThis,
    MaximiseThis,
    CloseThis,
    BringBack,
    ScrollDown,
    ScrollUp,
    StopScrolling,
    PlayPause,
    NextTrack,
    PreviousTrack,
    VolumeUp,
    VolumeDown,
    Mute,
    /// Only for messages: say that it came.
    TellMe,
    /// An app or a website.
    Open(String),
    /// Clicking and typing in the window in front.
    Use(String),
    /// Anything else, for the assistant.
    Ask(String),
}

impl Step {
    /// What it does, or did, in a list of steps.
    pub fn words(&self) -> String {
        match self {
            Self::MinimiseAll => "minimise all windows".into(),
            Self::MinimiseThis => "minimise the window in front".into(),
            Self::MaximiseThis => "make the window in front large".into(),
            Self::CloseThis => "close the window in front".into(),
            Self::BringBack => "bring your windows back".into(),
            Self::ScrollDown => "scroll down".into(),
            Self::ScrollUp => "scroll up".into(),
            Self::StopScrolling => "stop scrolling".into(),
            Self::PlayPause => "play or pause the music".into(),
            Self::NextTrack => "play the next track".into(),
            Self::PreviousTrack => "play the previous track".into(),
            Self::VolumeUp => "turn the sound up".into(),
            Self::VolumeDown => "turn the sound down".into(),
            Self::Mute => "mute the sound".into(),
            Self::TellMe => "tell you".into(),
            Self::Open(name) => format!("open {name}"),
            Self::Use(text) => format!("in the window: “{text}”"),
            Self::Ask(text) => format!("ask Hermes: “{text}”"),
        }
    }

    /// For the log, which holds no words of his.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::MinimiseAll => "minimise all",
            Self::MinimiseThis => "minimise this",
            Self::MaximiseThis => "maximise",
            Self::CloseThis => "close",
            Self::BringBack => "bring back",
            Self::ScrollDown | Self::ScrollUp => "scroll",
            Self::StopScrolling => "stop scrolling",
            Self::PlayPause | Self::NextTrack | Self::PreviousTrack => "music",
            Self::VolumeUp | Self::VolumeDown | Self::Mute => "sound",
            Self::TellMe => "tell",
            Self::Open(_) => "open",
            Self::Use(_) => "use the window",
            Self::Ask(_) => "ask",
        }
    }

    /// What to say when it was done.
    pub fn done(&self) -> &'static str {
        match self {
            Self::MinimiseAll => "minimised all windows",
            Self::MinimiseThis => "minimised the window",
            Self::MaximiseThis => "made the window large",
            Self::CloseThis => "asked the window to close",
            Self::BringBack => "brought your windows back",
            Self::ScrollDown | Self::ScrollUp => "scrolling",
            Self::StopScrolling => "stopped scrolling",
            Self::PlayPause => "pressed play or pause",
            Self::NextTrack => "went to the next track",
            Self::PreviousTrack => "went to the previous track",
            Self::VolumeUp => "turned the sound up",
            Self::VolumeDown => "turned the sound down",
            Self::Mute => "pressed mute",
            Self::TellMe | Self::Open(_) | Self::Use(_) | Self::Ask(_) => "",
        }
    }

    /// A gesture can be a mistake. Alone it may only do what is undone in a second.
    pub fn needs_a_yes(&self) -> bool {
        matches!(self, Self::CloseThis)
    }
}

/// "minimise all windows, open Discord and scroll down"
pub fn in_words(steps: &[Step]) -> String {
    let words: Vec<String> = steps.iter().map(Step::words).collect();
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shortcut {
    pub when: Trigger,
    #[serde(rename = "do")]
    pub steps: Vec<Step>,
}

impl Shortcut {
    pub fn words(&self) -> String {
        format!("When {}: {}", self.when.words(), in_words(&self.steps))
    }
}

/// What a sentence about shortcuts, or about the desktop, comes down to.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    Do {
        #[serde(rename = "do")]
        steps: Vec<Step>,
    },
    Set {
        when: Trigger,
        #[serde(rename = "do")]
        steps: Vec<Step>,
    },
    Forget {
        when: Trigger,
    },
    ForgetAll,
    List,
    /// He wants to show his click or clap a few times, so that it is known.
    Teach {
        when: Trigger,
    },
    /// "What did I miss?"
    Missed,
    /// The last thing that was done here is taken back.
    Undo,
    Pause,
    Resume,
    Unclear {
        question: String,
    },
    /// Not for the desktop: the assistant takes it.
    Pass,
}

const MOST_STEPS: usize = 8;
const MOST_SHORTCUTS: usize = 60;
const LONGEST: usize = 300;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Book {
    pub paused: bool,
    /// These are off until he switches them on: they keep the microphone or the camera open, or
    /// read what others write to him.
    pub sounds: bool,
    pub camera: bool,
    pub messages: bool,
    pub shortcuts: Vec<Shortcut>,
}

impl Book {
    pub const FILE: &str = "shortcuts.json";

    pub fn load(dir: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(dir.join(Self::FILE)) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|_| {
            // it may be somebody's work with a typing mistake in it
            let _ = std::fs::write(dir.join("shortcuts.unreadable.json"), text);
            crate::logging::note("shortcuts.json could not be read; it is kept as it was");
            Self::default()
        })
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let say = |e: std::io::Error| format!("The shortcuts could not be saved: {e}");
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let draft = dir.join("shortcuts.json.new");
        std::fs::write(&draft, text).map_err(say)?;
        std::fs::rename(&draft, dir.join(Self::FILE)).map_err(say)
    }

    pub fn set(&mut self, shortcut: Shortcut) -> Result<(), String> {
        if let Some(old) = self
            .shortcuts
            .iter_mut()
            .find(|s| s.when.same(&shortcut.when))
        {
            *old = shortcut;
        } else if self.shortcuts.len() < MOST_SHORTCUTS {
            self.shortcuts.push(shortcut);
        } else {
            return Err(format!("{MOST_SHORTCUTS} shortcuts are the most."));
        }
        Ok(())
    }

    pub fn forget(&mut self, when: &Trigger) -> Option<Shortcut> {
        let at = self.shortcuts.iter().position(|s| s.when.same(when))?;
        Some(self.shortcuts.remove(at))
    }

    pub fn find(&self, when: &Trigger) -> Option<&Shortcut> {
        self.shortcuts.iter().find(|s| s.when.same(when))
    }

    /// The shortcut for exactly these words, if there is one.
    pub fn said(&self, words: &str) -> Option<&Shortcut> {
        self.find(&Trigger::Said(words.into()))
    }

    pub fn has(&self, sense: Sense) -> bool {
        self.shortcuts.iter().any(|s| s.when.sense() == Some(sense))
    }

    pub fn is_on(&self, sense: Sense) -> bool {
        match sense {
            Sense::Sounds => self.sounds,
            Sense::Camera => self.camera,
            Sense::Messages => self.messages,
        }
    }

    pub fn switch(&mut self, sense: Sense, on: bool) {
        match sense {
            Sense::Sounds => self.sounds = on,
            Sense::Camera => self.camera = on,
            Sense::Messages => self.messages = on,
        }
    }

    /// Is this to be watched for right now?
    pub fn listens(&self, sense: Sense) -> bool {
        // messages are kept for "what did I miss?" even without a shortcut
        !self.paused && self.is_on(sense) && (self.has(sense) || sense == Sense::Messages)
    }

    fn as_the_model_sees_it(&self) -> String {
        serde_json::to_string(&self.shortcuts).unwrap_or_default()
    }
}

fn plain(text: &str) -> String {
    text.to_lowercase()
        .replace(['\'', '’'], "")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Orders that need no model: said just like this, or a little more politely.
pub fn direct(words: &str) -> Option<Step> {
    let fillers = [
        "please", "can", "could", "you", "the", "my", "hermes", "just", "now", "for", "me",
    ];
    let said: Vec<String> = plain(words)
        .split(' ')
        .filter(|w| !fillers.contains(w))
        .map(|w| match w.strip_suffix("mize") {
            Some(root) => format!("{root}mise"),
            None => w.to_string(),
        })
        .collect();
    Some(match said.join(" ").as_str() {
        "minimise all windows"
        | "minimise all of windows"
        | "minimise everything"
        | "minimise all"
        | "minimise windows"
        | "minimise all open windows" => Step::MinimiseAll,
        "minimise this" | "minimise this window" | "minimise window" => Step::MinimiseThis,
        "maximise this" | "maximise this window" | "maximise window" => Step::MaximiseThis,
        "close this window" | "close window" => Step::CloseThis,
        "bring windows back" | "bring back windows" | "restore windows" => Step::BringBack,
        "scroll down" | "start scrolling" | "start scrolling down" | "keep scrolling" => {
            Step::ScrollDown
        }
        "scroll up" | "start scrolling up" => Step::ScrollUp,
        "stop scrolling" => Step::StopScrolling,
        "pause music" | "play music" | "resume music" | "stop music" | "pause song" => {
            Step::PlayPause
        }
        "next song" | "next track" | "skip song" | "skip this song" => Step::NextTrack,
        "previous song" | "previous track" | "last song" => Step::PreviousTrack,
        "mute sound" | "unmute sound" | "mute computer" | "mute volume" => Step::Mute,
        "volume up" | "turn volume up" | "turn up volume" => Step::VolumeUp,
        "volume down" | "turn volume down" | "turn down volume" => Step::VolumeDown,
        _ => return None,
    })
}

/// "Do I have any new emails?" is for the assistant, which can look into his mailbox. The
/// notifications of Windows are something else. "Tell me when Tom emails" is a shortcut.
pub fn asks_about_mail(words: &str) -> bool {
    let said = plain(words);
    let said: Vec<&str> = said.trim_start_matches("hermes ").split(' ').collect();
    let has = |list: &[&str]| said.iter().any(|w| list.contains(w));
    let asks = [
        "do",
        "did",
        "have",
        "has",
        "any",
        "anything",
        "check",
        "read",
        "what",
        "whats",
        "who",
        "is",
        "are",
        "show",
        "summarise",
        "summarize",
        "find",
        "how",
        "can",
        "could",
        "please",
    ];
    has(&[
        "email", "emails", "emailed", "mail", "mails", "inbox", "mailbox",
    ]) && asks.contains(&said[0])
        && !has(&[
            "when",
            "whenever",
            "if",
            "every",
            "stop",
            "shortcut",
            "shortcuts",
            "click",
            "clap",
            "button",
            "window",
            "field",
            "form",
            "open",
            "minimise",
            "minimize",
            "close",
        ])
}

/// "Can you undo that for me?"
pub fn asks_to_undo(words: &str) -> bool {
    let fillers = [
        "please", "can", "could", "you", "hermes", "just", "for", "me", "no", "wait", "oh", "that",
        "this", "it", "the", "last", "one", "thing", "change",
    ];
    let said = plain(words);
    let left: Vec<&str> = said.split(' ').filter(|w| !fillers.contains(w)).collect();
    left == ["undo"]
}

/// "What did I miss?" needs no model to be understood.
pub fn asks_what_was_missed(words: &str) -> bool {
    let said = plain(words);
    let said = said.trim_start_matches("hermes ");
    [
        "what did i miss",
        "what have i missed",
        "did i miss anything",
        "have i missed anything",
        "any new messages",
        "do i have any new messages",
        "do i have new messages",
        "any new notifications",
        "do i have any new notifications",
        "read my notifications",
        "what came in",
    ]
    .iter()
    .any(|q| {
        said == *q
            || said
                .strip_prefix(q)
                .is_some_and(|rest| rest.starts_with(" while ") || rest == " today")
    })
}

/// Could this be about shortcuts or the desktop? Only then the model is asked: everything else
/// goes to the assistant without a detour.
pub fn may_be_one(words: &str) -> bool {
    const HINTS: [&str; 90] = [
        "press",
        "type",
        "fill",
        "form",
        "field",
        "button",
        "box",
        "tick",
        "untick",
        "select",
        "choose",
        "enter",
        "paste",
        "write",
        "tab",
        "here",
        "this",
        "link",
        "page",
        "learn",
        "teach",
        "missed",
        "minimise",
        "minimize",
        "maximise",
        "maximize",
        "window",
        "windows",
        "scroll",
        "scrolling",
        "shortcut",
        "shortcuts",
        "gesture",
        "gestures",
        "clap",
        "clapping",
        "claps",
        "snap",
        "snapping",
        "click",
        "clicks",
        "clicking",
        "fingers",
        "swipe",
        "slide",
        "nod",
        "nodding",
        "shake",
        "wave",
        "whenever",
        "music",
        "song",
        "track",
        "volume",
        "mute",
        "unmute",
        "louder",
        "quieter",
        "desktop",
        "open",
        "launch",
        "close",
        "notify",
        "notifications",
        "message",
        "messages",
        "writes",
        "texts",
        "emails",
        "sound",
        "hide",
        "playlist",
        "app",
        "website",
        "site",
        "browser",
        "chrome",
        "google",
        "youtube",
        "discord",
        "spotify",
        "whatsapp",
        "gmail",
        "teams",
        "channel",
        "video",
        "folder",
        "file",
        "settings",
        "download",
    ];
    let said = plain(words);
    said.split(' ').any(|w| HINTS.contains(&w))
        || [
            "tell me when",
            "let me know when",
            "tell me if",
            "every time",
            "when i ",
        ]
        .iter()
        .any(|p| said.contains(p))
}

pub fn question(words: &str, book: &Book) -> String {
    format!(
        "Their shortcuts now: {}\nThey say: {words}",
        book.as_the_model_sees_it()
    )
}

/// The model's operations. None if a single one of them is not understood: half of what he asked
/// for would be worse than nothing.
pub fn read(answer: &str) -> Option<Vec<Op>> {
    let (from, to) = (answer.find(['[', '{'])?, answer.rfind([']', '}'])?);
    // {"scroll_down"} is no JSON, but there is only one thing it can mean
    let slip = fancy_regex::Regex::new(r#"\{\s*("[a-z_]+")\s*\}"#).ok()?;
    let text = slip.replace_all(answer.get(from..=to)?, "$1");
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let list = match value {
        serde_json::Value::Array(list) => list,
        one => vec![one],
    };
    let ops: Vec<Op> = list.into_iter().map(op).collect::<Option<_>>()?;
    (!ops.is_empty() && ops.iter().all(sound)).then_some(ops)
}

fn op(mut value: serde_json::Value) -> Option<Op> {
    // {"op":"scroll_down"} among the steps is "scroll_down"
    if let Some(steps) = value.get_mut("do").and_then(|d| d.as_array_mut()) {
        for step in steps {
            let name = step.get("op").cloned();
            if let Some(name) = name.filter(|_| step.as_object().is_some_and(|o| o.len() == 1)) {
                *step = name;
            }
        }
    }
    serde_json::from_value(value).ok()
}

fn sound(op: &Op) -> bool {
    let text = |t: &str| !plain(t).is_empty() && t.len() <= LONGEST;
    let steps = |steps: &[Step]| {
        (1..=MOST_STEPS).contains(&steps.len())
            && steps.iter().all(|s| match s {
                Step::Open(t) | Step::Use(t) | Step::Ask(t) => text(t),
                _ => true,
            })
    };
    let message = |when: &Trigger| when.sense() == Some(Sense::Messages);
    let when_is_sound = |when: &Trigger| match when {
        Trigger::Said(t)
        | Trigger::MessageFrom(t)
        | Trigger::MessageIn(t)
        | Trigger::MessageAbout(t) => text(t),
        _ => true,
    };
    match op {
        Op::Do { steps: s } => steps(s) && !s.contains(&Step::TellMe),
        Op::Set { when, steps: s } => {
            when_is_sound(when) && steps(s) && (message(when) || !s.contains(&Step::TellMe))
        }
        Op::Forget { when } => when_is_sound(when),
        Op::Teach { when } => matches!(when, Trigger::Snap | Trigger::Clap),
        Op::Unclear { question } => text(question),
        _ => true,
    }
}

/// What comes in from others never starts work for the assistant, whoever set it up (roadmap P5).
pub fn refused(when: &Trigger, steps: &[Step]) -> Option<&'static str> {
    let asks = steps
        .iter()
        .any(|s| matches!(s, Step::Ask(_) | Step::Use(_)));
    let closes = steps.iter().any(Step::needs_a_yes);
    (when.sense() == Some(Sense::Messages) && (asks || closes)).then_some(
        "When a message comes in I can tell you, open something or change your windows, \
         but nothing that sends or changes anything.",
    )
}

pub const SYSTEM: &str = r#"You look after a person's computer. They speak, and you answer with a JSON list of operations and nothing else.

Operations:
{"op":"do","do":[STEP,...]} they want this done now
{"op":"set","when":TRIGGER,"do":[STEP,...]} they make or change a shortcut: "when X happens, do Y". Always give the complete shortcut as it is afterwards. Two shortcuts in one sentence are two operations.
{"op":"forget","when":TRIGGER} remove a shortcut
{"op":"forget_all"} remove all of them
{"op":"list"} they ask which shortcuts they have, or what one of them does
{"op":"teach","when":"snap" or "clap"} they want to show you their finger click or clap, so that you learn it
{"op":"missed"} they ask what they missed, or for new messages and notifications. Not for email: questions about their email or inbox are "pass", because the other assistant can read it
{"op":"pause"} stop reacting to gestures, sounds and messages for now
{"op":"resume"} react to them again, or switch them on
{"op":"unclear","question":TEXT} it is about a shortcut, but the trigger or what to do is missing or not possible. Ask in one short sentence.
{"op":"pass"} the steps below cannot do it, or it is about something else. Another assistant will take it.

TRIGGER is one of "snap", "double_snap", "clap", "double_clap", "swipe_down", "swipe_up", "swipe_left", "swipe_right", "nod", "shake_head", "wave", or {"said":PHRASE}, {"message_from":NAME} (a person or company), {"message_in":APP} (any message in an app such as Teams, WhatsApp or Outlook), {"message_about":WORDS}. There are no other triggers: if they name another one, such as a different gesture, the operation is "unclear".
Clicking or snapping the fingers is "snap". Sliding or moving the hand down in front of the screen is "swipe_down".

STEP is one of "minimise_all", "minimise_this", "maximise_this", "close_this", "bring_back" (the windows that were minimised), "scroll_down", "scroll_up", "stop_scrolling", "play_pause", "next_track", "previous_track", "volume_up", "volume_down", "mute", "tell_me" (only for messages: say that it came; "tell me when somebody writes or emails" is this one step and nothing else), {"open":NAME} for an app or a website, {"use":TEXT} for everything else that is done with the mouse and the keyboard in an app or on a website: pressing a button, filling in a form, writing something into it, going somewhere in an app, searching or playing something there, or several of these one after the other. TEXT is that part of their request with every detail, in their own words; if it begins with opening an app, that belongs into TEXT as well, and there is no separate "open" step. Or {"ask":TEXT} for anything else, in their own words. "This", "the window I'm looking at" and "the page" are the window in front.

Use {"ask":TEXT} only as one part among other steps, or inside a shortcut, where it can be anything they want. If the whole request is something else, answer [{"op":"pass"}]: their calendar, mail, notes, reminders, messages to somebody, and questions about the world are for the other assistant, unless they talk about a button, a field or a form that is in front of them."#;

#[cfg(test)]
mod tests {
    use super::*;

    fn his_two() -> Vec<Op> {
        let clicks = r#"[{"op":"set","when":"snap","do":["minimise_all",{"open":"Discord"},"scroll_down"]}]"#;
        let slides = r#"```json
[{"op":"set","when":"swipe_down","do":["minimise_this"]}]
```"#;
        [read(clicks).unwrap(), read(slides).unwrap()].concat()
    }

    #[test]
    fn his_own_two_shortcuts_are_kept_and_survive_a_restart() {
        let mut book = Book::default();
        for op in his_two() {
            let Op::Set { when, steps } = op else {
                panic!()
            };
            book.set(Shortcut { when, steps }).unwrap();
        }
        assert_eq!(
            book.shortcuts[0].words(),
            "When you click your fingers: minimise all windows, open Discord and scroll down"
        );
        let dir = std::env::temp_dir().join(format!("bb-book-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        book.save(&dir).unwrap();
        assert_eq!(Book::load(&dir), book);
        // changed by hand and broken: nothing of it is lost
        std::fs::write(dir.join(Book::FILE), "{\"shortcuts\": [oops").unwrap();
        assert_eq!(Book::load(&dir), Book::default());
        let kept = std::fs::read_to_string(dir.join("shortcuts.unreadable.json")).unwrap();
        assert!(kept.contains("oops"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn changing_one_replaces_it_and_forgetting_removes_only_that() {
        let mut book = Book::default();
        let anna = |n: &str| Trigger::MessageFrom(n.into());
        let cut = |when, step| Shortcut {
            when,
            steps: vec![step],
        };
        book.set(cut(Trigger::Clap, Step::Mute)).unwrap();
        book.set(cut(anna("Anna"), Step::TellMe)).unwrap();
        book.set(cut(Trigger::Clap, Step::PlayPause)).unwrap();
        assert_eq!(book.shortcuts.len(), 2);
        assert_eq!(book.find(&Trigger::Clap).unwrap().steps, [Step::PlayPause]);
        assert!(book.forget(&anna("anna.")).is_some());
        assert!(book.forget(&Trigger::Nod).is_none());
        assert_eq!(book.shortcuts.len(), 1);
    }

    /// Whatever the model says: either all of it is understood, or nothing happens.
    #[test]
    fn half_an_answer_changes_nothing() {
        for bad in [
            r#"[{"op":"do","do":[{"use":""}]}]"#,
            "",
            "I have set that up for you!",
            "[]",
            r#"[{"op":"set","when":"wiggle","do":["mute"]}]"#,
            r#"[{"op":"set","when":"snap","do":[]}]"#,
            r#"[{"op":"set","when":"snap","do":["format_disk"]}]"#,
            r#"[{"op":"set","when":"snap","do":["mute"]},{"op":"run","do":["mute"]}]"#,
            r#"[{"op":"do","do":["tell_me"]}]"#,
            r#"[{"op":"do","do":[{"open":" "}]}]"#,
            r#"[{"op":"set","when":{"said":""},"do":["mute"]}]"#,
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
        let many = format!(r#"[{{"op":"do","do":[{}]}}]"#, ["\"mute\""; 9].join(","));
        assert_eq!(read(&many), None);
        // a slip of the model that leaves no doubt
        let slip = r#"[{"op":"do","do":[{"open":"BBC News"},{"op":"scroll_down"}]}]"#;
        let steps = vec![Step::Open("BBC News".into()), Step::ScrollDown];
        assert_eq!(read(slip), Some(vec![Op::Do { steps }]));
        let odd = r#"[{"op":"do","do":[{"open":"BBC News"},{"scroll_down"}]}]"#;
        assert_eq!(read(odd), read(slip));
        assert_eq!(read(r#"{"op":"pass"}"#), Some(vec![Op::Pass]));
    }

    #[test]
    fn a_message_never_starts_work_and_closing_needs_a_yes() {
        let anna = Trigger::MessageFrom("Anna".into());
        assert!(refused(&anna, &[Step::TellMe, Step::Open("Teams".into())]).is_none());
        assert!(refused(&anna, &[Step::Ask("reply yes".into())]).is_some());
        assert!(refused(&anna, &[Step::CloseThis]).is_some());
        assert!(refused(&Trigger::Snap, &[Step::Ask("email Tom".into())]).is_none());
        assert!(Step::CloseThis.needs_a_yes() && !Step::MinimiseAll.needs_a_yes());
    }

    #[test]
    fn plain_orders_need_no_model() {
        for (said, step) in [
            ("Minimise all my windows.", Step::MinimiseAll),
            ("Can you minimize this window, please?", Step::MinimiseThis),
            ("Stop scrolling!", Step::StopScrolling),
            ("Pause the music.", Step::PlayPause),
            ("Skip this song", Step::NextTrack),
        ] {
            assert_eq!(direct(said), Some(step), "{said}");
        }
        for said in [
            "Close",
            "Mute",
            "Minimise the risk",
            "Scroll down to the end",
            "",
        ] {
            assert_eq!(direct(said), None, "{said}");
        }
        assert!(may_be_one("When I click my fingers, open Discord"));
        assert!(may_be_one("Tell me when Anna writes"));
        assert!(!may_be_one("When am I free on Thursday?"));
        assert!(!may_be_one("Add a note saying buy milk"));
        for mail in [
            "Do I have any new emails?",
            "What's new in my inbox?",
            "Did Amazon email me?",
            "Any emails from Tom today?",
            "Can you read me my latest email?",
        ] {
            assert!(asks_about_mail(mail), "{mail}");
        }
        for other in [
            "Tell me when I get an email from Tom",
            "Do I have any new messages?",
            "Can you tell me when Tom emails?",
            "Click the email button",
            "",
        ] {
            assert!(!asks_about_mail(other), "{other}");
        }
    }

    #[test]
    fn nothing_is_watched_until_he_switches_it_on() {
        let mut book = Book::default();
        book.set(Shortcut {
            when: Trigger::Snap,
            steps: vec![Step::Mute],
        })
        .unwrap();
        assert!(!book.listens(Sense::Sounds));
        book.switch(Sense::Sounds, true);
        assert!(book.listens(Sense::Sounds) && !book.listens(Sense::Camera));
        book.paused = true;
        assert!(!book.listens(Sense::Sounds));
        book.paused = false;
        book.forget(&Trigger::Snap);
        assert!(
            !book.listens(Sense::Sounds),
            "for nothing it is not kept open"
        );
    }
}
