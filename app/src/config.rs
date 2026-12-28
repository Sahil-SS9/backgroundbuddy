//! Settings and pairing, read from JSON files next to the program.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Hotkeys {
    /// The one key for everything: hold it and talk, or tap it and talk.
    pub talk: String,
    /// The others do just one thing each. Empty means that there is no such key.
    /// Hold to dictate: speech becomes cleaned text in the active app.
    pub dictate: String,
    /// Select text, hold and speak an instruction: the selection is rewritten in place.
    pub rewrite: String,
    /// Hold and speak a request: Hermes answers or proposes an action on a card.
    pub command: String,
    /// Hold, mark part of the screen with the mouse, and ask about it.
    pub ask: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            talk: "Ctrl+Win".into(),
            dictate: String::new(),
            rewrite: String::new(),
            command: String::new(),
            ask: String::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Coding {
    /// Program to run in a new coding session, e.g. ["hermes"] or ["claude"].
    pub agent: Vec<String>,
    /// Terminal emulator used on Linux. Empty means try foot, kitty, alacritty, xterm.
    pub terminal: String,
    /// Give each session its own git worktree under `<repo>/.backgroundbuddy/` when possible.
    pub worktree: bool,
}

impl Default for Coding {
    fn default() -> Self {
        Self {
            agent: vec!["hermes".into()],
            terminal: String::new(),
            worktree: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Appearance {
    pub theme: Theme,
    /// Nothing moves by itself.
    pub calm: bool,
}

/// Who tidies up what was dictated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tidy {
    /// Rules in this program: instant, works while no model is running, invents nothing.
    #[default]
    Fast,
    /// The rules first, then Hermes' model, kept only if it did not change the meaning.
    Model,
}

/// How it knows that somebody talks to it. The key works in every one of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Listen {
    /// Only while the key is held, or after it was tapped.
    #[default]
    Key,
    /// Every time that he says its name.
    Phrase,
    /// After its name it listens until nobody has talked to it for a while.
    Always,
}

/// One entry of the person's own word list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Word {
    /// What the listener writes down, e.g. "cloud code".
    pub heard: String,
    /// What should be written, e.g. "Claude Code".
    pub write: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Dictation {
    pub tidy: Tidy,
    pub words: Vec<Word>,
    /// The microphone stays open, so that the first word is never lost. What it hears while nobody
    /// talks to it is thrown away at once. (Sahil, 27 December 2026: yes, always.)
    pub ready: bool,
    pub listen: Listen,
    /// What he calls it.
    pub name: String,
    /// For how many minutes it stays awake in the mode "always".
    pub stays_minutes: u64,
}

impl Default for Dictation {
    fn default() -> Self {
        Self {
            tidy: Tidy::default(),
            words: Vec::new(),
            ready: true,
            listen: Listen::default(),
            name: "Hey Buddy".into(),
            stays_minutes: 5,
        }
    }
}

/// How it talks back.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Voice {
    pub on: bool,
    /// The name that the speech service has for it.
    pub who: String,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            on: true,
            who: "bf_emma".into(),
        }
    }
}

/// The brain that thinks, when it is not Hermes reached through a bridge. Any server that speaks
/// the OpenAI chat-completions API: OpenAI itself, OpenRouter, Ollama, llama.cpp and others.
/// Empty `kind`: use pairing.json and the Hermes bridge.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Brain {
    /// "openai" for an OpenAI-compatible server. Empty: Hermes through the bridge.
    pub kind: String,
    /// Base address, for example https://api.openai.com/v1 or http://127.0.0.1:11434/v1.
    pub url: String,
    /// API key. Empty for a local server that needs none.
    pub key: String,
    /// The model that answers and decides, for example gpt-4o-mini or qwen3.5:4b.
    pub model: String,
    /// Speech-to-text model for `/audio/transcriptions`. Empty: speech is not understood.
    pub stt_model: String,
    /// Speech-to-text server, if it is not the same as `url`.
    pub stt_url: String,
    /// Speech-to-text key, if it is not the same as `key`.
    pub stt_key: String,
}

impl Brain {
    /// Is a direct model set up?
    pub fn direct(&self) -> bool {
        self.kind.eq_ignore_ascii_case("openai")
            && !self.url.trim().is_empty()
            && !self.model.trim().is_empty()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub hotkeys: Hotkeys,
    pub dictation: Dictation,
    pub appearance: Appearance,
    pub voice: Voice,
    pub coding: Coding,
    /// Another brain than Hermes through the bridge. Empty by default.
    pub brain: Brain,
    /// How long Hermes is given to answer a question, in seconds.
    pub answer_timeout_seconds: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkeys: Hotkeys::default(),
            dictation: Dictation::default(),
            appearance: Appearance::default(),
            voice: Voice::default(),
            coding: Coding::default(),
            brain: Brain::default(),
            answer_timeout_seconds: 120,
        }
    }
}

impl Config {
    pub fn from_text(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|e| format!("config.json: {e}"))
    }

    /// Settings from before there was one key for everything: its four keys are given up, so
    /// that nobody has to remember them. They can be set again in Settings.
    fn one_key(text: &str) -> Option<String> {
        let mut all: serde_json::Value = serde_json::from_str(text).ok()?;
        let keys = all.get_mut("hotkeys")?.as_object_mut()?;
        if keys.contains_key("talk") {
            return None;
        }
        keys.clear();
        Some(all.to_string())
    }

    pub fn load(dir: &Path) -> Self {
        match std::fs::read_to_string(dir.join("config.json")) {
            Ok(text) => {
                Self::from_text(&Self::one_key(&text).unwrap_or(text)).unwrap_or_else(|e| {
                    eprintln!("{e}; using defaults");
                    Self::default()
                })
            }
            Err(_) => Self::default(),
        }
    }

    /// Writes config.json. A file that could not be read is somebody's work with a typing
    /// mistake in it, so it is kept next to the new one.
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let file = dir.join("config.json");
        let say = |e: std::io::Error| format!("The settings could not be saved: {e}");
        if let Ok(old) = std::fs::read_to_string(&file)
            && Self::from_text(&old).is_err()
        {
            std::fs::write(dir.join("config.unreadable.json"), old).map_err(say)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let draft = dir.join("config.json.new");
        std::fs::write(&draft, text).map_err(say)?;
        std::fs::rename(&draft, &file).map_err(say)
    }
}

/// One change made in Settings.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    Theme(Theme),
    Calm(bool),
    Ready(bool),
    Listen(Listen),
    Name(String),
    Voice(bool),
    Who(String),
    Tidy(Tidy),
    Words(Vec<Word>),
    Key {
        mode: crate::flow::Action,
        keys: String,
    },
}

impl Config {
    pub fn with(&self, change: Change) -> Self {
        use crate::flow::Action;
        let mut new = self.clone();
        match change {
            Change::Theme(theme) => new.appearance.theme = theme,
            Change::Calm(calm) => new.appearance.calm = calm,
            Change::Ready(ready) => new.dictation.ready = ready,
            Change::Listen(listen) => new.dictation.listen = listen,
            Change::Name(name) => {
                new.dictation.name = name.split_whitespace().collect::<Vec<_>>().join(" ");
            }
            Change::Voice(on) => new.voice.on = on,
            Change::Who(who) => new.voice.who = who,
            Change::Tidy(tidy) => new.dictation.tidy = tidy,
            Change::Words(words) => new.dictation.words = words,
            Change::Key { mode, keys } => {
                let slot = match mode {
                    Action::Talk => &mut new.hotkeys.talk,
                    Action::Dictate => &mut new.hotkeys.dictate,
                    Action::Rewrite => &mut new.hotkeys.rewrite,
                    Action::Command => &mut new.hotkeys.command,
                    Action::Ask => &mut new.hotkeys.ask,
                };
                *slot = keys.split_whitespace().collect::<Vec<_>>().join("+");
            }
        }
        new
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Pairing {
    pub url: String,
    pub token: String,
}

impl Pairing {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let path = dir.join("pairing.json");
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let pairing: Pairing =
            serde_json::from_str(&text).map_err(|e| format!("pairing.json: {e}"))?;
        if pairing.url.trim().is_empty() || pairing.token.trim().is_empty() {
            return Err("pairing.json needs both url and token".into());
        }
        Ok(pairing)
    }
}

/// The folder holding pairing.json, config.json and the session list.
pub fn data_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_complete() {
        let cfg = Config::default();
        assert_eq!(cfg.hotkeys.talk, "Ctrl+Win");
        assert_eq!(cfg.coding.agent, vec!["hermes".to_string()]);
        assert!(cfg.answer_timeout_seconds >= 30);
    }

    #[test]
    fn partial_config_keeps_defaults() {
        let cfg = Config::from_text(r#"{"hotkeys": {"dictate": "F6"}}"#).unwrap();
        assert_eq!(cfg.hotkeys.dictate, "F6");
        assert_eq!(cfg.hotkeys.talk, "Ctrl+Win");
    }

    #[test]
    fn dictation_is_fast_unless_asked_otherwise() {
        assert_eq!(Config::default().dictation.tidy, Tidy::Fast);
        let cfg = Config::from_text(
            r#"{"dictation": {"tidy": "model", "words": [{"heard": "ken say", "write": "Kensei"}]}}"#,
        )
        .unwrap();
        assert_eq!(cfg.dictation.tidy, Tidy::Model);
        assert_eq!(cfg.dictation.words[0].write, "Kensei");
        assert!(Config::from_text(r#"{"dictation": {"tidy": "magic"}}"#).is_err());
    }

    #[test]
    fn unknown_keys_are_rejected_not_ignored_silently() {
        assert!(Config::from_text(r#"{"hotkey": {"dictate": "F6"}}"#).is_err());
    }

    #[test]
    fn a_change_is_kept_and_a_broken_file_is_not_lost() {
        let dir = std::env::temp_dir().join(format!("bb-config-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.json"), "{ my own notes, oops").unwrap();
        let change: Change =
            serde_json::from_str(r#"{"key": {"mode": "act", "keys": "Ctrl Alt G"}}"#).unwrap();
        let cfg = Config::load(&dir)
            .with(change)
            .with(Change::Theme(Theme::Light));
        cfg.save(&dir).unwrap();
        let again = Config::load(&dir);
        assert_eq!(again.hotkeys.command, "Ctrl+Alt+G");
        assert_eq!(again.hotkeys.talk, "Ctrl+Win");
        assert_eq!(again.appearance.theme, Theme::Light);
        let kept = std::fs::read_to_string(dir.join("config.unreadable.json")).unwrap();
        assert!(kept.contains("my own notes"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn four_old_keys_become_one_and_chosen_ones_stay() {
        let dir = std::env::temp_dir().join(format!("bb-one-key-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("config.json");
        let old = r#"{"hotkeys": {"dictate": "Ctrl+Alt+D", "ask": "Ctrl+Alt+S"}, "appearance": {"calm": true}}"#;
        std::fs::write(&file, old).unwrap();
        let cfg = Config::load(&dir);
        assert_eq!(
            (cfg.hotkeys.talk.as_str(), cfg.hotkeys.dictate.as_str()),
            ("Ctrl+Win", "")
        );
        assert!(cfg.appearance.calm, "everything else stays");
        assert!(cfg.dictation.ready, "new, and on by itself");
        assert!(!cfg.with(Change::Ready(false)).dictation.ready);
        let new = r#"{"hotkeys": {"talk": "F9", "dictate": "Ctrl+Alt+D"}}"#;
        std::fs::write(&file, new).unwrap();
        assert_eq!(Config::load(&dir).hotkeys.dictate, "Ctrl+Alt+D");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pairing_needs_url_and_token() {
        let dir = std::env::temp_dir().join(format!("bb-pair-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("pairing.json"),
            r#"{"url":"http://127.0.0.1:8765","token":"abc"}"#,
        )
        .unwrap();
        let p = Pairing::load(&dir).unwrap();
        assert_eq!(p.token, "abc");
        std::fs::write(
            dir.join("pairing.json"),
            r#"{"url":"http://127.0.0.1:8765","token":""}"#,
        )
        .unwrap();
        assert!(Pairing::load(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
