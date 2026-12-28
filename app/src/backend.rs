//! The seams between the controller (flow.rs) and the real desktop:
//! speech, Hermes, the keyboard and the screen.

use crate::bridge::{Health, Page, PendingApproval, RunState, VoiceName};
use crate::config::Config;
use crate::flow::Event;
use crate::hands::{Outcome, Plan};
use crate::live::Held;
pub use crate::platform::paste::Landed;
use crate::router::Place;
use crate::senses::Known;
use crate::shortcuts::{Book, Step};
use crate::ui::Tally;
use std::sync::Arc;
use std::sync::mpsc::Sender;

/// A picture of the whole screen, RGBA, top row first.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// One recording in progress. Stopping it returns a WAV file's bytes.
pub trait Capture: Send {
    fn stop(self: Box<Self>) -> Result<Vec<u8>, String>;
    /// Gives what was recorded so far, as often as it is asked. None: it cannot.
    fn peek(&self) -> Option<Peek> {
        None
    }
}

pub type Peek = Arc<dyn Fn() -> Option<Vec<u8>> + Send + Sync>;

/// What a coding session is asked to do.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionRequest {
    pub name: String,
    /// Repository folder, or empty to use `name` as the folder.
    pub path: String,
    pub first_message: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct SessionInfo {
    pub name: String,
    pub path: String,
    pub status: String,
    pub started: String,
}

/// Everything the controller needs from the outside world. One real implementation
/// (AppBackend) and test doubles implement this.
pub trait Backend: Send + Sync {
    fn health(&self) -> Result<Health, String>;
    fn transcribe(&self, wav: &[u8]) -> Result<String, String>;
    fn cleanup(&self, transcript: &str) -> Result<String, String>;
    fn rewrite(&self, selection: &str, instruction: &str) -> Result<String, String>;
    fn ask(&self, question: &str, screen_png: Option<&[u8]>) -> Result<String, String>;

    fn start_run(&self, input: &str) -> Result<String, String>;
    fn run_state(&self, run_id: &str) -> Result<RunState, String>;
    fn answer_approval(
        &self,
        run_id: &str,
        approval: &PendingApproval,
        approve: bool,
    ) -> Result<(), String>;
    fn stop_run(&self, run_id: &str) -> Result<(), String>;

    fn active_title(&self) -> String;
    /// Something that tells the window in front apart from all others; empty if unknown.
    fn active_window(&self) -> String;
    /// Is that window still in front? If only our own window took its place, it is
    /// brought back first.
    fn still_in(&self, window: &str) -> bool;
    /// Where somebody talks: can the cursor write there, is something selected?
    fn place(&self) -> Place;
    /// The window in front, in pixels of the screen: left, top, right, bottom.
    fn front_window(&self) -> Option<[f32; 4]>;
    /// Asks a model what words are meant for that do not settle it by themselves.
    fn decide(&self, words: &str, place: &Place) -> Result<String, String>;
    /// Puts text on the clipboard, for when it cannot be typed.
    fn copy_text(&self, text: &str) -> Result<(), String>;
    /// What is selected in the app in front. It waits until Ctrl and Alt are let go.
    fn selected_text(&self) -> Result<String, String>;
    /// Opens an app on this computer and says its name. None: there is none that fits.
    fn open_app(&self, name: &str) -> Result<Option<String>, String>;
    fn open_site(&self, address: &str) -> Result<(), String>;
    /// Asks a model something that has nothing to do with the screen.
    fn think(&self, system: &str, question: &str) -> Result<String, String>;
    /// Does one step of a shortcut on this computer, and looks whether it happened.
    fn perform(&self, step: &Step) -> Result<(), String>;
    /// Waits until something that was just opened is in front and ready. `before`: the window
    /// that was in front until then.
    fn settle_in(&self, before: &str);
    fn save_book(&self, book: &Book) -> Result<(), String>;
    /// Clicks and types in a window, with Cua. `approved`: steps that he has said yes to.
    fn use_window(&self, request: &str, window: &str, approved: Option<Plan>) -> Outcome;
    /// Does something on the screen with his mouse and keyboard, in any app, looking all the time.
    /// `held`: a move that he has said yes to. `show` is told every move in words.
    fn take_over(
        &self,
        goal: &str,
        held: Option<Box<Held>>,
        show: &dyn Fn(&str),
    ) -> crate::live::Outcome;
    /// He wants the mouse back.
    fn let_go(&self);
    /// What it is doing on the screen right now, in his words. None: nothing.
    fn working_on(&self) -> Option<String>;
    /// It waits with that while he talks, or goes on.
    fn hold(&self, on: bool);
    /// He has said something about it: it goes on with that in mind.
    fn steer(&self, words: &str);
    /// Opens an app while he is still talking, and knows that when the order comes.
    fn begin_early(&self, name: &str);
    /// What the laptop's own ear makes of a recording, at once and roughly.
    fn glimpse(&self, wav: &[u8]) -> Option<String>;
    /// Listens from now on as the settings say.
    fn listen(&self, cfg: &Config, tx: &Sender<Event>);
    /// Says something aloud, without waiting for the end of it.
    fn speak(&self, text: &str, who: &str);
    fn hush(&self);
    fn voices(&self) -> Vec<VoiceName>;
    /// Opens a page that was drawn for him.
    fn show_page(&self, page: &Page) -> Result<(), String>;
    /// His own clicks and claps.
    fn known(&self) -> Known;
    fn save_known(&self, known: &Known) -> Result<(), String>;
    fn start_with_windows(&self, on: bool) -> Result<(), String>;
    /// The address of a website that somebody calls by its name. None: it is no website.
    fn site_of(&self, name: &str) -> Option<String>;
    /// Somebody is about to talk: whoever listens should be awake by the time they stop.
    fn wake(&self);
    /// Puts text where the cursor is and says whether that could be checked. `join`: it goes
    /// on after what stands there, so a missing space is added.
    fn type_text(&self, text: &str, join: bool) -> Result<Landed, String>;
    fn screenshot(&self) -> Result<Screen, String>;
    fn start_capture(&self) -> Result<Box<dyn Capture>, String>;
    /// Only measures how loud it is, for the picture in Settings. Nothing is recorded.
    fn start_meter(&self) -> Result<Box<dyn Capture>, String>;
    /// Waits until Ctrl, Alt and Shift are let go. False if that takes too long.
    fn wait_for_keys(&self) -> bool;
    /// While new talk keys are chosen, the old ones do nothing.
    fn pause_keys(&self, on: bool);
    /// Checks the settings, uses them from now on and writes them down.
    fn apply_settings(&self, cfg: &Config) -> Result<(), String>;
    /// Writes today's numbers down.
    fn save_tally(&self, tally: &Tally);

    fn start_session(&self, request: &SessionRequest) -> Result<SessionInfo, String>;
    fn focus_session(&self, name: &str) -> Result<String, String>;
    fn list_sessions(&self) -> Result<Vec<SessionInfo>, String>;
}
