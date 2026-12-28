//! What the screens show. The controller fills this in, `shell.rs` hands it to the pages.
//! Nothing here opens a window, so all of it can be tested.

use crate::backend::SessionInfo;
use crate::config::Config;
use crate::flow::Action;
use crate::shortcuts::{self, Book};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The one thing that is going on right now. The names are the page's (`model.ts`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    #[default]
    Idle,
    /// The key is down, but the microphone gives no sound yet: do not talk.
    Arming,
    Listening,
    /// Listening, while a part of the screen is being marked.
    Marking,
    /// Speech is being turned into text.
    Reading,
    Working,
    Card,
    Done,
    Trouble,
    Answer,
}

impl Stage {
    /// Is there something to click in the floating glass?
    pub fn clickable(self) -> bool {
        matches!(self, Stage::Card | Stage::Trouble | Stage::Answer)
    }

    pub fn hears(self) -> bool {
        matches!(self, Stage::Listening | Stage::Marking)
    }
}

/// What Hermes wants to do, exactly as it will do it.
#[derive(Clone, Debug, PartialEq)]
pub struct CardView {
    pub id: String,
    pub title: String,
    pub body: String,
    /// BackgroundBuddy asks for itself, and not Hermes.
    pub own: bool,
}

impl CardView {
    /// What the yes does, as on the button.
    pub fn verb(&self) -> String {
        self.title
            .strip_prefix("Buddy ")
            .map_or_else(|| self.title.clone(), upper_first)
    }

    /// The card for the page. Hermes sends "key: value" lines; every one of them is shown, and
    /// the words that go out are only shown larger. A line that is no pair is shown as it is.
    fn page(&self) -> Value {
        let verb = self.verb();
        let (mut fields, mut words): (Vec<[String; 2]>, Option<String>) = (Vec::new(), None);
        for line in self.body.lines().filter(|l| !l.trim().is_empty()) {
            let pair = line.split_once(": ").filter(|(k, _)| {
                !k.is_empty() && k.len() <= 40 && !k.contains(char::is_whitespace)
            });
            let speaks = |key: &str| {
                matches!(
                    key,
                    "text" | "body" | "message" | "content" | "prompt" | "command"
                )
            };
            match pair {
                Some((key, value)) if words.is_none() && speaks(key) => {
                    words = Some(value.to_string());
                }
                Some((key, value)) => {
                    let name = upper_first(&key.replace(['_', '-'], " "));
                    fields.push([name, value.to_string()]);
                }
                None => fields.push([String::new(), line.to_string()]),
            }
        }
        let title = verb.to_lowercase();
        let has = |names: &[&str]| title.split(' ').any(|w| names.contains(&w));
        let kind = if has(&["note", "notes"]) {
            "note"
        } else if has(&["event", "calendar", "meeting"]) {
            "event"
        } else if has(&["session"]) {
            "session"
        } else if has(&["message", "email", "mail", "reply", "send", "post"]) {
            "message"
        } else {
            "other"
        };
        json!({
            "id": self.id, "kind": kind, "verb": verb, "question": format!("{verb}?"),
            "app": if self.own { "Before I do that" } else { "Hermes asks" },
            "body": words, "fields": fields,
            "yes": "Approved", "no": "Nothing was changed",
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PanelView {
    pub title: String,
    pub body: String,
}

/// The size of the picture taken when the Ask key went down, and what was marked on it.
#[derive(Clone, Debug, PartialEq)]
pub struct OverlayView {
    pub width: u32,
    pub height: u32,
    pub selection: Option<[f32; 4]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fix {
    /// Put the words into the window that is in front now.
    Here,
    /// Send the same recording once more.
    Retry,
    Settings,
    /// Switch on what a shortcut needs to be noticed.
    Sounds,
    Camera,
    Messages,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    pub title: String,
    pub text: String,
    pub fix: Option<(Fix, &'static str)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Placed,
    /// It was put in, but the app does not tell whether it took it.
    Sent,
    Copied,
    Approved,
    Declined,
    Answered,
}

/// One thing that was said. Kept in memory only, and gone when the program ends.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Item {
    pub id: u64,
    pub mode: Action,
    /// Seconds since 1970; the page knows the local time.
    pub when: u64,
    pub target: String,
    pub heard: String,
    pub wrote: String,
    pub state: Outcome,
}
const ITEMS_KEPT: usize = 200;

/// Today in numbers. Only numbers are written to disk, never a word.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tally {
    pub day: i64,
    pub words: u32,
    pub written: u32,
    pub placed: u32,
    pub asked: u32,
    pub yes: u32,
}

impl Tally {
    pub fn load(file: &Path) -> Self {
        std::fs::read_to_string(file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, file: &Path) {
        if let Ok(text) = serde_json::to_string(self) {
            let _ = std::fs::write(file, text);
        }
    }

    /// Starts again at zero when the day has changed. `offset` is what the page reports:
    /// minutes that local time is behind UTC.
    pub fn roll(&mut self, now: u64, offset: i64) {
        let day = (now as i64 - offset * 60).div_euclid(86_400);
        if self.day != day {
            *self = Self {
                day,
                ..Self::default()
            };
        }
    }

    pub fn count(&mut self, item: &Item) {
        match item.state {
            Outcome::Placed | Outcome::Sent | Outcome::Copied => {
                self.words += item.wrote.split_whitespace().count() as u32;
                self.written += 1;
                self.placed += u32::from(item.state != Outcome::Copied);
            }
            Outcome::Approved | Outcome::Declined => {
                self.asked += 1;
                self.yes += u32::from(item.state == Outcome::Approved);
            }
            Outcome::Answered => {}
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct UiModel {
    pub stage: Stage,
    /// Goes up with every new stage, so a timer can tell whether its own one is still on.
    pub turn: u64,
    /// When the stage began.
    pub since: Option<Instant>,
    pub mode: Option<Action>,
    pub target: String,
    /// It listens without a key, until somebody stops talking.
    pub free: bool,
    /// It listens without a key and without its name, until nobody talks to it.
    pub awake: bool,
    pub done: String,
    /// A second line under `done`, when there is more to say than which key it was.
    pub done_note: String,
    /// What it does with the mouse right now.
    pub doing: String,
    pub trouble: Option<Trouble>,
    pub card: Option<CardView>,
    /// Hermes is working on a request.
    pub running: bool,
    pub panel: Option<PanelView>,
    pub overlay: Option<OverlayView>,
    pub items: Vec<Item>,
    pub tally: Tally,
    pub connected: bool,
    pub testing_mic: bool,
    pub settings: Config,
    /// Why the last change in Settings was not taken.
    pub settings_problem: String,
    /// Something that is wrong for good, such as a talk key that cannot be used.
    pub notice: String,
    pub log: Vec<String>,
    pub sessions: Vec<SessionInfo>,
    pub book: Book,
    /// He is showing his click or clap, so the microphone is open for that.
    pub lesson: bool,
    /// Which of the two are known: click, clap.
    pub learned: [bool; 2],
    pub with_windows: bool,
    pub voices: Vec<crate::bridge::VoiceName>,
    pub quit: bool,
}

impl UiModel {
    /// Everything the pages need, in the page's own words. The floating glass has no use for
    /// the long lists.
    pub fn page(&self, lists: bool) -> Value {
        let keys = |k: &str| k.replace('+', " ");
        let hot = &self.settings.hotkeys;
        let mut page = json!({
            "phase": self.stage,
            "turn": self.turn,
            "mode": self.mode.unwrap_or(Action::Talk),
            "free": self.free,
            "target": self.target,
            "text": self.done,
            "note": self.done_note,
            "doing": self.doing,
            "running": self.running,
            "card": self.card.as_ref().map(CardView::page),
            "answer": self.panel.as_ref().map(|p| json!({"question": p.title, "text": p.body})),
            "trouble": self.trouble.as_ref().map(|t| json!({
                "title": t.title, "text": t.text,
                "action": t.fix.map(|(run, label)| json!({"run": run, "label": label})),
            })),
            "connected": self.connected,
            "theme": self.settings.appearance.theme,
            "calm": self.settings.appearance.calm,
            "ready": self.settings.dictation.ready,
            "awake": self.awake,
            "listen": self.settings.dictation.listen,
            "name": self.settings.dictation.name,
            "voice": self.settings.voice,
            "keys": {
                "talk": keys(&hot.talk),
                "dictate": keys(&hot.dictate), "rewrite": keys(&hot.rewrite),
                "act": keys(&hot.command), "ask": keys(&hot.ask),
            },
        });
        if lists {
            page["items"] = json!(self.items.iter().rev().collect::<Vec<_>>());
            page["tally"] = json!(self.tally);
            page["voices"] = json!(self.voices);
            page["tidy"] = json!(self.settings.dictation.tidy);
            page["words"] = json!(self.settings.dictation.words);
            page["mic"] = json!(self.testing_mic);
            page["problem"] = json!(self.settings_problem);
            page["notice"] = json!(self.notice);
            page["withWindows"] = json!(self.with_windows);
            page["shortcuts"] = json!({
                "paused": self.book.paused, "sounds": self.book.sounds,
                "camera": self.book.camera, "messages": self.book.messages,
                "learned": {"snap": self.learned[0], "clap": self.learned[1]},
                "list": self.book.shortcuts.iter().map(|s| json!({
                    "id": s.when, "when": upper_first(&s.when.words()),
                    "does": upper_first(&shortcuts::in_words(&s.steps)),
                    "sense": s.when.sense(),
                })).collect::<Vec<_>>(),
            });
            page["sessions"] = self
                .sessions
                .iter()
                .map(|s| {
                    json!({
                        "name": s.name, "folder": s.path, "line": "", "since": "",
                        "status": if s.status == "closed" { "idle" } else { "busy" },
                    })
                })
                .collect();
        }
        page
    }

    pub fn remember(&mut self, item: Item) {
        self.tally.count(&item);
        self.items.push(item);
        if self.items.len() > ITEMS_KEPT {
            self.items.remove(0);
        }
    }

    pub fn set_stage(&mut self, stage: Stage) {
        self.stage = stage;
        self.turn += 1;
        self.since = Some(Instant::now());
        if stage != Stage::Trouble {
            self.trouble = None;
        }
        if stage != Stage::Answer {
            self.panel = None;
        }
    }
}

type Wake = Arc<Mutex<Option<Box<dyn Fn() + Send>>>>;

/// The model shared between the controller thread and the window thread.
#[derive(Clone, Default)]
pub struct Shared(Arc<Mutex<UiModel>>, Wake);

impl Shared {
    pub fn edit<R>(&self, change: impl FnOnce(&mut UiModel) -> R) -> R {
        let out = change(&mut self.0.lock().unwrap());
        if let Some(wake) = &*self.1.lock().unwrap() {
            wake();
        }
        out
    }

    pub fn read(&self) -> UiModel {
        self.0.lock().unwrap().clone()
    }

    /// Called after every change, from whichever thread made it.
    pub fn on_change(&self, wake: impl Fn() + Send + 'static) {
        *self.1.lock().unwrap() = Some(Box::new(wake));
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| {
        c.to_uppercase().collect::<String>() + chars.as_str()
    })
}

/// "Reply to Anna - Notepad" is Notepad to a person. Falls back to words that are always true.
pub fn app_name(title: &str) -> String {
    let last = title
        .rsplit(['\u{2014}', '\u{2013}']) // the dashes some programs use
        .next()
        .and_then(|t| t.rsplit(" - ").next())
        .unwrap_or("")
        .trim();
    if last.is_empty() {
        return "the window in front".into();
    }
    if last.chars().count() > 26 {
        return format!("{}…", last.chars().take(25).collect::<String>().trim_end());
    }
    last.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(title: &str, body: &str) -> Value {
        CardView {
            id: "p1".into(),
            title: title.into(),
            body: body.into(),
            own: false,
        }
        .page()
    }

    fn item(state: Outcome, wrote: &str) -> Item {
        Item {
            id: 1,
            mode: Action::Dictate,
            when: 0,
            target: "Notepad".into(),
            heard: wrote.into(),
            wrote: wrote.into(),
            state,
        }
    }

    #[test]
    fn a_card_shows_everything_the_call_will_use() {
        let c = card(
            "Send email",
            "to: jordan@example.com\nsubject: Late\nbody: Back at 3: sorry\nreply_all: true",
        );
        assert_eq!(c["kind"], "message");
        assert_eq!(c["verb"], "Send email");
        assert_eq!(c["body"], "Back at 3: sorry");
        assert_eq!(
            c["fields"],
            json!([
                ["To", "jordan@example.com"],
                ["Subject", "Late"],
                ["Reply all", "true"]
            ])
        );
    }

    #[test]
    fn nothing_on_a_card_is_dropped_when_it_looks_odd() {
        let c = card("Run it", "just words\ntext: one\ntext: two\n\nnot a key: x");
        assert_eq!(c["body"], "one");
        assert_eq!(
            c["fields"],
            json!([["", "just words"], ["Text", "two"], ["", "not a key: x"]])
        );
        assert_eq!(card("Delete file", "")["body"], Value::Null);
    }

    #[test]
    fn the_test_plugin_reads_like_a_sentence() {
        let c = card("Buddy send note", "text: hello");
        assert_eq!(c["verb"], "Send note");
        assert_eq!(c["kind"], "note");
    }

    #[test]
    fn a_window_title_becomes_the_name_of_the_app() {
        assert_eq!(app_name("*Reply to Anna - Notepad"), "Notepad");
        assert_eq!(
            app_name("Inbox \u{2014} Mozilla Thunderbird"),
            "Mozilla Thunderbird"
        );
        assert_eq!(app_name("Slack"), "Slack");
        assert_eq!(app_name("  "), "the window in front");
        assert!(app_name(&"x".repeat(80)).chars().count() <= 26);
    }

    #[test]
    fn numbers_start_again_on_a_new_local_day() {
        let mut t = Tally::default();
        let evening = 1_798_153_200; // 23:00 UTC on 24 December 2026
        t.roll(evening, 0);
        t.count(&item(Outcome::Placed, "three short words"));
        t.count(&item(Outcome::Copied, "two words"));
        t.count(&item(Outcome::Declined, "a note"));
        t.roll(evening + 600, 0);
        assert_eq!(
            (t.words, t.written, t.placed, t.asked, t.yes),
            (5, 2, 1, 1, 0)
        );
        t.roll(evening + 7200, 0);
        assert_eq!(t.words, 0);
        // one hour ahead of UTC (offset -60), midnight comes one hour earlier
        let mut east = Tally::default();
        east.roll(evening, -60);
        assert_eq!(east.day, t.day);
    }

    #[test]
    fn the_page_gets_the_newest_first_and_no_words_in_the_numbers() {
        let mut m = UiModel::default();
        for id in 0..ITEMS_KEPT as u64 + 5 {
            m.remember(Item {
                id,
                ..item(Outcome::Placed, "secret")
            });
        }
        let page = m.page(true);
        assert_eq!(page["items"].as_array().unwrap().len(), ITEMS_KEPT);
        assert_eq!(page["items"][0]["id"], ITEMS_KEPT as u64 + 4);
        assert!(!serde_json::to_string(&m.tally).unwrap().contains("secret"));
        assert!(m.page(false).get("items").is_none());
    }
}
