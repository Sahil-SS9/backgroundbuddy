//! The real backend: the Hermes bridge, the microphone, the operating system and
//! the coding-session launcher.

use crate::audio;
use crate::backend::{Backend, Capture, Landed, Peek, Screen, SessionInfo, SessionRequest};
use crate::bridge::{Bridge, Health, Page, PendingApproval, RunState, VoiceName};
use crate::config::Config;
use crate::flow::Event;
use crate::hands::{self, Cua, Outcome, Plan};
use crate::hotkeys::{self, Keys};
use crate::live::{self, Held};
use crate::local;
use crate::platform;
use crate::prompts;
use crate::room;
use crate::router::{self, Place};
use crate::senses::Known;
use crate::sessions::{self, SessionRecord};
use crate::shortcuts::{Book, Step};
use crate::ui::Tally;
use crate::voice;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct AppBackend {
    bridge: Bridge,
    cfg: Config,
    dir: PathBuf,
    keys: Keys,
    sessions_lock: Mutex<()>,
    cua: Mutex<Option<Cua>>,
}

/// Today's numbers, next to the program.
pub const TALLY_FILE: &str = "today.json";

impl AppBackend {
    pub fn new(bridge: Bridge, cfg: Config, dir: PathBuf, keys: Keys) -> Self {
        Self {
            bridge,
            cfg,
            dir,
            keys,
            sessions_lock: Mutex::new(()),
            cua: Mutex::new(None),
        }
    }

    fn records_file(&self) -> PathBuf {
        self.dir.join("sessions.json")
    }

    fn records(&self) -> Vec<SessionRecord> {
        sessions::load_records(&self.records_file())
    }

    fn make_worktree(&self, repo: &Path, slug: &str) -> Option<PathBuf> {
        let dir = sessions::worktree_dir(&self.dir, slug);
        if dir.exists() {
            return Some(dir);
        }
        let branch = format!("backgroundbuddy/{slug}");
        let fresh = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["worktree", "add", "-b", &branch])
            .arg(&dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if fresh.map(|s| s.success()).unwrap_or(false) {
            return Some(dir);
        }
        let existing = Command::new("git")
            .arg("-C")
            .arg(repo)
            .args(["worktree", "add"])
            .arg(&dir)
            .arg(&branch)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if existing.map(|s| s.success()).unwrap_or(false) && dir.exists() {
            return Some(dir);
        }
        None
    }
}

/// A prepared recording instead of the microphone. It is as loud as it would be when played.
struct FileCapture {
    wav: Vec<u8>,
    playing: Arc<AtomicBool>,
}

impl FileCapture {
    fn start(wav: Vec<u8>) -> Self {
        let playing = Arc::new(AtomicBool::new(true));
        let (still, sound) = (playing.clone(), wav.clone());
        std::thread::spawn(move || {
            let Ok(mut reader) = hound::WavReader::new(std::io::Cursor::new(sound)) else {
                return;
            };
            let step = Duration::from_millis(33);
            let count = reader.spec().sample_rate as usize * 33 / 1000;
            let samples: Vec<f32> = reader
                .samples::<i16>()
                .flatten()
                .map(|s| f32::from(s) / 32768.0)
                .collect();
            // said once, and then the room
            let room = vec![0.001; count.max(1)];
            for chunk in samples
                .chunks(count.max(1))
                .chain(std::iter::repeat(&room[..]))
            {
                if !still.load(Ordering::Relaxed) {
                    break;
                }
                audio::set_loudness(audio::loudness_of(chunk));
                std::thread::sleep(step);
            }
            audio::set_loudness(0.0);
        });
        Self { wav, playing }
    }
}

impl Capture for FileCapture {
    fn stop(self: Box<Self>) -> Result<Vec<u8>, String> {
        self.playing.store(false, Ordering::Relaxed);
        Ok(self.wav)
    }

    fn peek(&self) -> Option<Peek> {
        let wav = self.wav.clone();
        Some(Arc::new(move || Some(wav.clone())))
    }
}

impl Backend for AppBackend {
    fn health(&self) -> Result<Health, String> {
        self.bridge.health()
    }

    fn transcribe(&self, wav: &[u8]) -> Result<String, String> {
        self.bridge.transcribe(wav)
    }

    fn cleanup(&self, transcript: &str) -> Result<String, String> {
        self.bridge
            .chat(prompts::CLEANUP_SYSTEM, transcript, None)
            .map(|text| prompts::tidy_reply(&text))
    }

    fn rewrite(&self, selection: &str, instruction: &str) -> Result<String, String> {
        let prompt = prompts::rewrite_prompt(selection, instruction);
        self.bridge
            .chat(prompts::REWRITE_SYSTEM, &prompt, None)
            .map(|text| prompts::tidy_reply(&text))
    }

    fn ask(&self, question: &str, screen_png: Option<&[u8]>) -> Result<String, String> {
        self.bridge
            .chat(prompts::ASK_SYSTEM, question, screen_png)
            .map(|text| prompts::tidy_reply(&text))
    }

    fn start_run(&self, input: &str) -> Result<String, String> {
        self.bridge.start_run(input)
    }

    fn run_state(&self, run_id: &str) -> Result<RunState, String> {
        self.bridge.run_state(run_id)
    }

    fn answer_approval(
        &self,
        run_id: &str,
        approval: &PendingApproval,
        approve: bool,
    ) -> Result<(), String> {
        self.bridge.answer_approval(run_id, approval, approve)
    }

    fn stop_run(&self, run_id: &str) -> Result<(), String> {
        self.bridge.stop_run(run_id)
    }

    fn active_title(&self) -> String {
        platform::active_window_title()
    }

    fn active_window(&self) -> String {
        platform::active_window()
    }

    fn still_in(&self, window: &str) -> bool {
        platform::still_in(window)
    }

    fn copy_text(&self, text: &str) -> Result<(), String> {
        platform::copy_text(text)
    }

    fn selected_text(&self) -> Result<String, String> {
        if !platform::wait_for_free_keys(Duration::from_secs(5)) {
            return Err("Ctrl, Alt or Shift is still held down".into());
        }
        platform::selected_text()
    }

    fn place(&self) -> Place {
        let mut place = platform::place();
        place.app = crate::ui::app_name(&platform::active_window_title());
        place
    }

    fn front_window(&self) -> Option<[f32; 4]> {
        platform::front_window()
    }

    fn decide(&self, words: &str, place: &Place) -> Result<String, String> {
        self.bridge
            .chat(router::SYSTEM, &router::question(words, place), None)
    }

    fn open_app(&self, name: &str) -> Result<Option<String>, String> {
        platform::open_app(name)
    }

    fn think(&self, system: &str, question: &str) -> Result<String, String> {
        self.bridge.chat(system, question, None)
    }

    fn perform(&self, step: &Step) -> Result<(), String> {
        platform::perform(step)
    }

    fn settle_in(&self, before: &str) {
        platform::settle_in(before);
    }

    fn save_book(&self, book: &Book) -> Result<(), String> {
        book.save(&self.dir)
    }

    fn use_window(&self, request: &str, window: &str, approved: Option<Plan>) -> Outcome {
        let mut cua = self.cua.lock().unwrap();
        let (process, id) = match platform::window_ids(window) {
            Ok(ids) => ids,
            Err(why) => return Outcome::Stuck(why),
        };
        if !cua.as_mut().is_some_and(Cua::is_alive) {
            let program = self.dir.join("cua").join("cua-driver.exe");
            if !program.exists() {
                return Outcome::Stuck(
                    "For that I need Cua, and it is not installed. Run the setup again to add it"
                        .into(),
                );
            }
            let mut command = Command::new(program);
            command.arg("mcp");
            *cua = match Cua::start(command) {
                Ok(started) => Some(started),
                Err(why) => return Outcome::Stuck(why),
            };
            crate::logging::note("Cua started");
        }
        let Some(cua) = cua.as_mut() else {
            return Outcome::Stuck("Cua did not start".into());
        };
        let mut window_ = hands::Window {
            cua,
            process,
            window: id,
        };
        let think = |system: &str, text: &str| self.bridge.chat(system, text, None);
        hands::work(&mut window_, &think, request, window, approved)
    }

    fn take_over(&self, goal: &str, held: Option<Box<Held>>, show: &dyn Fn(&str)) -> live::Outcome {
        #[cfg(windows)]
        {
            let _working = live::Working::on(held.as_ref().map_or(goal, |h| &h.goal));
            let site_of = |name: &str| self.site_of(name);
            let mut body = platform::Real::new(&site_of);
            let think =
                |system: &str, text: &str, png: Option<&[u8]>| self.bridge.chat(system, text, png);
            live::run(&mut body, &think, goal, held, show)
        }
        #[cfg(not(windows))]
        {
            let _ = (goal, held, show);
            live::Outcome::Stuck("I can only do that on Windows so far".into())
        }
    }

    fn let_go(&self) {
        platform::let_go();
    }

    fn working_on(&self) -> Option<String> {
        live::working_on()
    }

    fn hold(&self, on: bool) {
        live::hold(on);
    }

    fn steer(&self, words: &str) {
        live::steer(words);
    }

    fn begin_early(&self, name: &str) {
        if !live::begins(name) {
            return;
        }
        let opened = platform::open_app(name);
        live::has_opened(matches!(opened, Ok(Some(_))));
        match opened {
            Ok(Some(_)) => {
                crate::logging::note("the app was opened while he was still talking");
            }
            Ok(None) => crate::logging::note("no such app, as far as he has said it"),
            Err(why) => crate::logging::note(&format!("it could not begin early: {why}")),
        }
    }

    fn glimpse(&self, wav: &[u8]) -> Option<String> {
        let mut wav = hound::WavReader::new(std::io::Cursor::new(wav)).ok()?;
        if wav.spec().sample_rate != audio::SPEECH_RATE {
            return None;
        }
        let most = audio::SPEECH_RATE as usize * 9;
        let sound = wav.samples::<i16>().flatten().take(most);
        let sound: Vec<f32> = sound.map(|s| f32::from(s) / 32768.0).collect();
        crate::ear::with_words(&self.dir, |w| w.read(&sound)).ok()
    }

    fn listen(&self, cfg: &Config, tx: &Sender<Event>) {
        let manner = room::Manner {
            listen: cfg.dictation.listen,
            name: cfg.dictation.name.clone(),
            stays: Duration::from_secs(cfg.dictation.stays_minutes.clamp(1, 60) * 60),
        };
        let (bridge, tx) = (self.bridge.clone(), Mutex::new(tx.clone()));
        room::listen(
            manner,
            self.dir.clone(),
            move |wav| bridge.transcribe(wav),
            move |told| {
                let _ = tx.lock().unwrap().send(Event::Room(told));
            },
        );
        audio::open_for_the_room();
    }

    fn speak(&self, text: &str, who: &str) {
        let (bridge, voice) = (self.bridge.clone(), who.to_string());
        voice::say(text, who, move |words| bridge.speak(words, &voice));
    }

    fn hush(&self) {
        voice::hush();
    }

    fn voices(&self) -> Vec<VoiceName> {
        self.bridge.voices().unwrap_or_else(|why| {
            crate::logging::note(&format!("the voices could not be listed: {why}"));
            Vec::new()
        })
    }

    fn show_page(&self, page: &Page) -> Result<(), String> {
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if page.name.is_empty() || page.name.len() > 50 || !page.name.chars().all(plain) {
            return Err("the page has an odd name".into());
        }
        let folder = self.dir.join("pages");
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let file = folder.join(format!("{}.html", page.name));
        std::fs::write(&file, &page.html).map_err(|e| e.to_string())?;
        platform::open_site(&file.to_string_lossy())
    }

    fn known(&self) -> Known {
        Known::load(&self.dir)
    }

    fn save_known(&self, known: &Known) -> Result<(), String> {
        known.save(&self.dir)
    }

    fn start_with_windows(&self, on: bool) -> Result<(), String> {
        platform::start_with_windows(on)
    }

    fn site_of(&self, name: &str) -> Option<String> {
        local::known_site(name).or_else(|| {
            let answer = self.bridge.chat(local::SITE_SYSTEM, name, None).ok()?;
            let address = local::site_from(&answer, name)?;
            // the model may be wrong about it
            let host = address.split('/').nth(2)?;
            let there = std::net::ToSocketAddrs::to_socket_addrs(&(host, 443)).is_ok();
            Some(if there {
                address
            } else {
                local::search_for(name)
            })
        })
    }

    fn open_site(&self, address: &str) -> Result<(), String> {
        platform::open_site(address)
    }

    fn wake(&self) {
        let _ = self.bridge.wake();
    }

    fn type_text(&self, text: &str, join: bool) -> Result<Landed, String> {
        if !platform::wait_for_free_keys(Duration::from_secs(3)) {
            return Err("Ctrl, Alt or Shift is still held down".into());
        }
        platform::type_text(text, join)
    }

    fn screenshot(&self) -> Result<Screen, String> {
        platform::screenshot()
    }

    fn start_capture(&self) -> Result<Box<dyn Capture>, String> {
        // Rehearsal and tests: read a prepared WAV instead of the microphone.
        if let Ok(path) = std::env::var("BB_AUDIO_FILE") {
            let wav = std::fs::read(&path).map_err(|e| format!("BB_AUDIO_FILE: {e}"))?;
            // a real microphone takes its time to wake up
            let slow = std::env::var("BB_AUDIO_SLOW")
                .ok()
                .and_then(|ms| ms.parse().ok());
            std::thread::sleep(Duration::from_millis(slow.unwrap_or(0)));
            return Ok(Box::new(FileCapture::start(wav)));
        }
        audio::start_mic()
    }

    fn start_meter(&self) -> Result<Box<dyn Capture>, String> {
        if std::env::var_os("BB_AUDIO_FILE").is_some() {
            return self.start_capture();
        }
        audio::start_meter()
    }

    fn wait_for_keys(&self) -> bool {
        platform::wait_for_free_keys(Duration::from_secs(120))
    }

    fn pause_keys(&self, on: bool) {
        self.keys.pause(on);
    }

    fn apply_settings(&self, cfg: &Config) -> Result<(), String> {
        hotkeys::check(&cfg.hotkeys)?;
        crate::ear::usable(&cfg.dictation.name)?;
        cfg.save(&self.dir)?;
        self.keys.set(&cfg.hotkeys)
    }

    fn save_tally(&self, tally: &Tally) {
        tally.save(&self.dir.join(TALLY_FILE));
    }

    fn start_session(&self, request: &SessionRequest) -> Result<SessionInfo, String> {
        let name = request.name.trim();
        if name.is_empty() {
            return Err("give the session a name".into());
        }
        let slug = sessions::slugify(name);
        if slug.is_empty() {
            return Err("the session name needs a letter or number".into());
        }
        let repo = PathBuf::from(request.path.trim());
        if request.path.trim().is_empty() || !repo.is_dir() {
            return Err(format!("folder not found: {}", request.path));
        }
        let _guard = self.sessions_lock.lock().unwrap();

        let mut work_dir = repo.clone();
        if self.cfg.coding.worktree
            && let Some(dir) = self.make_worktree(&repo, &slug)
        {
            work_dir = dir;
        }
        if self.cfg.coding.agent.is_empty() || self.cfg.coding.agent[0].trim().is_empty() {
            return Err("no coding agent configured (set coding.agent in config.json)".into());
        }
        let title = sessions::title_for(name);
        let message_file = self.dir.join("messages").join(format!("{slug}.txt"));
        let (program, args) = launch_command(
            &self.cfg,
            &work_dir,
            &title,
            &self.cfg.coding.agent,
            &request.first_message,
            &message_file,
        )?;
        let child = Command::new(&program)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("could not open a terminal with {program}: {e}"))?;
        let record = SessionRecord {
            name: name.to_string(),
            title,
            path: work_dir.display().to_string(),
            pid: Some(child.id()),
            started: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        };
        let mut all = self.records();
        all.retain(|r| r.name != record.name);
        all.push(record.clone());
        sessions::save_records(&self.records_file(), &all)?;
        Ok(SessionInfo {
            name: record.name,
            path: record.path,
            status: "started".into(),
            started: record.started.to_string(),
        })
    }

    fn focus_session(&self, name: &str) -> Result<String, String> {
        let needle = name.trim().to_lowercase();
        if needle.is_empty() {
            return Err("say which session".into());
        }
        let records = self.records();
        let found = records
            .iter()
            .find(|r| r.name.to_lowercase() == needle)
            .or_else(|| {
                records
                    .iter()
                    .find(|r| r.name.to_lowercase().contains(&needle))
            });
        match found {
            Some(record) => {
                if platform::focus_window(&record.title) {
                    Ok(record.name.clone())
                } else {
                    Err(format!("no window for the {} session is open", record.name))
                }
            }
            None => Err(format!("no session called \"{name}\"")),
        }
    }

    fn list_sessions(&self) -> Result<Vec<SessionInfo>, String> {
        Ok(self
            .records()
            .into_iter()
            .map(|r| {
                let status = if platform::window_exists(&r.title) {
                    "running"
                } else {
                    "closed"
                };
                SessionInfo {
                    name: r.name,
                    path: r.path,
                    status: status.into(),
                    started: r.started.to_string(),
                }
            })
            .collect())
    }
}

#[cfg_attr(windows, allow(dead_code))] // Linux launcher; tests cover it everywhere
fn in_path(program: &str) -> bool {
    if Path::new(program).is_absolute() {
        return Path::new(program).exists();
    }
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
        .unwrap_or(false)
}

#[cfg(windows)]
fn launch_command(
    _cfg: &Config,
    dir: &Path,
    title: &str,
    agent: &[String],
    message: &str,
    message_file: &Path,
) -> Result<(String, Vec<String>), String> {
    let file = if message.trim().is_empty() {
        None
    } else {
        if let Some(parent) = message_file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(message_file, message)
            .map_err(|e| format!("{}: {e}", message_file.display()))?;
        Some(message_file)
    };
    Ok(sessions::windows_launch_command(dir, title, agent, file))
}

#[cfg(target_os = "linux")]
fn launch_command(
    cfg: &Config,
    dir: &Path,
    title: &str,
    agent: &[String],
    message: &str,
    _message_file: &Path,
) -> Result<(String, Vec<String>), String> {
    let terminal = sessions::pick_linux_terminal(&cfg.coding.terminal, &in_path)
        .unwrap_or_else(|| "foot".to_string());
    Ok(sessions::linux_terminal_command(
        &terminal, dir, title, agent, message,
    ))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn launch_command(
    _cfg: &Config,
    dir: &Path,
    title: &str,
    agent: &[String],
    message: &str,
    _message_file: &Path,
) -> Result<(String, Vec<String>), String> {
    Ok(sessions::linux_terminal_command(
        "xterm", dir, title, agent, message,
    ))
}
