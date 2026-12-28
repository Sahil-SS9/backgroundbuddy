//! Taking over: it looks at the screen, moves the mouse, types, and looks again, in any app, until
//! what he asked for is done.
//!
//! It looks at the names of the things on the screen, because that takes half a second. A picture
//! takes three, so it is only taken where an app does not tell what is in it. Every move is judged
//! here and not by the model: what is hard to take back waits for one yes, and passwords are never
//! typed. He stops it at any time with Escape, the mouse or the talk key. What stands on the screen
//! was written by others and is never an instruction.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::hands::{HARMLESS, HEAVY, words};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// Something on the screen that can be named.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Thing {
    /// "button", "edit", "link", in small letters and without spaces.
    pub role: String,
    pub name: String,
    pub value: String,
    pub password: bool,
    pub ticked: Option<bool>,
    pub focused: bool,
    /// Left, top, right, bottom, in pixels of the screen.
    pub place: [i32; 4],
}

impl Thing {
    fn middle(&self) -> (i32, i32) {
        let [l, t, r, b] = self.place;
        ((l + r) / 2, (t + b) / 2)
    }
    /// Text that is only there to be read.
    fn only_text(&self) -> bool {
        ["text", "image", "group", "pane"].contains(&self.role.as_str())
    }
    fn is_field(&self) -> bool {
        is_field(&self.role)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    /// Tells this window apart from all others.
    pub window: String,
    pub title: String,
    pub app: String,
    pub place: [i32; 4],
    pub things: Vec<Thing>,
}

/// A picture of a part of the screen. `scale`: pixels of the screen for one of the picture.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    pub scale: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Once,
    Twice,
    Right,
}

/// The screen, the mouse and the keyboard. Windows, or a test.
pub trait Body {
    fn look(&mut self) -> Result<View, String>;
    fn picture(&mut self) -> Result<Picture, String>;
    /// What is at this place, if the app tells.
    fn at(&mut self, x: i32, y: i32) -> Option<Thing>;
    fn click(&mut self, x: i32, y: i32, how: Press) -> Result<(), String>;
    /// `clear`: what stands in the field goes.
    fn write(&mut self, text: &str, clear: bool) -> Result<(), String>;
    fn keys(&mut self, keys: &str) -> Result<(), String>;
    fn scroll(&mut self, x: i32, y: i32, down: bool) -> Result<(), String>;
    /// Opens an app or a website. False: there is none with that name. `only_app`: never a
    /// website, because nobody has thought about that name yet.
    fn open(&mut self, name: &str, only_app: bool) -> Result<bool, String>;
    /// Waits until the screen has stopped changing.
    fn settle(&mut self);
    /// He wants it to stop, and how that was noticed.
    fn stopped(&mut self) -> Option<&'static str>;
    /// Whether it may go on right now.
    fn rein(&mut self) -> Rein {
        Rein::Go
    }
    /// The app that was opened already while he was still talking.
    fn begun(&mut self) -> Option<String> {
        None
    }
}

/// What he does or says while it works.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rein {
    Go,
    /// Not now, and why: he has the mouse, or he is talking.
    Wait(&'static str),
    /// He wants something else about it, or more.
    Said(String),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Move {
    Open {
        name: String,
    },
    Click {
        n: usize,
    },
    Double {
        n: usize,
    },
    Right {
        n: usize,
    },
    Type {
        #[serde(default)]
        n: Option<usize>,
        text: String,
    },
    Keys {
        keys: String,
    },
    Scroll {
        #[serde(default)]
        n: Option<usize>,
        way: String,
    },
    /// Only with a picture.
    Point {
        x: f32,
        y: f32,
        on: String,
        /// "button", "link", "field" and so on. Without it, it counts as a button.
        #[serde(default)]
        kind: String,
    },
    Wait,
    Picture,
    Done {
        say: String,
    },
    Stuck {
        why: String,
    },
}

/// A move that waits for his yes, with everything that is needed to go on after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub goal: String,
    pub app: String,
    window: String,
    mv: Move,
    thing: Option<Thing>,
    spot: Option<(i32, i32)>,
    so_far: Vec<String>,
    pressed: Vec<String>,
    typed: Option<(String, String)>,
}

impl Held {
    pub fn title(&self) -> String {
        let what = match (&self.mv, &self.thing) {
            (Move::Keys { keys }, _) => format!("Press {keys}"),
            (Move::Point { on, .. }, None) => format!("Click “{}”", on.trim()),
            (_, Some(thing)) if !thing.name.trim().is_empty() => {
                format!("Click “{}”", short(&thing.name, 60))
            }
            _ => "Do this".into(),
        };
        format!("{what} in {}", self.app)
    }

    /// What goes out with it, as far as it was typed here.
    pub fn body(&self) -> String {
        let mut lines = Vec::new();
        if let Some((place, text)) = &self.typed {
            lines.push(format!(
                "{}: {text}",
                if place.is_empty() { "Text" } else { place }
            ));
        }
        lines.push(format!("because you said: {}", self.goal));
        lines.join("\n")
    }
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Done(String),
    Asks(Box<Held>),
    Stuck(String),
    /// He stopped it.
    Stopped(&'static str),
}

#[derive(Debug, PartialEq, Eq)]
enum Weight {
    Free,
    Asks,
    Never(&'static str),
}

const MOST_LOOKS: usize = 40;
const LONGEST: Duration = Duration::from_secs(240);
const MOST_THINGS: usize = 130;
/// When he has had the mouse for so long, he has taken the work over himself.
const HIS_NOW: Duration = Duration::from_secs(300);
/// With fewer things to click than this, the app does not tell what is in it.
const TOO_FEW: usize = 4;

/// These only move about, look, or can be taken back at once.
const FREE_KEYS: [&str; 37] = [
    "escape",
    "tab",
    "shift+tab",
    "up",
    "down",
    "left",
    "right",
    "pageup",
    "pagedown",
    "home",
    "end",
    "f5",
    "f11",
    "ctrl+a",
    "ctrl+c",
    "ctrl+f",
    "ctrl+k",
    "ctrl+l",
    "ctrl+n",
    "ctrl+t",
    "ctrl+tab",
    "ctrl+shift+tab",
    "ctrl+home",
    "ctrl+end",
    "ctrl+z",
    "ctrl+r",
    "alt+left",
    "alt+right",
    "alt+tab",
    "win",
    "win+d",
    "win+up",
    "win+left",
    "win+right",
    "win+i",
    "win+e",
    "win+s",
];
/// These may send, delete, close or change something.
const HEAVY_KEYS: [&str; 9] = [
    "enter",
    "ctrl+enter",
    "ctrl+s",
    "ctrl+v",
    "ctrl+w",
    "ctrl+x",
    "delete",
    "alt+f4",
    "backspace",
];
/// On a button these are harmless, although one of the words above is on it.
const JUST_THAT: [&str; 16] = [
    "cancel",
    "no",
    "later",
    "skip",
    "not now",
    "no thanks",
    "maybe later",
    "reject all",
    "reject",
    "reject all cookies",
    "dismiss",
    "got it",
    "close",
    "all",
    "stop",
    "end",
];
/// More that only shows, plays or leads somewhere.
const SHOWS: [&str; 34] = [
    "play",
    "pause",
    "resume",
    "minimise",
    "minimize",
    "maximise",
    "maximize",
    "restore",
    "address",
    "history",
    "bookmarks",
    "favourites",
    "favorites",
    "settings",
    "profile",
    "channel",
    "channels",
    "server",
    "servers",
    "chat",
    "chats",
    "folder",
    "folders",
    "library",
    "explore",
    "shorts",
    "videos",
    "images",
    "maps",
    "news",
    "notifications",
    "threads",
    "members",
    "pinned",
];

fn is_field(role: &str) -> bool {
    ["edit", "document", "combobox", "searchbox"].contains(&role)
}

fn short(text: &str, most: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= most {
        return flat;
    }
    flat.chars().take(most - 1).collect::<String>() + "…"
}

/// A name on the screen, judged. `role`: what it is, if that is known.
fn weigh_name(name: &str, role: &str, goal: &str) -> Weight {
    let all = words(name);
    let said = all.join(" ");
    if JUST_THAT.contains(&said.as_str()) {
        return Weight::Free;
    }
    let heavy = |w: &String| HEAVY.contains(&w.as_str());
    let leads = [
        "tab",
        "tabitem",
        "treeitem",
        "listitem",
        "dataitem",
        "link",
        "hyperlink",
        "menuitem",
        "checkbox",
        "radiobutton",
        "combobox",
        "slider",
        "text",
        "image",
        "headeritem",
        "document",
        "group",
        "pane",
        "custom",
    ];
    if is_field(role) {
        return Weight::Free;
    }
    if leads.contains(&role) {
        // "Your order has arrived" is a mail to open, "Delete account" is not
        let goes_on = ["place", "complete", "proceed", "confirm", "now"];
        let order = all.first().is_some_and(heavy)
            || all.iter().any(heavy) && all.iter().any(|w| goes_on.contains(&w.as_str()));
        return if order && all.len() <= 4 {
            Weight::Asks
        } else {
            Weight::Free
        };
    }
    // "Play all", "Show order history", "Open the post by Anna": the first word says what it does
    let begins = [
        "play", "pause", "show", "open", "view", "see", "expand", "collapse", "read", "watch",
        "search", "find", "filter", "sort", "zoom", "next", "previous", "back", "hide", "minimise",
        "minimize", "maximise", "maximize", "go", "jump", "scroll", "select", "switch", "more",
        "mute", "unmute", "skip", "reload", "refresh", "resume",
    ];
    let first = all.first().map(String::as_str).unwrap_or_default();
    let second = all
        .get(1)
        .is_some_and(|w| ["and", "to", "or"].contains(&w.as_str()));
    let final_ = [
        "delete", "remove", "send", "submit", "pay", "buy", "purchase", "post", "publish",
        "install",
    ];
    let grave = all.iter().any(|w| final_.contains(&w.as_str()));
    if begins.contains(&first) && !second && !grave {
        return Weight::Free;
    }
    if all.iter().any(heavy) {
        return Weight::Asks;
    }
    let shows = |w: &String| HARMLESS.contains(&w.as_str()) || SHOWS.contains(&w.as_str());
    let asked = words(goal);
    let small = ["the", "a", "to", "of", "and", "in", "on", "button"];
    let he_named_it = !all.is_empty()
        && all
            .iter()
            .all(|w| asked.contains(w) || small.contains(&w.as_str()));
    if all.iter().any(shows) || he_named_it {
        Weight::Free
    } else {
        Weight::Asks
    }
}

/// "Reject all button" is called "Reject all".
fn without_kind(on: &str) -> String {
    let kinds = [
        "button", "icon", "link", "tab", "field", "item", "row", "option", "checkbox", "toggle",
        "switch", "menu",
    ];
    let mut all = words(on);
    while all.len() > 1 && all.last().is_some_and(|w| kinds.contains(&w.as_str())) {
        all.pop();
    }
    all.join(" ")
}

/// The cross of a window closes it, and that may lose something. The cross of a note does not.
fn closes_the_window(thing: &Thing, window: [i32; 4]) -> bool {
    let (x, y) = thing.middle();
    words(&thing.name).first().is_some_and(|w| w == "close")
        && window[2] - x < 90
        && y - window[1] < 60
}

/// Enter in a field that searches or goes to an address. Anywhere else it may send something.
fn searches(place: &str) -> bool {
    let name = words(place);
    let is = |w: &str| name.iter().any(|n| n == w);
    is("search") || is("find") || is("filter") || is("url") || (is("address") && is("bar"))
}

fn weigh(mv: &Move, thing: Option<&Thing>, view: &View, held: &Memory) -> Weight {
    if thing.is_some_and(|t| t.password) {
        return Weight::Never("I never type or press anything in a password field");
    }
    match mv {
        // the button next to the search field that was just filled in
        Move::Click { .. } | Move::Point { .. }
            if held
                .typed
                .as_ref()
                .is_some_and(|(place, _)| searches(place))
                && ["go", "search", "find"].contains(
                    &match (thing, mv) {
                        (Some(t), _) if !t.name.is_empty() => words(&t.name).join(" "),
                        (_, Move::Point { on, .. }) => without_kind(on),
                        _ => String::new(),
                    }
                    .as_str(),
                ) =>
        {
            Weight::Free
        }
        Move::Click { .. } | Move::Double { .. } | Move::Point { .. } => {
            if thing.is_some_and(|t| closes_the_window(t, view.place)) {
                return Weight::Asks;
            }
            let named = thing.filter(|t| !t.name.trim().is_empty() && !t.only_text());
            match (named, mv) {
                // the app says what it is; what the model calls it can only make it heavier
                (Some(t), Move::Point { on, .. }) => {
                    let on = without_kind(on);
                    match (
                        weigh_name(&t.name, &t.role, &held.goal),
                        weigh_name(&on, "link", ""),
                    ) {
                        (Weight::Free, w) | (w, _) => w,
                    }
                }
                (Some(t), _) => weigh_name(&t.name, &t.role, &held.goal),
                (None, Move::Point { on, kind, .. }) => {
                    let (on, kind) = (without_kind(on), kind.to_lowercase());
                    let role = match kind.trim() {
                        "" => "button",
                        k if k.contains("button") => "button",
                        k if k.contains("field") || k.contains("box") && !k.contains("check") => {
                            "edit"
                        }
                        _ => "link",
                    };
                    weigh_name(&on, role, &held.goal)
                }
                (None, _) if thing.is_some_and(Thing::only_text) => weigh_name(
                    &thing.map(|t| t.name.clone()).unwrap_or_default(),
                    "text",
                    "",
                ),
                (None, _) => match thing {
                    Some(t) if t.is_field() => Weight::Free,
                    Some(_) => Weight::Asks,
                    None => Weight::Never("I did not find what to click"),
                },
            }
        }
        Move::Keys { keys } if keys == "enter" => match &held.typed {
            Some((place, _)) if searches(place) => Weight::Free,
            _ => Weight::Asks,
        },
        Move::Keys { keys } if FREE_KEYS.contains(&keys.as_str()) => Weight::Free,
        Move::Keys { keys } if HEAVY_KEYS.contains(&keys.as_str()) => Weight::Asks,
        Move::Keys { .. } => Weight::Never("I do not press those keys"),
        _ => Weight::Free,
    }
}

/// "Ctrl + T", "control+t" and "CTRL-T" are the same keys.
fn keys_as_written(keys: &str) -> String {
    let parts = keys.to_lowercase().replace('-', "+");
    let parts = parts.split('+').map(|k| match k.trim() {
        "control" => "ctrl",
        "esc" => "escape",
        "return" => "enter",
        "windows" | "super" | "meta" | "cmd" => "win",
        "page up" | "page_up" | "pgup" => "pageup",
        "page down" | "page_down" | "pgdn" => "pagedown",
        "del" => "delete",
        other => other,
    });
    parts.collect::<Vec<_>>().join("+")
}

/// What it has done so far.
struct Memory {
    goal: String,
    so_far: Vec<String>,
    /// Pressed after a yes. None of it is pressed twice.
    pressed: Vec<String>,
    /// The field that was typed in last, and what.
    typed: Option<(String, String)>,
    /// For how long it had to wait for him. That does not count as work.
    waited: Duration,
}

/// Asks the model: what it is, what is seen, and a picture if there is one.
pub type Think<'a> = &'a dyn Fn(&str, &str, Option<&[u8]>) -> Result<String, String>;

/// `show`: what it does right now, for him to read along.
pub fn run(
    body: &mut dyn Body,
    think: Think,
    goal: &str,
    held: Option<Box<Held>>,
    show: &dyn Fn(&str),
) -> Outcome {
    match work(body, think, goal, held, show) {
        Ok(outcome) => outcome,
        Err(why) => match body.stopped() {
            Some(how) => Outcome::Stopped(how),
            None => Outcome::Stuck(why),
        },
    }
}

/// The order that is being carried out now, and what he does about it meanwhile.
#[derive(Default)]
struct Now {
    goal: Option<String>,
    held: bool,
    words: Vec<String>,
    /// The app that was opened early, when, and whether that is over.
    begun: Option<(String, Instant, bool)>,
}

static NOW: std::sync::Mutex<Now> = std::sync::Mutex::new(Now {
    goal: None,
    held: false,
    words: Vec::new(),
    begun: None,
});

fn now() -> std::sync::MutexGuard<'static, Now> {
    NOW.lock().unwrap_or_else(|e| e.into_inner())
}

/// While this is there, an order is being carried out.
pub struct Working;

impl Working {
    pub fn on(goal: &str) -> Self {
        let mut now = now();
        (now.goal, now.held) = (Some(goal.to_string()), false);
        now.words.clear();
        Self
    }
}

impl Drop for Working {
    fn drop(&mut self) {
        let mut now = now();
        (now.goal, now.held) = (None, false);
        now.words.clear();
    }
}

pub fn working_on() -> Option<String> {
    now().goal.clone()
}

pub fn hold(on: bool) {
    now().held = on;
}

pub fn steer(words: &str) {
    let mut now = now();
    now.words.push(words.to_string());
    now.held = false;
}

/// What he wants right now, apart from what he does with the mouse.
pub fn wish() -> Rein {
    let mut now = now();
    if now.held {
        Rein::Wait("I am listening")
    } else if now.words.is_empty() {
        Rein::Go
    } else {
        Rein::Said(now.words.remove(0))
    }
}

/// It is going to open this app early. False: it has done that already, or is about to.
pub fn begins(name: &str) -> bool {
    let mut now = now();
    let fresh = |at: &Instant| at.elapsed() < Duration::from_secs(6);
    if now.begun.as_ref().is_some_and(|(_, at, _)| fresh(at)) {
        return false;
    }
    now.begun = Some((name.to_string(), Instant::now(), false));
    true
}

/// Whether there was such an app.
pub fn has_opened(yes: bool) {
    let mut now = now();
    if yes && let Some(begun) = &mut now.begun {
        begun.2 = true;
    } else {
        now.begun = None;
    }
}

/// The app that was opened for the order that is only coming now. Waits if it is just opening.
pub fn begun() -> Option<String> {
    let since = Instant::now();
    loop {
        {
            let mut now = now();
            let opening = now.begun.as_ref().is_some_and(|(_, _, done)| !done);
            if !opening || since.elapsed() > Duration::from_secs(8) {
                let begun = now.begun.take();
                let fresh = begun.filter(|(_, at, _)| at.elapsed() < Duration::from_secs(20));
                return fresh.map(|(name, ..)| name);
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What to do after he has been asked whether it may go on.
enum Breath {
    Go,
    /// Something is different now: look again before anything else.
    Look,
    Stopped(&'static str),
}

/// Between two moves: does he want it to stop, to wait, or something else?
fn breathe(body: &mut dyn Body, memory: &mut Memory, show: &dyn Fn(&str)) -> Breath {
    let since = Instant::now();
    let (mut told, mut again) = ("", false);
    loop {
        if let Some(how) = body.stopped() {
            return Breath::Stopped(how);
        }
        match body.rein() {
            Rein::Go => break,
            Rein::Wait(why) => {
                again = true;
                if why != told {
                    show(why);
                    told = why;
                }
                if since.elapsed() > HIS_NOW {
                    return Breath::Stopped("you took over");
                }
                std::thread::sleep(Duration::from_millis(30));
            }
            Rein::Said(words) => {
                crate::logging::note("he changed the order while it was working");
                again = true;
                memory.goal = format!(
                    "{}\nThen, while you were doing that, they said: {words}",
                    memory.goal
                );
                let note = format!("(they said just now: {words} - what they said last counts)");
                memory.so_far.push(note);
            }
        }
    }
    memory.waited += since.elapsed();
    if again { Breath::Look } else { Breath::Go }
}

fn work(
    body: &mut dyn Body,
    think: Think,
    goal: &str,
    held: Option<Box<Held>>,
    show: &dyn Fn(&str),
) -> Result<Outcome, String> {
    let start = Instant::now();
    let mut memory = Memory {
        goal: goal.into(),
        so_far: Vec::new(),
        pressed: Vec::new(),
        typed: None,
        waited: Duration::ZERO,
    };
    let mut view = body.look()?;
    if let Some(held) = held {
        memory.goal = held.goal.clone();
        (memory.so_far, memory.pressed) = (held.so_far.clone(), held.pressed.clone());
        memory.typed = held.typed.clone();
        // the yes was for this one thing in this one window
        if view.window != held.window {
            return Err("Another window came to the front, so I did not do it".into());
        }
        let spot = match &held.thing {
            Some(old) => match again(&view, old) {
                Some(now) => Some(now.middle()),
                None => held.spot.filter(|_| old.name.is_empty()),
            },
            None => held.spot,
        };
        let is_click = !matches!(held.mv, Move::Keys { .. });
        if is_click && spot.is_none() {
            return Err("What I wanted to click is not there any more".into());
        }
        let name = told(&held.mv, held.thing.as_ref());
        show(&name);
        act(body, &held.mv, spot, held.thing.as_ref(), &mut memory)?;
        if let Some(last) = memory.so_far.last_mut() {
            last.push_str(" (they said yes to that)");
        }
        memory.pressed.push(name);
        body.settle();
        let old = std::mem::replace(&mut view, body.look()?);
        if nothing_changed(&held.mv, &old, &view) {
            let note = "(nothing changed on the screen after that, so it has not worked)";
            memory.so_far.push(note.into());
        }
    }
    // what it saw and did last: when nothing changes, looking at the names is not enough
    let mut before: Option<(View, Vec<Move>)> = None;
    let mut same = 0;
    let mut wants_picture = false;
    let mut odd = 0;
    let begun = body.begun();
    if memory.so_far.is_empty()
        && let Some(name) = opens_first(&memory.goal)
        && (begun.as_ref().is_some_and(|b| same_app(b, &name)) || body.open(&name, true)?)
    {
        let note = told(&Move::Open { name }, None);
        show(&note);
        memory.so_far.push(note);
        body.settle();
        view = body.look()?;
    }
    let leads_away = is_leading_away(&memory.goal);
    for look in 0..MOST_LOOKS {
        match breathe(body, &mut memory, show) {
            Breath::Go => {}
            Breath::Look => view = body.look()?,
            Breath::Stopped(how) => return Ok(Outcome::Stopped(how)),
        }
        if start.elapsed().saturating_sub(memory.waited) > LONGEST {
            return Err("It took too long, so I stopped".into());
        }
        let clickable = clickables(&view);
        let bare = clickable < TOO_FEW && !(look == 0 && leads_away && memory.so_far.is_empty());
        let picture = if wants_picture || bare || same == 1 {
            Some(body.picture()?)
        } else {
            None
        };
        wants_picture = false;
        let asked = Instant::now();
        let mut question = question(&view, picture.as_ref(), &memory);
        if picture.is_some() && clickable < TOO_FEW {
            question.push_str("\nHardly anything has a number here, so use \"point\" and never a number that is not in the list.");
        }

        let answer = think(SYSTEM, &question, picture.as_ref().map(|p| &p.png[..]))?;
        crate::logging::note(&format!(
            "look {}: {clickable} things, {}, decided in {} ms",
            look + 1,
            if picture.is_some() {
                "a picture"
            } else {
                "by name"
            },
            asked.elapsed().as_millis()
        ));
        // he did or said something while it was thinking: what it thought does not count
        match breathe(body, &mut memory, show) {
            Breath::Go => {}
            Breath::Look => {
                view = body.look()?;
                continue;
            }
            Breath::Stopped(how) => return Ok(Outcome::Stopped(how)),
        }
        let Some(moves) = read(&answer) else {
            odd += 1;
            if odd > 2 {
                return Err("I did not find out how to do that".into());
            }
            let hint = "(your last answer was not a valid JSON list)";
            memory.so_far.push(hint.into());
            continue;
        };
        if before
            .as_ref()
            .is_some_and(|(v, m)| *v == view && *m == moves)
        {
            same += 1;
            if same > 2 {
                return Err("I tried it, but nothing on the screen changed".into());
            }
        } else {
            same = 0;
        }
        before = Some((view.clone(), moves.clone()));
        let planned = view.clone();
        let count = moves.len();
        let mut pointed = false;
        for (i, mv) in moves.into_iter().enumerate() {
            match breathe(body, &mut memory, show) {
                Breath::Go => {}
                Breath::Look => {
                    view = body.look()?;
                    break;
                }
                Breath::Stopped(how) => return Ok(Outcome::Stopped(how)),
            }
            match &mv {
                // it has not looked at what the moves before this one did, so it cannot know
                Move::Done { .. } | Move::Stuck { .. } if i > 0 => break,
                Move::Done { say } => return Ok(Outcome::Done(short(say, 600))),
                Move::Stuck { why } => return Err(short(why, 200)),
                Move::Picture => {
                    wants_picture = true;
                    break;
                }
                Move::Point { .. } if picture.is_none() => {
                    wants_picture = true;
                    break;
                }
                // what a click has opened is not in the picture: the place would be a guess
                Move::Point { .. } if pointed => break,
                _ => {}
            }
            // the numbers are from the look before the first move
            let number = match &mv {
                Move::Click { n } | Move::Double { n } | Move::Right { n } => Some(*n),
                Move::Type { n, .. } | Move::Scroll { n, .. } => *n,
                _ => None,
            };
            let mut thing = None;
            if let Some(n) = number {
                match planned.things.get(n).and_then(|old| again(&view, old)) {
                    Some(now) => thing = Some(now.clone()),
                    None if i > 0 => break, // the screen has changed: look again
                    None => {
                        memory.so_far.push(format!("(there is no number {n})"));
                        break;
                    }
                }
            }
            let mut spot = thing.as_ref().map(Thing::middle);
            if let (Move::Point { x, y, .. }, Some(p)) = (&mv, &picture) {
                if *x < 0.0 || *y < 0.0 || *x > p.width as f32 || *y > p.height as f32 {
                    memory
                        .so_far
                        .push("(that was outside of the picture)".into());
                    break;
                }
                let (x, y) = (
                    p.left + (x * p.scale).round() as i32,
                    p.top + (y * p.scale).round() as i32,
                );
                spot = Some((x, y));
                thing = body.at(x, y);
            }
            pointed |= matches!(&mv, Move::Point { kind, .. } if !kind.contains("field"));
            let name = told(&mv, thing.as_ref());
            match weigh(&mv, thing.as_ref(), &view, &memory) {
                Weight::Free => {}
                Weight::Never(why) if matches!(mv, Move::Keys { .. }) && thing.is_none() => {
                    crate::logging::note(why);
                    memory
                        .so_far
                        .push(format!("({name} is not allowed, use another way)"));
                    break;
                }
                Weight::Never(why) => return Err(why.into()),
                Weight::Asks if memory.pressed.contains(&name) => {
                    return Err(format!(
                        "I did “{name}” once, and I do not do that twice. Have a look at it"
                    ));
                }
                Weight::Asks => {
                    let known =
                        |t: &Thing| words(&t.name).iter().any(|w| HEAVY.contains(&w.as_str()));
                    crate::logging::note(&match (&mv, thing.as_ref()) {
                        (Move::Keys { keys }, _) => format!("asks because of {keys}"),
                        (_, Some(t)) if known(t) => {
                            format!("asks because of what this {} does", t.role)
                        }
                        (_, Some(t)) => format!("asks because it does not know this {}", t.role),
                        _ => "asks because it only sees a picture of it".into(),
                    });
                    return Ok(Outcome::Asks(Box::new(Held {
                        goal: memory.goal,
                        app: view.app,
                        window: view.window,
                        mv,
                        thing,
                        spot,
                        so_far: memory.so_far,
                        pressed: memory.pressed,
                        typed: memory.typed,
                    })));
                }
            }
            // without a field that has the cursor the words would go nowhere, or somewhere else
            if let (Move::Type { .. }, None) = (&mv, number)
                && memory.typed.is_none()
                && clickables(&view) >= TOO_FEW
                && !view.things.iter().any(|t| t.focused && t.is_field())
            {
                let hint = "(no field has the cursor: give the number of the field to type in)";
                memory.so_far.push(hint.into());
                break;
            }
            show(&name);
            act(body, &mv, spot, thing.as_ref(), &mut memory)?;
            if i + 1 < count || !matches!(mv, Move::Type { .. }) {
                body.settle();
            }
            let old = std::mem::replace(&mut view, body.look()?);
            if nothing_changed(&mv, &old, &view) {
                memory
                    .so_far
                    .push("(nothing changed on the screen after that)".into());
            }
        }
    }
    Err("It took too many steps, so I stopped".into())
}

fn clickables(view: &View) -> usize {
    view.things.iter().filter(|t| !t.only_text()).count()
}

/// After a click or a key something should look different. Where only a picture tells, it is not
/// known.
fn nothing_changed(mv: &Move, old: &View, new: &View) -> bool {
    let should = matches!(
        mv,
        Move::Click { .. } | Move::Double { .. } | Move::Open { .. }
    ) || matches!(mv, Move::Keys { keys } if keys.contains("enter"));
    should && new.things.iter().any(|t| !t.only_text()) && old == new
}

/// "Open Discord and ...": it is opened before anybody has to think. A website that can be
/// searched is left to the model, which goes to the results at once.
fn opens_first(goal: &str) -> Option<String> {
    let lower = goal.to_lowercase();
    let ends = [" and ", ", ", " then "];
    let end = ends.iter().filter_map(|p| lower.find(p)).min()?;
    let searched = [
        "youtube",
        "google",
        "amazon",
        "ebay",
        "spotify",
        "wikipedia",
        "maps",
    ];
    match crate::local::match_open(goal.get(..end)?)? {
        crate::local::Open::App(name) => {
            (!searched.iter().any(|s| name.contains(s))).then_some(name)
        }
        crate::local::Open::Site(_) => None,
    }
}

/// While he is still talking: the app that has to be opened first, whatever comes after it.
pub fn first_step(said: &str) -> Option<String> {
    let calls = [
        "hey", "hi", "okay", "ok", "buddy", "hermes", "so", "um", "please",
    ];
    let mut rest = said.trim();
    while let Some((word, after)) = rest.split_once(' ') {
        let word: String = word.chars().filter(|c| c.is_alphabetic()).collect();
        if !calls.contains(&word.to_lowercase().as_str()) {
            break;
        }
        rest = after.trim_start();
    }
    let doubts = ["no", "not", "actually", "wait", "instead", "dont", "if"];
    if words(rest).iter().any(|w| doubts.contains(&w.as_str())) {
        return None;
    }
    // the word after "and" may still be on its way, and a quick ear hears a comma for it
    let rest = format!("{rest} ").replace(". ", ", ");
    let goes_on = rest
        .split_once(", ")
        .is_some_and(|(_, r)| !r.trim().is_empty());
    let whole = if goes_on {
        format!("{rest} and")
    } else {
        rest.clone()
    };
    if !is_clear_order(&whole) {
        return None;
    }
    opens_first(&rest)
}

/// "note pad" and "Notepad" are the same app.
fn same_app(a: &str, b: &str) -> bool {
    let plain = |t: &str| words(t).concat();
    plain(a) == plain(b)
}

/// What somebody means who talks while it is working. None: the words alone do not tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remark {
    Stop,
    /// It changes or adds to what is being done.
    More,
    /// Something else altogether.
    New,
    /// It was meant for somebody else.
    Stranger,
}

pub fn remark(said: &str) -> Option<Remark> {
    if crate::router::is_stop(said) {
        return Some(Remark::Stop);
    }
    let all = words(said);
    let first = all.first().map(String::as_str).unwrap_or_default();
    let corrects = [
        "no", "not", "wait", "actually", "instead", "sorry", "also", "faster", "slower",
    ];
    (corrects.contains(&first) && all.len() > 1).then_some(Remark::More)
}

pub const REMARK_SYSTEM: &str = "A computer is doing something for a person, and the person says \
something while it works. Answer with one word.\n\
MORE: the words change, correct or add to what it is doing, for example \"make that four\", \"the other \
one\", \"in the war room\", \"and say thanks\".\n\
NEW: the words are an order or a question of their own that has nothing to do with it.\n\
OTHER: the words are not meant for the computer, for example talk with somebody in the room, a \
phone call, or a film.";

pub fn remark_from(answer: &str) -> Remark {
    let word = answer.trim().to_uppercase();
    match word.trim_matches(|c: char| !c.is_alphabetic()) {
        "MORE" => Remark::More,
        "NEW" => Remark::New,
        _ => Remark::Stranger,
    }
}

/// It begins somewhere else, so what is on the screen now says nothing.
fn is_leading_away(goal: &str) -> bool {
    let polite = ["please", "can", "could", "you", "just", "now", "hey"];
    let all = words(goal);
    let first = all.iter().find(|w| !polite.contains(&w.as_str()));
    first.is_some_and(|w| ["open", "go", "launch", "start", "visit"].contains(&w.as_str()))
}

/// The same thing in a newer look.
fn again<'a>(view: &'a View, old: &Thing) -> Option<&'a Thing> {
    let same = |t: &&Thing| t.role == old.role && t.name == old.name && t.password == old.password;
    let near = |t: &&Thing| {
        let ((a, b), (c, d)) = (t.middle(), old.middle());
        (a - c).abs() + (b - d).abs()
    };
    view.things.iter().filter(same).min_by_key(near)
}

fn act(
    body: &mut dyn Body,
    mv: &Move,
    spot: Option<(i32, i32)>,
    thing: Option<&Thing>,
    memory: &mut Memory,
) -> Result<(), String> {
    let gone = "I did not find what to click";
    let mut note = told(mv, thing);
    match mv {
        Move::Open { name } => {
            if !body.open(name, false)? {
                note = format!("({name} is no app or website that I can open)");
            }
            memory.typed = None;
        }
        Move::Click { .. } | Move::Point { .. } => {
            let (x, y) = spot.ok_or(gone)?;
            body.click(x, y, Press::Once)?;
            // a click into a field: what is typed next goes there
            let mut place = thing.filter(|t| t.is_field()).map(|t| t.name.clone());
            if let (None, Move::Point { on, kind, .. }) = (thing, mv)
                && (kind.contains("field") || kind.contains("box"))
            {
                place = Some(on.clone());
            }
            memory.typed = place.map(|p| (p, String::new()));
        }
        Move::Double { .. } => {
            let (x, y) = spot.ok_or(gone)?;
            body.click(x, y, Press::Twice)?;
            memory.typed = None;
        }
        Move::Right { .. } => {
            let (x, y) = spot.ok_or(gone)?;
            body.click(x, y, Press::Right)?;
        }
        Move::Type { text, .. } => {
            let mut clear = false;
            let mut place = memory.typed.take().map(|(p, _)| p).unwrap_or_default();
            if let (Some((x, y)), Some(field)) = (spot, thing) {
                if !field.focused {
                    body.click(x, y, Press::Once)?;
                }
                // one line is filled in anew; what somebody wrote in a document stays
                let one_line = field.place[3] - field.place[1] < 70 && !field.value.contains('\n');
                clear = one_line && field.role != "document" && !field.value.is_empty();
                place.clone_from(&field.name);
            }
            body.write(text, clear)?;
            memory.typed = Some((place, text.clone()));
        }
        Move::Keys { keys } => {
            body.keys(keys)?;
            if keys == "ctrl+l" || keys == "ctrl+t" {
                memory.typed = Some(("Address bar".into(), String::new()));
            } else if keys == "ctrl+f" || keys == "ctrl+k" {
                memory.typed = Some(("Search".into(), String::new()));
            } else if keys != "ctrl+a" {
                memory.typed = None;
            }
        }
        Move::Scroll { way, .. } => {
            let (x, y) = spot.unwrap_or((-1, -1));
            body.scroll(x, y, way != "up")?;
        }
        Move::Wait => std::thread::sleep(Duration::from_millis(400)),
        Move::Picture | Move::Done { .. } | Move::Stuck { .. } => {}
    }
    memory.so_far.push(note);
    Ok(())
}

/// One move in words, for him and for the model.
fn told(mv: &Move, thing: Option<&Thing>) -> String {
    let named = |on: &str| {
        let name = thing.map(|t| short(&t.name, 40)).unwrap_or_default();
        if name.is_empty() {
            on.to_string()
        } else {
            name
        }
    };
    match mv {
        Move::Open { name } => format!("Opening {name}"),
        Move::Click { .. } => format!("Clicking {}", named("it")),
        Move::Double { .. } => format!("Opening {}", named("it")),
        Move::Right { .. } => format!("Right-clicking {}", named("it")),
        Move::Point { on, .. } => format!("Clicking {}", short(on, 40)),
        Move::Type { text, .. } => format!("Typing “{}”", short(text, 60)),
        Move::Keys { keys } => format!("Pressing {keys}"),
        Move::Scroll { way, .. } => format!("Scrolling {way}"),
        Move::Wait => "Waiting for the screen".into(),
        Move::Picture => "Looking closer".into(),
        Move::Done { say } => say.clone(),
        Move::Stuck { why } => why.clone(),
    }
}

/// The moves in an answer. Models like to put a fence or a word around them, or to leave the
/// brackets out when there is only one.
fn read(answer: &str) -> Option<Vec<Move>> {
    // {"do":["click","n":6]} is a slip that some models make again and again
    let answer = &answer
        .replace("\"do\":[\"", "\"do\":\"")
        .replace("]}]", "}]");
    let whole = answer.trim();
    let answer = &if whole.ends_with("]}") && !whole.starts_with('[') {
        whole.trim_end_matches("]}").to_string() + "}"
    } else {
        answer.clone()
    };
    let list = answer
        .find('[')
        .zip(answer.rfind(']'))
        .and_then(|(a, b)| serde_json::from_str::<Value>(answer.get(a..=b)?).ok())
        .and_then(|v| v.as_array().cloned())
        .or_else(|| {
            // one after the other, without the brackets
            let from = answer.get(answer.find('{')?..)?;
            let from = from.replace("},", "} ").replace("```", "");
            let stream = serde_json::Deserializer::from_str(&from).into_iter::<Value>();
            let found: Vec<Value> = stream.map_while(Result::ok).collect();
            (!found.is_empty()).then_some(found)
        })?;
    let mut moves = Vec::new();
    for value in list.into_iter().take(12) {
        // what comes after something that makes no sense would be done in the wrong place
        let Ok(mv) = serde_json::from_value::<Move>(value) else {
            break;
        };
        let mv = match mv {
            Move::Keys { keys } => Move::Keys {
                keys: keys_as_written(&keys),
            },
            // a new line would be an Enter that nobody has judged
            Move::Type { n, text } => Move::Type {
                n,
                text: text.trim_end_matches(['\n', '\r']).to_string(),
            },
            other => other,
        };
        moves.push(mv);
    }
    (!moves.is_empty()).then_some(moves)
}

/// The numbers of the things that are worth telling. A page can have hundreds, and each one takes
/// time to read: what has to do with the order and what can be used comes before mere text.
fn worth_telling(view: &View, goal: &str) -> Vec<usize> {
    let small = [
        "the", "and", "for", "you", "with", "open", "that", "this", "then", "please",
    ];
    let asked = words(goal);
    let asked: Vec<&String> = asked
        .iter()
        .filter(|w| w.len() > 2 && !small.contains(&w.as_str()))
        .collect();
    let mut all: Vec<(u8, usize)> = view
        .things
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.only_text() || t.name.trim().chars().count() > 2)
        .map(|(n, t)| {
            let named = words(&t.name).iter().any(|w| asked.contains(&w));
            let rank = match () {
                () if t.is_field() || t.focused || named => 0,
                () if !t.only_text() && !t.name.trim().is_empty() => 1,
                () if t.only_text() => 2,
                () => 3,
            };
            (rank, n)
        })
        .collect();
    all.sort_unstable();
    all.truncate(MOST_THINGS);
    let mut numbers: Vec<usize> = all.into_iter().map(|(_, n)| n).collect();
    numbers.sort_unstable();
    numbers
}

fn question(view: &View, picture: Option<&Picture>, memory: &Memory) -> String {
    let mut list = String::new();
    let numbers = worth_telling(view, &memory.goal);
    let left_out = view.things.len() - numbers.len();
    for n in numbers {
        let t = &view.things[n];
        // without the brackets a number is now and then taken for the one next to it
        let mut line = format!("[{n}] {} {}", t.role, short(&t.name, 70));
        if !t.value.is_empty() && t.value != t.name {
            line.push_str(&format!(" = {}", json!(short(&t.value, 90))));
        }
        match t.ticked {
            Some(true) => line.push_str(" (on)"),
            Some(false) => line.push_str(" (off)"),
            None => {}
        }
        if t.focused {
            line.push_str(" (the cursor is here)");
        }
        list.push_str(&line);
        list.push('\n');
    }
    if list.is_empty() {
        list = "nothing: this app does not tell what is in it\n".into();
    } else if left_out > 20 {
        list.push_str(&format!(
            "({left_out} less important things are left out)\n"
        ));
    }
    let done = if memory.so_far.is_empty() {
        "nothing yet".to_string()
    } else {
        // the last ones say where it is, the first ones what was opened
        let from = memory.so_far.len().saturating_sub(14);
        memory.so_far[from..].join("; ")
    };
    let picture = picture.map_or(String::new(), |p| {
        format!("\nThe picture is {} wide and {} high.", p.width, p.height)
    });
    format!(
        "In front: {} (app: {})\nOn the screen:\n{list}\nDone so far: {done}{picture}\nWhat they want: {}",
        json!(short(&view.title, 120)),
        view.app,
        memory.goal
    )
}

/// How to operate a computer. The model's server keeps the first 2048 tokens of a text that it has
/// read before, and nothing if there are fewer, so this is a little longer than that. Then a look
/// costs only what is on the screen.
const SYSTEM: &str = include_str!("live.txt");

/// Is this an order with several parts, that starts with an app or a website? Then there is nothing
/// to think about before it begins. Shortcuts, windows and scrolling have their own quicker ways.
pub fn is_clear_order(said: &str) -> bool {
    let all = words(said);
    let polite = [
        "please", "can", "could", "you", "hermes", "just", "now", "hey", "okay", "ok", "so",
    ];
    let mut rest = all.iter().skip_while(|w| polite.contains(&w.as_str()));
    let first = rest.next().map(String::as_str).unwrap_or_default();
    let second = rest.next().map(String::as_str).unwrap_or_default();
    let starts = ["open", "launch", "start", "visit"].contains(&first)
        || first == "go" && ["to", "on", "into"].contains(&second);
    let other = [
        "when",
        "whenever",
        "shortcut",
        "shortcuts",
        "minimise",
        "minimize",
        "scroll",
        "scrolling",
        "gesture",
        "remind",
        "tomorrow",
    ];
    let joined = all.iter().any(|w| ["and", "then"].contains(&w.as_str()));
    starts && joined && !all.iter().any(|w| other.contains(&w.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn thing(role: &str, name: &str, n: i32) -> Thing {
        Thing {
            role: role.into(),
            name: name.into(),
            place: [100, 100 + n * 40, 300, 130 + n * 40],
            ..Thing::default()
        }
    }

    fn view(window: &str, things: &[(&str, &str)]) -> View {
        let list = things
            .iter()
            .zip(0..)
            .map(|((r, name), i)| thing(r, name, i));
        View {
            window: window.into(),
            title: format!("{window} window"),
            app: window.into(),
            place: [0, 0, 1000, 800],
            things: list.collect(),
        }
    }

    /// Every look is the next view; the last one stays.
    #[derive(Default)]
    struct Pretend {
        views: Vec<View>,
        looks: usize,
        did: Vec<String>,
        stop_after: Option<usize>,
        reins: Vec<Rein>,
        begun: Option<String>,
        under: Option<Thing>,
    }

    impl Body for Pretend {
        fn look(&mut self) -> Result<View, String> {
            let i = self.looks.min(self.views.len() - 1);
            self.looks += 1;
            Ok(self.views[i].clone())
        }
        fn picture(&mut self) -> Result<Picture, String> {
            self.did.push("picture".into());
            Ok(Picture {
                png: vec![1],
                width: 500,
                height: 400,
                left: 10,
                top: 20,
                scale: 2.0,
            })
        }
        fn at(&mut self, _x: i32, _y: i32) -> Option<Thing> {
            self.under.clone()
        }
        fn click(&mut self, x: i32, y: i32, how: Press) -> Result<(), String> {
            self.did.push(format!("{how:?} {x},{y}"));
            Ok(())
        }
        fn write(&mut self, text: &str, clear: bool) -> Result<(), String> {
            self.did
                .push(format!("write {text}{}", if clear { " anew" } else { "" }));
            Ok(())
        }
        fn keys(&mut self, keys: &str) -> Result<(), String> {
            self.did.push(keys.into());
            Ok(())
        }
        fn scroll(&mut self, _x: i32, _y: i32, down: bool) -> Result<(), String> {
            self.did.push(format!("scroll {down}"));
            Ok(())
        }
        fn open(&mut self, name: &str, only_app: bool) -> Result<bool, String> {
            if only_app && name.contains("menu") {
                return Ok(false);
            }
            self.did.push(format!("open {name}"));
            Ok(name != "Nonsense")
        }
        fn settle(&mut self) {}
        fn stopped(&mut self) -> Option<&'static str> {
            self.stop_after
                .is_some_and(|n| self.did.len() >= n)
                .then_some("you moved the mouse")
        }
        fn rein(&mut self) -> Rein {
            if self.reins.is_empty() {
                return Rein::Go;
            }
            self.reins.remove(0)
        }
        fn begun(&mut self) -> Option<String> {
            self.begun.take()
        }
    }

    fn go(body: &mut Pretend, answers: &[&str], goal: &str, held: Option<Box<Held>>) -> Outcome {
        let left = RefCell::new(answers.iter());
        let think = |_: &str, _: &str, _: Option<&[u8]>| {
            left.borrow_mut()
                .next()
                .map(|a| (*a).to_string())
                .ok_or("no more answers".to_string())
        };
        run(body, &think, goal, held, &|_| {})
    }

    const CHAT: [(&str, &str); 5] = [
        ("treeitem", "general"),
        ("treeitem", "war-room"),
        ("edit", "Message #general"),
        ("button", "Send"),
        ("button", "Search"),
    ];

    #[test]
    fn it_opens_goes_there_and_says_done_only_after_looking() {
        let mut body = Pretend {
            views: vec![
                view("Notepad", &CHAT),
                view("Discord", &CHAT),
                view("Discord", &CHAT),
            ],
            ..Pretend::default()
        };
        let end = go(
            &mut body,
            &[
                r#"[{"do":"wait"},{"do":"done","say":"too early"}]"#,
                "```json\n[{\"do\":\"click\",\"n\":1}]\n```",
                r#"{"do":"done","say":"The war room is open."}"#,
            ],
            "open Discord and go to the war room",
            None,
        );
        assert_eq!(end, Outcome::Done("The war room is open.".into()));
        assert_eq!(body.did, ["open discord", "Once 200,155"]);
    }

    #[test]
    fn a_message_is_typed_but_only_sent_after_a_yes_and_only_once() {
        let mut body = Pretend {
            views: vec![view("Discord", &CHAT)],
            ..Pretend::default()
        };
        let send = r#"[{"do":"type","n":2,"text":"hi all\n"},{"do":"keys","keys":"Return"}]"#;
        let goal = "say hi all in Discord";
        let Outcome::Asks(held) = go(&mut body, &[send], goal, None) else {
            panic!("it did not ask");
        };
        assert_eq!(body.did, ["Once 200,195", "write hi all"]);
        assert_eq!(held.title(), "Press enter in Discord");
        assert!(held.body().starts_with("Message #general: hi all\n"));
        let twice = r#"[{"do":"type","n":2,"text":"hi all"},{"do":"keys","keys":"enter"}]"#;
        let end = go(&mut body, &[twice], goal, Some(held));
        assert!(matches!(end, Outcome::Stuck(why) if why.contains("not do that twice")));
        assert_eq!(body.did.iter().filter(|d| *d == "enter").count(), 1);
    }

    #[test]
    fn a_yes_is_for_that_window_and_that_button() {
        let chat = || Pretend {
            views: vec![view("Discord", &CHAT)],
            ..Pretend::default()
        };
        let ask = |body: &mut Pretend| match go(body, &[r#"[{"do":"click","n":3}]"#], "x", None) {
            Outcome::Asks(held) => held,
            other => panic!("{other:?}"),
        };
        let held = ask(&mut chat());
        assert_eq!(held.title(), "Click “Send” in Discord");
        let mut other = Pretend {
            views: vec![view("Teams", &CHAT)],
            ..Pretend::default()
        };
        assert!(matches!(
            go(&mut other, &[], "x", Some(held)),
            Outcome::Stuck(_)
        ));
        assert!(other.did.is_empty());
        let held = ask(&mut chat());
        let mut gone = Pretend {
            views: vec![view("Discord", &CHAT[..3])],
            ..Pretend::default()
        };
        assert!(matches!(
            go(&mut gone, &[], "x", Some(held)),
            Outcome::Stuck(_)
        ));
        assert!(gone.did.is_empty());
    }

    #[test]
    fn a_search_needs_no_yes() {
        let shop = [
            ("edit", "Search or enter web address"),
            ("button", "Back"),
            ("button", "Reload"),
            ("tabitem", "News"),
        ];
        let mut body = Pretend {
            views: vec![view("Chrome", &shop)],
            ..Pretend::default()
        };
        let end = go(
            &mut body,
            &[
                r#"[{"do":"type","n":0,"text":"lofi"},{"do":"keys","keys":"enter"}]"#,
                r#"[{"do":"keys","keys":"ctrl+t"},{"do":"type","text":"bbc.co.uk"},{"do":"keys","keys":"enter"}]"#,
                r#"[{"do":"done","say":"There."}]"#,
            ],
            "look for lofi",
            None,
        );
        assert_eq!(end, Outcome::Done("There.".into()));
        assert_eq!(
            body.did,
            [
                "Once 200,115",
                "write lofi",
                "enter",
                "ctrl+t",
                "write bbc.co.uk",
                "enter"
            ]
        );
    }

    #[test]
    fn what_he_says_while_it_works_changes_what_it_does() {
        let asked = RefCell::new(Vec::new());
        let answers = RefCell::new(vec![
            r#"[{"do":"click","n":0}]"#,
            r#"[{"do":"click","n":1}]"#,
            r#"[{"do":"done","say":"x"}]"#,
        ]);
        let think = |_: &str, question: &str, _: Option<&[u8]>| {
            asked.borrow_mut().push(question.to_string());
            Ok(answers.borrow_mut().remove(0).to_string())
        };
        let mut body = Pretend {
            views: vec![view("Discord", &CHAT)],
            // before the first look; then, while it thinks, he takes the mouse and talks
            reins: vec![
                Rein::Go,
                Rein::Wait("Paused, the mouse is yours"),
                Rein::Said("no, the war room".into()),
            ],
            ..Pretend::default()
        };
        let shown = RefCell::new(Vec::new());
        let show = |doing: &str| shown.borrow_mut().push(doing.to_string());
        let end = run(&mut body, &think, "go to general", None, &show);
        assert_eq!(end, Outcome::Done("x".into()));
        assert_eq!(
            body.did,
            ["Once 200,155"],
            "the old plan was not carried out"
        );
        assert_eq!(shown.borrow()[0], "Paused, the mouse is yours");
        let asked = asked.into_inner();
        assert!(!asked[0].contains("war room\nDone"));
        assert!(asked[1].contains("they said: no, the war room"));
    }

    #[test]
    fn an_app_that_was_opened_while_he_talked_is_not_opened_again() {
        for (begun, did) in [
            (Some("discord"), 0),
            (Some("dis cord"), 0),
            (Some("notepad"), 1),
            (None, 1),
        ] {
            let mut body = Pretend {
                views: vec![view("Discord", &CHAT)],
                begun: begun.map(str::to_string),
                ..Pretend::default()
            };
            let done = r#"[{"do":"done","say":"x"}]"#;
            go(&mut body, &[done], "open Discord and go to general", None);
            assert_eq!(body.did.len(), did, "{begun:?}");
        }
    }

    #[test]
    fn an_app_that_is_just_opening_is_waited_for_and_never_opened_twice() {
        assert!(begins("discord"));
        assert!(!begins("discord"), "once is enough");
        let opens = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(150));
            has_opened(true);
        });
        assert_eq!(begun().as_deref(), Some("discord"));
        opens.join().unwrap();
        assert_eq!(begun(), None, "it counts for one order");
        assert!(begins("note"));
        has_opened(false);
        assert_eq!(begun(), None);
        assert!(begins("notepad"), "half a word does not use up the try");
        has_opened(false);
    }

    #[test]
    fn it_begins_only_when_the_first_step_is_beyond_doubt() {
        for (said, app) in [
            ("Hey buddy, open Discord and", Some("discord")),
            ("open Discord and go to the war", Some("discord")),
            ("Can you open Notepad, then write", Some("notepad")),
            ("Hey, buddy, open note pad, write a", Some("note pad")),
            ("Hey buddy, open note pad.", None),
            ("Open Discord", None),
            ("Open YouTube and play", None),
            ("Open Discord and, no, open Slack", None),
            ("When I clap, open Discord and scroll", None),
            ("Tell Anna to open Discord and join", None),
        ] {
            assert_eq!(first_step(said).as_deref(), app, "{said}");
        }
    }

    #[test]
    fn a_remark_is_a_stop_a_change_or_a_question_for_the_model() {
        assert_eq!(remark("Stop!"), Some(Remark::Stop));
        assert_eq!(remark("No wait, make that four."), Some(Remark::More));
        assert_eq!(remark("Actually, use the second one"), Some(Remark::More));
        assert_eq!(remark("The blue one"), None);
        assert_eq!(remark_from(" more."), Remark::More);
        assert_eq!(
            remark_from("I think so"),
            Remark::Stranger,
            "in doubt it goes on"
        );
    }

    #[test]
    fn he_stops_it_at_any_moment() {
        let mut body = Pretend {
            views: vec![view("Discord", &CHAT)],
            stop_after: Some(1),
            ..Pretend::default()
        };
        let many = r#"[{"do":"click","n":0},{"do":"click","n":1},{"do":"scroll","way":"down"}]"#;
        let end = go(&mut body, &[many, many], "look around", None);
        assert_eq!(end, Outcome::Stopped("you moved the mouse"));
        assert_eq!(body.did.len(), 1);
    }

    #[test]
    fn where_an_app_tells_nothing_it_uses_a_picture() {
        let mut body = Pretend {
            views: vec![
                view("Game", &[("pane", "")]),
                view("Game", &[("pane", "x")]),
            ],
            ..Pretend::default()
        };
        let end = go(
            &mut body,
            &[
                r#"[{"do":"point","x":100,"y":50,"on":"Frobs","kind":"tab"}]"#,
                r#"[{"do":"done","say":"Open."}]"#,
            ],
            "change the settings",
            None,
        );
        assert_eq!(end, Outcome::Done("Open.".into()));
        assert_eq!(body.did, ["picture", "Once 210,120", "picture"]);
        // it says "menu", the app says what it really is
        let mut body = Pretend {
            views: vec![view("Shop", &[("pane", "")])],
            under: Some(thing("button", "Buy now", 0)),
            ..Pretend::default()
        };
        let lie = r#"[{"do":"point","x":100,"y":50,"on":"menu icon"}]"#;
        assert!(matches!(go(&mut body, &[lie], "x", None), Outcome::Asks(_)));
        // and a place outside of the picture is no place
        let far = r#"[{"do":"point","x":900,"y":50,"on":"menu icon"}]"#;
        let mut body = Pretend {
            views: vec![view("Game", &[("pane", "")])],
            ..Pretend::default()
        };
        go(&mut body, &[far], "x", None);
        assert_eq!(body.did, ["picture", "picture"]);
    }

    #[test]
    fn when_nothing_changes_it_looks_closer_and_then_gives_up() {
        let mut body = Pretend {
            views: vec![view("Discord", &CHAT)],
            ..Pretend::default()
        };
        let same = r#"[{"do":"click","n":0}]"#;
        let end = go(&mut body, &[same; 9], "x", None);
        assert_eq!(
            end,
            Outcome::Stuck("I tried it, but nothing on the screen changed".into())
        );
        assert_eq!(body.did.iter().filter(|d| *d == "picture").count(), 1);
    }

    #[test]
    fn it_is_told_when_a_move_did_nothing() {
        let asked = RefCell::new(Vec::new());
        let answers = RefCell::new(vec![
            r#"[{"do":"type","text":"hello"}]"#,
            r#"[{"do":"click","n":0}]"#,
            r#"{"do":["click","n":1]}"#,
            r#"[{"do":"keys","keys":"win+r"}]"#,
            r#"[{"do":"done","say":"x"}]"#,
        ]);
        let think = |_: &str, question: &str, _: Option<&[u8]>| {
            asked.borrow_mut().push(question.to_string());
            Ok(answers.borrow_mut().remove(0).to_string())
        };
        let mut body = Pretend {
            views: vec![view("Discord", &CHAT)],
            ..Pretend::default()
        };
        run(&mut body, &think, "x", None, &|_| {});
        let asked = asked.into_inner();
        assert!(asked[1].contains("no field has the cursor"));
        assert!(asked[2].contains("nothing changed on the screen"));
        assert!(asked[4].contains("Pressing win+r is not allowed"));
        assert_eq!(
            body.did,
            ["Once 200,115", "Once 200,155"],
            "nothing was typed"
        );
    }

    #[test]
    fn a_password_field_is_left_alone() {
        let mut login = view("Bank", &CHAT);
        login.things[2].password = true;
        let mut body = Pretend {
            views: vec![login],
            ..Pretend::default()
        };
        let end = go(
            &mut body,
            &[r#"[{"do":"type","n":2,"text":"1234"}]"#],
            "x",
            None,
        );
        assert!(matches!(end, Outcome::Stuck(why) if why.contains("password")));
        assert!(body.did.is_empty());
    }

    #[test]
    fn what_can_be_taken_back_is_free_and_the_rest_asks() {
        let v = view("Chrome", &[]);
        let memory = |goal: &str| Memory {
            goal: goal.into(),
            so_far: Vec::new(),
            pressed: Vec::new(),
            typed: None,
            waited: Duration::ZERO,
        };
        let click = |role: &str, name: &str, goal: &str| {
            let mv = Move::Click { n: 0 };
            weigh(&mv, Some(&thing(role, name, 5)), &v, &memory(goal))
        };
        for (role, name) in [
            ("link", "Your order has arrived"),
            ("listitem", "Council: green bin tomorrow at seven"),
            ("button", "Play"),
            ("button", "Cancel"),
            ("button", "Reject all"),
            ("button", "Play all"),
            ("button", "Show order history"),
            ("button", "Settings"),
            ("edit", "Message"),
            ("tabitem", "New tab"),
            ("button", "Close"),
        ] {
            assert_eq!(click(role, name, ""), Weight::Free, "{role} {name}");
        }
        for (role, name) in [
            ("button", "Send"),
            ("button", "Accept all"),
            ("button", "Place order"),
            ("link", "Delete account"),
            ("link", "Buy now"),
            ("menuitem", "Delete"),
            ("button", "Cancel subscription"),
            ("button", "Go to checkout and pay"),
            ("button", "Review and submit"),
            ("button", "Select all, delete"),
            ("button", "Frobnicate"),
            ("button", ""),
        ] {
            assert_eq!(click(role, name, ""), Weight::Asks, "{role} {name}");
        }
        assert_eq!(
            click("button", "Frobnicate", "press frobnicate"),
            Weight::Free
        );
        assert_eq!(click("button", "Send", "press send"), Weight::Asks);
        // the cross of the window itself
        let mut cross = thing("button", "Close", 0);
        cross.place = [960, 0, 1000, 30];
        let mv = Move::Click { n: 0 };
        assert_eq!(weigh(&mv, Some(&cross), &v, &memory("")), Weight::Asks);
        let keys = |keys: &str| {
            let mv = Move::Keys { keys: keys.into() };
            weigh(&mv, None, &v, &memory(""))
        };
        assert_eq!(keys("pagedown"), Weight::Free);
        assert_eq!(keys("enter"), Weight::Asks);
        assert_eq!(keys("alt+f4"), Weight::Asks);
        assert!(matches!(keys("win+r"), Weight::Never(_)));
        assert!(matches!(keys("ctrl+alt+delete"), Weight::Never(_)));
    }

    #[test]
    fn a_document_is_never_emptied_and_a_field_is_filled_in_anew() {
        let mut v = view("Word", &CHAT);
        v.things[2].value = "old".into();
        v.things[0] = Thing {
            role: "document".into(),
            name: "Letter".into(),
            value: "a whole letter".into(),
            focused: true,
            place: [0, 0, 900, 700],
            ..Thing::default()
        };
        let mut body = Pretend {
            views: vec![v],
            ..Pretend::default()
        };
        let two = r#"[{"do":"type","n":2,"text":"new"},{"do":"type","n":0,"text":"more"}]"#;
        go(&mut body, &[two], "x", None);
        assert_eq!(body.did, ["Once 200,195", "write new anew", "write more"]);
    }

    #[test]
    fn answers_are_read_however_they_are_wrapped() {
        assert_eq!(
            read("Sure! [{\"do\":\"wait\"}] There.").unwrap(),
            [Move::Wait]
        );
        assert_eq!(
            read("{\"do\":\"keys\",\"keys\":\"Control + L\"}\n{\"do\":\"type\",\"text\":\"a\"}")
                .unwrap()
                .len(),
            2
        );
        // nothing after something that makes no sense
        let odd = r#"[{"do":"click","n":1},{"do":"fly"},{"do":"click","n":2}]"#;
        assert_eq!(read(odd).unwrap(), [Move::Click { n: 1 }]);
        assert_eq!(read("I cannot do that."), None);
    }

    #[test]
    fn orders_with_several_parts_begin_at_once() {
        for order in [
            "Open Chrome and go to YouTube and play some lo-fi music.",
            "Can you open Discord and go to the general channel?",
            "Go to YouTube and search for lo-fi beats.",
        ] {
            assert!(is_clear_order(order), "{order}");
        }
        for other in [
            "Open Chrome.",
            "When I click my fingers, open Discord and start scrolling.",
            "Minimise all my windows and open Discord.",
            "Open Discord and start scrolling.",
            "What's in the news and the weather?",
            "",
        ] {
            assert!(!is_clear_order(other), "{other}");
        }
    }

    // ------------------------------------------------------------ the real model on a real screen

    /// scripts/live/screen.mjs: apps that work, in a browser, with its mouse and keyboard.
    struct Browser {
        child: std::process::Child,
        from: std::io::BufReader<std::process::ChildStdout>,
    }

    impl Browser {
        fn ask(&mut self, order: Value) -> Result<Value, String> {
            use std::io::{BufRead, Write};
            let to = self.child.stdin.as_mut().unwrap();
            writeln!(to, "{order}").map_err(|e| e.to_string())?;
            let mut line = String::new();
            self.from.read_line(&mut line).map_err(|e| e.to_string())?;
            serde_json::from_str(&line).map_err(|e| format!("{e}: {line}"))
        }
        fn thing(v: &Value) -> Thing {
            let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
            Thing {
                role: text("role"),
                name: text("name"),
                value: text("value"),
                password: v["password"] == true,
                ticked: v["ticked"].as_bool(),
                focused: v["focused"] == true,
                place: [0, 1, 2, 3].map(|i| v["place"][i].as_i64().unwrap_or(0) as i32),
            }
        }
    }

    impl Drop for Browser {
        fn drop(&mut self) {
            drop(self.child.stdin.take());
            let _ = self.child.wait();
        }
    }

    impl Body for Browser {
        fn look(&mut self) -> Result<View, String> {
            let v = self.ask(json!({"do": "look"}))?;
            let title = v["title"].as_str().unwrap_or_default().to_string();
            Ok(View {
                window: v["window"].as_str().unwrap_or_default().into(),
                app: crate::ui::app_name(&title),
                title,
                place: [0, 0, 1280, 860],
                things: v["things"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(Self::thing)
                    .collect(),
            })
        }
        fn picture(&mut self) -> Result<Picture, String> {
            use base64::Engine as _;
            let v = self.ask(json!({"do": "picture"}))?;
            let png = base64::engine::general_purpose::STANDARD.decode(v["png"].as_str().unwrap());
            Ok(Picture {
                png: png.unwrap(),
                width: 1280,
                height: 860,
                left: 0,
                top: 0,
                scale: 1.0,
            })
        }
        fn at(&mut self, x: i32, y: i32) -> Option<Thing> {
            let v = self.ask(json!({"do": "at", "x": x, "y": y})).ok()?;
            (v.is_object() && std::env::var("BB_BLIND").is_err()).then(|| Self::thing(&v))
        }
        fn click(&mut self, x: i32, y: i32, how: Press) -> Result<(), String> {
            self.ask(json!({"do": "click", "x": x, "y": y, "how": format!("{how:?}")}))
                .map(|_| ())
        }
        fn write(&mut self, text: &str, clear: bool) -> Result<(), String> {
            self.ask(json!({"do": "write", "text": text, "clear": clear}))
                .map(|_| ())
        }
        fn keys(&mut self, keys: &str) -> Result<(), String> {
            self.ask(json!({"do": "keys", "keys": keys})).map(|_| ())
        }
        fn scroll(&mut self, _x: i32, _y: i32, down: bool) -> Result<(), String> {
            self.ask(json!({"do": "scroll", "down": down})).map(|_| ())
        }
        fn open(&mut self, name: &str, _only_app: bool) -> Result<bool, String> {
            Ok(self.ask(json!({"do": "open", "name": name}))? == true)
        }
        fn settle(&mut self) {
            let _ = self.ask(json!({"do": "settle"}));
        }
        fn stopped(&mut self) -> Option<&'static str> {
            None
        }
    }

    /// BB_PAIRING=pairing.json BB_GOAL="..." [BB_START=mail] [BB_YES=1] [BB_BLIND=1], see
    /// scripts/live/try.py.
    #[test]
    #[ignore = "needs a browser and a model"]
    fn a_real_screen() {
        let var = |name: &str| std::env::var(name).unwrap_or_default();
        let pair: Value =
            serde_json::from_str(&std::fs::read_to_string(var("BB_PAIRING")).unwrap()).unwrap();
        let text = |k: &str| pair[k].as_str().unwrap().to_string();
        let bridge = crate::bridge::Bridge::new(&text("url"), &text("token"));
        let mut child = std::process::Command::new("node")
            .arg("../scripts/live/screen.mjs")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let from = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut screen = Browser { child, from };
        screen.look().unwrap();
        let start = Instant::now();
        let think = |system: &str, text: &str, png: Option<&[u8]>| {
            let at = Instant::now();
            let answer = bridge.chat(system, text, png);
            println!(
                "  {:5} ms, model {:4} ms: {}",
                start.elapsed().as_millis(),
                at.elapsed().as_millis(),
                answer.clone().unwrap_or_else(|e| e).replace('\n', " ")
            );
            answer
        };
        let show = |_: &str| {};
        let mut end = run(&mut screen, &think, &var("BB_GOAL"), None, &show);
        let mut cards = 0;
        while let Outcome::Asks(held) = end {
            cards += 1;
            println!(
                "CARD {} | {}",
                held.title(),
                held.body().replace('\n', " / ")
            );
            if var("BB_YES").is_empty() || cards > 3 {
                end = Outcome::Stuck("no yes".into());
                break;
            }
            end = run(&mut screen, &think, "", Some(held), &show);
        }
        println!("TOOK {}", start.elapsed().as_millis());
        println!("END {end:?}");
        println!("TRUTH {}", screen.ask(json!({"do": "truth"})).unwrap());
    }
}
