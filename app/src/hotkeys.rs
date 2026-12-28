//! The key to talk, and the ones for a single purpose if somebody wants them. They can be
//! changed while the program runs.

use crate::config;
use crate::flow::{Action, Event};
use crate::{logging, platform};
use handy_keys::{Hotkey, Key, KeyEvent, Modifiers};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

type List = Vec<(Action, Hotkey)>;

/// It listens although no key is held, so Escape has to be watched for as well.
pub static LISTENING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Default)]
pub struct Keys {
    list: Arc<Mutex<List>>,
    /// The same keys once more, for the listener: these do not reach the app in front.
    kept: handy_keys::BlockingHotkeys,
    paused: Arc<AtomicBool>,
    /// The talk key that is down right now.
    down: Arc<Mutex<Option<Key>>>,
}

fn named(cfg: &config::Hotkeys) -> impl Iterator<Item = (Action, &str)> {
    [
        (Action::Talk, cfg.talk.as_str()),
        (Action::Dictate, cfg.dictate.as_str()),
        (Action::Rewrite, cfg.rewrite.as_str()),
        (Action::Command, cfg.command.as_str()),
        (Action::Ask, cfg.ask.as_str()),
    ]
    .into_iter()
    .filter(|(_, name)| !name.is_empty())
}

/// Would holding this key get in the way of writing? Function keys are free, everything else
/// needs Ctrl, Alt or the Windows key with it.
fn needed_for_typing(hotkey: &Hotkey) -> bool {
    let Some(key) = hotkey.key else {
        // Ctrl+Win and the like: two of them together write nothing. One alone is in use all
        // the time, except for those on the right.
        let sides = [
            Modifiers::CTRL_RIGHT,
            Modifiers::OPT_RIGHT,
            Modifiers::CMD_RIGHT,
        ];
        let groups = [
            Modifiers::CTRL,
            Modifiers::OPT,
            Modifiers::SHIFT,
            Modifiers::CMD,
        ];
        let used = groups.iter().filter(|g| hotkey.modifiers.intersects(**g));
        return used.count() < 2 && !sides.contains(&hotkey.modifiers);
    };
    let name = key.to_string().to_uppercase();
    let function = name
        .strip_prefix('F')
        .is_some_and(|n| n.parse::<u8>().is_ok());
    let held = Modifiers::CTRL | Modifiers::OPT | Modifiers::CMD;
    !function && !hotkey.modifiers.intersects(held)
}

/// All four keys, or a sentence that says what is wrong with them.
pub fn check(cfg: &config::Hotkeys) -> Result<(), String> {
    if cfg.talk.is_empty() {
        return Err("There has to be a key to talk.".into());
    }
    let mut seen: Vec<(Hotkey, &str)> = Vec::new();
    for (_, name) in named(cfg) {
        let hotkey: Hotkey = name
            .parse()
            .map_err(|_| format!("{name} cannot be used as a talk key."))?;
        if needed_for_typing(&hotkey) {
            return Err(format!(
                "{name} is needed for typing. Hold Ctrl or Alt with it."
            ));
        }
        if seen.iter().any(|(h, _)| *h == hotkey) {
            return Err(format!("{name} is already used for something else."));
        }
        seen.push((hotkey, name));
    }
    Ok(())
}

impl Keys {
    /// Uses these keys from now on. Names that make no sense are left out and reported.
    pub fn set(&self, cfg: &config::Hotkeys) -> Result<(), String> {
        let (mut list, mut bad): (List, Vec<String>) = (Vec::new(), Vec::new());
        for (action, name) in named(cfg) {
            match name.parse::<Hotkey>() {
                Ok(hotkey) => list.push((action, hotkey)),
                Err(e) => bad.push(format!("{name}: {e}")),
            }
        }
        *self.list.lock().unwrap() = list;
        self.keep();
        if bad.is_empty() {
            Ok(())
        } else {
            Err(bad.join("; "))
        }
    }

    /// While new keys are being chosen, the old ones go to the page like any other key.
    pub fn pause(&self, on: bool) {
        self.paused.store(on, Ordering::Relaxed);
        self.keep();
    }

    fn keep(&self) {
        let paused = self.paused.load(Ordering::Relaxed);
        let down = *self.down.lock().unwrap();
        let list = self.list.lock().unwrap();
        let mut kept: HashSet<Hotkey> = list
            .iter()
            .map(|(_, h)| *h)
            // Ctrl+Win alone is left to Windows, or Ctrl+Win+D would be gone with it
            .filter(|h| !paused && h.key.is_some())
            .collect();
        // A key that is held repeats. Ctrl and Alt may be let go before it, or be lifted for a
        // moment by a program: then it would type its letter over and over, for example into
        // the text that somebody has selected.
        if let Some(key) = down {
            let all = [
                Modifiers::CTRL,
                Modifiers::OPT,
                Modifiers::SHIFT,
                Modifiers::CMD,
            ];
            for some in 0..16u8 {
                let modifiers = (0..4)
                    .filter(|i| some & (1 << i) != 0)
                    .fold(Modifiers::empty(), |m, i| m | all[i]);
                kept.insert(Hotkey {
                    modifiers,
                    key: Some(key),
                });
            }
        }
        *self.kept.lock().unwrap() = kept;
    }

    /// The talk key that is held from now on, or none.
    fn hold(&self, key: Option<Key>) {
        *self.down.lock().unwrap() = key;
        self.keep();
    }

    fn pressed(&self, event: &KeyEvent) -> Option<(Action, Hotkey)> {
        let nothing = event.key.is_none() && event.changed_modifier.is_none();
        if self.paused.load(Ordering::Relaxed) || !event.is_key_down || nothing {
            return None;
        }
        let list = self.list.lock().unwrap();
        list.iter()
            .find(|(_, h)| h.key == event.key && h.modifiers.matches(event.modifiers))
            .copied()
    }

    /// Listens from now on, in the background.
    pub fn listen(&self, tx: mpsc::Sender<Event>) -> Result<(), String> {
        let listener = match handy_keys::KeyboardListener::new_with_blocking(self.kept.clone()) {
            Ok(listener) => listener,
            Err(e) => {
                logging::note(&format!(
                    "listener with blocking failed ({e}); trying plain"
                ));
                handy_keys::KeyboardListener::new().map_err(|plain| format!("{e}; {plain}"))?
            }
        };
        logging::note("keyboard listener started");
        let keys = self.clone();
        thread::spawn(move || {
            let mut held: Option<Held> = None;
            loop {
                let event = match listener.recv_timeout(Duration::from_millis(200)) {
                    Ok(event) => event,
                    Err(handy_keys::Error::Timeout) => continue,
                    Err(_) => return logging::note("keyboard listener stopped"),
                };
                platform::touched(Instant::now());
                platform::MODIFIERS_SEEN.store(!event.modifiers.is_empty(), Ordering::Relaxed);
                if let Some(line) = worth_noting(&event) {
                    logging::note(&line);
                }
                let before = held;
                let news = follow(&keys, &mut held, &event, Instant::now());
                if held != before {
                    keys.hold(held.and_then(|h| h.hotkey.key));
                    if held.is_some_and(|h| h.hotkey.key.is_none()) {
                        platform::keep_the_start_menu_shut();
                    }
                }
                if let Some(news) = news
                    && tx.send(news).is_err()
                {
                    return;
                }
            }
        });
        Ok(())
    }
}

/// Let go again this soon, a key was tapped. It is measured here, where no slow microphone and no
/// slow screen can make a tap look like something else.
const TAP: Duration = Duration::from_millis(500);

/// A talk key that is down, and since when.
#[derive(Clone, Copy, PartialEq)]
struct Held {
    action: Action,
    hotkey: Hotkey,
    since: Instant,
}

/// What a key means, given which talk key is down. Escape while talking takes it back.
fn follow(keys: &Keys, held: &mut Option<Held>, event: &KeyEvent, now: Instant) -> Option<Event> {
    let Some(Held {
        action,
        hotkey,
        since,
    }) = *held
    else {
        let escape = event.is_key_down && event.key == Some(Key::Escape);
        if escape && LISTENING.load(Ordering::Relaxed) {
            return Some(Event::Cancel);
        }
        let (action, hotkey) = keys.pressed(event)?;
        *held = Some(Held {
            action,
            hotkey,
            since: now,
        });
        logging::note(&format!("MATCH {action:?}"));
        return Some(Event::Key { action, down: true });
    };
    let whole = hotkey.modifiers.matches(event.modifiers);
    // with a letter, or a third of its kind, it was one of Windows' own shortcuts all along
    let shortcut = hotkey.key.is_none()
        && event.is_key_down
        && event.key != Some(Key::Escape)
        && (event.key.is_some() || !whole);
    if shortcut {
        *held = None;
        logging::note("it was a shortcut");
        return Some(Event::Cancel);
    }
    let tapped = now.duration_since(since) < TAP;
    let let_go = !event.is_key_down
        && match hotkey.key {
            Some(_) => event.key == hotkey.key,
            // Of two keys, one often comes up while the other is still held. A tap is over with
            // the first, but somebody who has been talking goes on until both are up.
            None if tapped => event.key.is_none() && !whole,
            None => !event.modifiers.intersects(hotkey.modifiers),
        };
    if let_go {
        *held = None;
        let ms = now.duration_since(since).as_millis();
        let way = if tapped { "TAP" } else { "RELEASE" };
        logging::note(&format!("{way} {action:?} after {ms} ms"));
        return Some(if tapped {
            Event::Tap(action)
        } else {
            Event::Key {
                action,
                down: false,
            }
        });
    }
    (event.is_key_down && event.key == Some(Key::Escape)).then_some(Event::Cancel)
}

/// What the log may say about a key: only Ctrl, Alt or Win going down or up. That is enough
/// to see why a talk key did not work, and never tells what somebody typed.
fn worth_noting(event: &KeyEvent) -> Option<String> {
    let changed = event.changed_modifier?;
    if event.key.is_some() || changed.intersects(Modifiers::SHIFT) {
        return None;
    }
    let way = if event.is_key_down { "+" } else { "-" };
    Some(format!("modifiers: {}{way}", event.modifiers))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(key: Option<Key>, modifiers: Modifiers, down: bool) -> KeyEvent {
        KeyEvent {
            modifiers,
            key,
            is_key_down: down,
            changed_modifier: None,
        }
    }

    fn cfg(dictate: &str) -> config::Hotkeys {
        config::Hotkeys {
            dictate: dictate.into(),
            rewrite: "F10".into(),
            command: "F8".into(),
            ask: "F7".into(),
            ..Default::default()
        }
    }

    const BOTH: Modifiers = Modifiers::CTRL_LEFT.union(Modifiers::OPT_LEFT);

    #[test]
    fn the_log_never_tells_what_was_typed() {
        // A, S, D and R are talk keys together with Ctrl+Alt, and letters of most passwords
        for key in [Key::A, Key::S, Key::D, Key::R, Key::Num1] {
            for modifiers in [Modifiers::empty(), Modifiers::SHIFT_LEFT, BOTH] {
                assert_eq!(worth_noting(&event(Some(key), modifiers, true)), None);
            }
        }
        let held = |modifier| KeyEvent {
            changed_modifier: Some(modifier),
            ..event(None, modifier, true)
        };
        assert_eq!(worth_noting(&held(Modifiers::SHIFT_LEFT)), None);
        let ctrl = worth_noting(&held(Modifiers::CTRL_LEFT)).unwrap();
        assert!(ctrl.starts_with("modifiers: Ctrl"), "{ctrl}");
    }

    #[test]
    fn keys_that_are_needed_for_typing_are_refused() {
        for bad in ["D", "Shift+D", "Space", "5", "Ctrl", "Win", "Nonsense"] {
            assert!(check(&cfg(bad)).is_err(), "{bad}");
        }
        for good in [
            "F9",
            "Shift+F9",
            "Ctrl+Alt+D",
            "Ctrl+Space",
            "Ctrl+Alt",
            "CtrlRight",
        ] {
            assert_eq!(check(&cfg(good)), Ok(()), "{good}");
        }
        assert!(check(&cfg("F10")).unwrap_err().contains("already used"));
    }

    #[test]
    fn a_new_key_works_at_once_and_the_old_one_no_longer() {
        let keys = Keys::default();
        keys.set(&cfg("Ctrl+Alt+D")).unwrap();
        let d = event(Some(Key::D), BOTH, true);
        let g = event(Some(Key::G), BOTH, true);
        assert_eq!(keys.pressed(&d).map(|p| p.0), Some(Action::Dictate));
        keys.set(&cfg("Ctrl+Alt+G")).unwrap();
        assert_eq!(keys.pressed(&d), None);
        assert_eq!(keys.pressed(&g).map(|p| p.0), Some(Action::Dictate));
        keys.pause(true);
        assert_eq!(keys.pressed(&g), None);
        assert!(keys.kept.lock().unwrap().is_empty());
        keys.pause(false);
        assert_eq!(keys.kept.lock().unwrap().len(), 4);
    }

    #[test]
    fn a_held_key_types_nothing_when_ctrl_and_alt_are_gone() {
        let keys = Keys::default();
        keys.set(&cfg("Ctrl+Alt+D")).unwrap();
        // this is how the listener decides whether an app may see a key
        let stopped = |key, modifiers: Modifiers| {
            let kept = keys.kept.lock().unwrap();
            kept.iter()
                .any(|h| h.modifiers.matches(modifiers) && h.key == Some(key))
        };
        assert!(
            !stopped(Key::D, Modifiers::empty()),
            "D is an ordinary letter"
        );
        keys.hold(Some(Key::D));
        for modifiers in [
            Modifiers::empty(),
            Modifiers::CTRL_LEFT,
            Modifiers::OPT_RIGHT,
            Modifiers::SHIFT_LEFT,
            BOTH,
        ] {
            assert!(stopped(Key::D, modifiers), "{modifiers}");
        }
        assert!(!stopped(Key::E, Modifiers::empty()), "only the held one");
        keys.hold(None);
        assert!(
            !stopped(Key::D, Modifiers::empty()),
            "and only while it is held"
        );
    }

    #[test]
    fn two_neighbours_are_the_key_to_talk_and_shortcuts_still_work() {
        let keys = Keys::default();
        keys.set(&config::Hotkeys::default()).unwrap();
        assert!(
            keys.kept.lock().unwrap().is_empty(),
            "nothing is kept from Windows"
        );
        let win = Modifiers::CTRL_LEFT | Modifiers::CMD_LEFT;
        let turn = |modifiers, changed, down| KeyEvent {
            changed_modifier: Some(changed),
            ..event(None, modifiers, down)
        };
        let ctrl = turn(Modifiers::CTRL_LEFT, Modifiers::CTRL_LEFT, true);
        let both = turn(win, Modifiers::CMD_LEFT, true);
        let up = turn(Modifiers::CTRL_LEFT, Modifiers::CMD_LEFT, false);
        let mut held = None;
        assert!(
            follow(&keys, &mut held, &ctrl, Instant::now()).is_none(),
            "Ctrl alone is not enough"
        );
        assert!(matches!(
            follow(&keys, &mut held, &both, Instant::now()),
            Some(Event::Key {
                action: Action::Talk,
                down: true
            })
        ));
        assert!(matches!(
            follow(&keys, &mut held, &up, Instant::now()),
            Some(Event::Tap(Action::Talk))
        ));
        // Ctrl+Win+D is a new desktop, and nothing to talk about
        follow(&keys, &mut held, &both, Instant::now());
        let letter = event(Some(Key::D), win, true);
        assert!(matches!(
            follow(&keys, &mut held, &letter, Instant::now()),
            Some(Event::Cancel)
        ));
        assert!(held.is_none());
        assert!(follow(&keys, &mut held, &letter, Instant::now()).is_none());
        // and so is Ctrl+Win+Shift+B
        follow(&keys, &mut held, &both, Instant::now());
        let third = turn(win | Modifiers::SHIFT_LEFT, Modifiers::SHIFT_LEFT, true);
        assert!(matches!(
            follow(&keys, &mut held, &third, Instant::now()),
            Some(Event::Cancel)
        ));
    }

    /// From the owner's log: he holds Ctrl, taps Win, and talks while Ctrl is still down.
    #[test]
    fn a_tap_is_a_tap_and_a_hold_lasts_until_both_keys_are_up() {
        let keys = Keys::default();
        keys.set(&config::Hotkeys::default()).unwrap();
        let start = Instant::now();
        let (ctrl, win) = (Modifiers::CTRL_LEFT, Modifiers::CMD_LEFT);
        let turn = |modifiers, changed, down| KeyEvent {
            changed_modifier: Some(changed),
            ..event(None, modifiers, down)
        };
        let mut held = None;
        let mut at =
            |ms, e: &KeyEvent| follow(&keys, &mut held, e, start + Duration::from_millis(ms));
        let none = Modifiers::empty();
        for (first, second) in [(ctrl, win), (win, ctrl)] {
            assert!(at(0, &turn(first, first, true)).is_none());
            let down = at(100, &turn(ctrl | win, second, true));
            assert!(matches!(down, Some(Event::Key { down: true, .. })));
            let tap = at(280, &turn(first, second, false));
            assert!(matches!(tap, Some(Event::Tap(Action::Talk))));
            assert!(at(3000, &turn(none, first, false)).is_none(), "it was over");

            at(5000, &turn(first, first, true));
            at(5100, &turn(ctrl | win, second, true));
            assert!(
                at(8000, &turn(first, second, false)).is_none(),
                "one is held"
            );
            let up = at(8900, &turn(none, first, false));
            assert!(matches!(up, Some(Event::Key { down: false, .. })));
        }
    }

    #[test]
    fn holding_repeats_nothing_and_escape_takes_it_back() {
        let keys = Keys::default();
        keys.set(&cfg("Ctrl+Alt+D")).unwrap();
        let mut held = None;
        let down = event(Some(Key::D), BOTH, true);
        let start = Instant::now();
        let mut clock = 0;
        let mut step = |held: &mut _, e: &KeyEvent| {
            clock += 300;
            follow(&keys, held, e, start + Duration::from_millis(clock))
        };
        assert!(matches!(
            step(&mut held, &down),
            Some(Event::Key { down: true, .. })
        ));
        assert!(
            step(&mut held, &down).is_none(),
            "the key repeats by itself"
        );
        let escape = event(Some(Key::Escape), BOTH, true);
        assert!(matches!(step(&mut held, &escape), Some(Event::Cancel)));
        // Ctrl and Alt may be let go before D
        let up = event(Some(Key::D), Modifiers::empty(), false);
        assert!(matches!(
            step(&mut held, &up),
            Some(Event::Key { down: false, .. })
        ));
        assert!(step(&mut held, &escape).is_none(), "only while talking");
    }
}
