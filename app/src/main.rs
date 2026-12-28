//! BackgroundBuddy: a push-to-talk desktop assistant for Hermes Agent.
//!
//! Run it with a pairing.json (from the Hermes plugin's backgroundbuddy_pair tool) in the
//! same folder as the program. Optional config.json sets the hotkeys and the coding agent.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod app_backend;
mod audio;
mod backend;
mod bridge;
mod check;
mod config;
mod ear;
mod flow;
mod hands;
mod hotkeys;
mod live;
mod local;
mod logging;
mod notices;
mod platform;
mod prompts;
mod room;
mod router;
mod senses;
mod sessions;
mod shell;
mod shortcuts;
mod tidy;
mod ui;
mod voice;

use crate::app_backend::{AppBackend, TALLY_FILE};
use crate::bridge::Bridge;
use crate::config::{Config, Pairing};
use crate::flow::{Controller, Event};
use crate::hotkeys::Keys;
use crate::shortcuts::Book;
use crate::ui::{Shared, Tally};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;

fn main() {
    #[cfg(target_os = "linux")]
    prepare_linux();
    // `backgroundbuddy --self-check` writes what is missing and exits; no window is shown.
    if std::env::args()
        .skip(1)
        .any(|a| a == "--self-check" || a == "--check")
    {
        let dir = config::data_dir();
        std::process::exit(check::run(&dir));
    }
    #[cfg(windows)]
    if !platform::first_one() {
        return; // the one that is running comes to the front instead
    }
    let dir = config::data_dir();
    logging::init(dir.join("backgroundbuddy.log"));
    logging::note(&format!(
        "backgroundbuddy {} starting",
        env!("CARGO_PKG_VERSION")
    ));
    logging::note(&format!("dir: {}", dir.display()));
    let cfg = Config::load(&dir);
    logging::note(&format!(
        "hotkeys: talk={} dictate={} rewrite={} command={} ask={}",
        cfg.hotkeys.talk,
        cfg.hotkeys.dictate,
        cfg.hotkeys.rewrite,
        cfg.hotkeys.command,
        cfg.hotkeys.ask
    ));
    thread::spawn(|| {
        logging::note(&format!(
            "notifications of other apps: {}",
            platform::notifications_allowed()
        ));
    });
    let bridge = if cfg.brain.direct() {
        logging::note(&format!(
            "brain: OpenAI-compatible model {} at {}",
            cfg.brain.model, cfg.brain.url
        ));
        Bridge::direct(&cfg.brain)
    } else {
        let pairing = match Pairing::load(&dir) {
            Ok(pairing) => pairing,
            Err(e) => {
                let note = format!(
                    "{e}\n\nA brain is needed: pick one.\n\
                     1. Hermes: put a pairing.json next to the program, for example\n\
                        {{\"url\": \"http://127.0.0.1:8765\", \"token\": \"...\"}}\n\
                        Ask Hermes for one with the backgroundbuddy_pair tool.\n\
                     2. Any OpenAI-compatible model with a key: set \"brain\" in config.json, for example\n\
                        {{\"brain\": {{\"kind\": \"openai\", \"url\": \"https://api.openai.com/v1\", \"key\": \"...\", \"model\": \"gpt-4o-mini\", \"stt_model\": \"whisper-1\"}}}}\n\
                     Run `backgroundbuddy --self-check` for a report.\n"
                );
                let _ = std::fs::write(dir.join("error.log"), &note);
                eprintln!("{note}");
                platform::tell_and_wait(&note);
                std::process::exit(2);
            }
        };
        logging::note(&format!("pairing url: {}", pairing.url));
        Bridge::new(&pairing.url, &pairing.token)
    };
    let shared = Shared::default();
    let (tx, rx) = mpsc::channel::<Event>();

    let keys = Keys::default();
    let used = keys.set(&cfg.hotkeys);
    #[cfg(feature = "rehearse")]
    let heard = keys_from_pipe(tx.clone());
    #[cfg(not(feature = "rehearse"))]
    let heard = keys.listen(tx.clone());
    let notice = [used, heard]
        .into_iter()
        .filter_map(Result::err)
        .collect::<Vec<_>>()
        .join("; ");
    shared.edit(|m| {
        m.settings = cfg.clone();
        m.tally = Tally::load(&dir.join(TALLY_FILE));
        m.book = Book::load(&dir);
        m.with_windows = platform::starts_with_windows();
        if !notice.is_empty() {
            logging::note(&format!("talk keys: {notice}"));
            m.notice = format!("A talk key cannot be used: {notice}");
        }
    });

    let backend = Arc::new(AppBackend::new(bridge, cfg, dir.clone(), keys));
    {
        let (shared, tx) = (shared.clone(), tx.clone());
        thread::spawn(move || {
            let mut controller = Controller::new(backend, shared.clone(), tx);
            controller.startup();
            while let Ok(event) = rx.recv() {
                controller.handle(event);
                if shared.read().quit {
                    break;
                }
            }
        });
    }
    watch_messages(shared.clone(), tx.clone());
    shell::run(shared, tx, web_data(dir));
}

/// Looks every second and a half at what Windows shows, as long as he wants that. Windows tells
/// only installed packages by itself when something new comes.
fn watch_messages(shared: Shared, tx: mpsc::Sender<Event>) {
    thread::spawn(move || {
        let (mut last, mut told) = (Vec::new(), false);
        loop {
            thread::sleep(std::time::Duration::from_millis(1500));
            if !shared.read().book.listens(shortcuts::Sense::Messages) {
                (last, told) = (Vec::new(), false);
                continue;
            }
            match notifications() {
                Ok(now) if now != last || !told => {
                    if !told {
                        logging::note(&format!("messages: {} are there already", now.len()));
                    }
                    (last, told) = (now.clone(), true);
                    if tx.send(Event::Notices(now)).is_err() {
                        return;
                    }
                }
                Ok(_) => {}
                Err(why) if !told => {
                    told = true;
                    logging::note(&format!("messages: {why}"));
                    let _ = tx.send(Event::NoNotices(why));
                }
                Err(_) => {}
            }
        }
    });
}

fn notifications() -> Result<Vec<notices::Notice>, String> {
    // Rehearsal: lines of number|app|title|text from a file.
    if let Ok(file) = std::env::var("BB_NOTICES") {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let one = |line: &str| {
            let mut parts = line.split('|').map(str::to_string);
            Some(notices::Notice {
                id: parts.next()?.parse().ok()?,
                app: parts.next()?,
                title: parts.next()?,
                body: parts.next()?,
                when: ui::now(),
            })
        };
        return Ok(text.lines().filter_map(one).collect());
    }
    platform::notices()
}

/// Lines such as "dictate down" and "dictate up" from the pipe in BB_KEYS.
#[cfg(feature = "rehearse")]
fn keys_from_pipe(tx: mpsc::Sender<Event>) -> Result<(), String> {
    use std::io::BufRead;
    let pipe = std::env::var("BB_KEYS").map_err(|_| "BB_KEYS is not set".to_string())?;
    thread::spawn(move || {
        loop {
            let Ok(file) = std::fs::File::open(&pipe) else {
                return;
            };
            for line in std::io::BufReader::new(file).lines().map_while(Result::ok) {
                let (name, way) = line.split_once(' ').unwrap_or((&line, ""));
                let event = match serde_json::from_value(name.into()) {
                    Ok(action) => Event::Key {
                        action,
                        down: way == "down",
                    },
                    Err(_) => Event::Cancel,
                };
                if tx.send(event).is_err() {
                    return;
                }
            }
        }
    });
    Ok(())
}

/// Where the web view keeps its own files. Not next to the program: that folder may be synced
/// by OneDrive, and these are hundreds of small files that change all the time.
fn web_data(dir: PathBuf) -> PathBuf {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
    };
    base.unwrap_or(dir).join("BackgroundBuddy").join("web")
}

/// Before anything else runs, because the environment may only be changed then.
#[cfg(target_os = "linux")]
fn prepare_linux() {
    let unset = |name: &str| std::env::var_os(name).is_none();
    // SAFETY: no other thread has been started yet.
    unsafe {
        // Wayland lets no ordinary window choose its place or stay on top; XWayland does.
        if unset("GDK_BACKEND") {
            std::env::set_var("GDK_BACKEND", "x11");
        }
        // WebKit shows an empty page with NVIDIA's driver otherwise.
        if unset("WEBKIT_DISABLE_DMABUF_RENDERER")
            && std::path::Path::new("/proc/driver/nvidia").exists()
        {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
    }
}
