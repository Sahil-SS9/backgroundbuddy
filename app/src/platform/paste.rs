//! Pasting that knows whether it worked.
//!
//! A paste can vanish without a word: when a clipboard history, a sync tool or WSL has the
//! clipboard open at that moment, the app that is told to paste gets nothing and does
//! nothing. So this waits until the clipboard is free, and reads the text before the cursor
//! afterwards. It never presses twice unless it saw that the first press did nothing, or the
//! text would stand there twice.

/// What is known about text that was put into another app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landed {
    /// The box was read again and has changed.
    Checked,
    /// This app does not tell what stands in its boxes.
    Unchecked,
}

/// The few things pasting needs from the desktop.
pub trait Desk {
    /// Can the clipboard be opened right now?
    fn clipboard_free(&mut self) -> bool;
    fn put(&mut self, text: &str) -> Result<(), String>;
    /// Ctrl+V.
    fn press(&mut self) -> Result<(), String>;
    /// The last letters before the cursor, if this app tells.
    fn before_cursor(&mut self) -> Option<String>;
    fn wait(&mut self, ms: u64);
}

const STEP_MS: u64 = 15;
/// The clipboard counts as free when it could be opened this many times in a row.
const CALM: u32 = 3;
const CLIPBOARD_MS: u64 = 3000;
const ARRIVES_MS: u64 = 1200;
/// How long an app that tells nothing gets to read the clipboard before it is given back.
const UNSEEN_MS: u64 = 700;

/// Waits until nobody else has the clipboard. False if somebody never lets go of it.
pub fn wait_for_clipboard(desk: &mut impl Desk) -> bool {
    let (mut calm, mut waited) = (0, 0);
    while calm < CALM {
        if waited > CLIPBOARD_MS {
            return false;
        }
        desk.wait(STEP_MS);
        waited += STEP_MS;
        calm = if desk.clipboard_free() { calm + 1 } else { 0 };
    }
    true
}

pub fn paste(desk: &mut impl Desk, text: &str) -> Result<Landed, String> {
    let before = desk.before_cursor();
    desk.put(text)?;
    for _ in 0..2 {
        if !wait_for_clipboard(desk) {
            return Err("another program keeps the clipboard to itself".into());
        }
        desk.press()?;
        let Some(before) = &before else {
            desk.wait(UNSEEN_MS);
            wait_for_clipboard(desk);
            return Ok(Landed::Unchecked);
        };
        let mut waited = 0;
        while waited < ARRIVES_MS {
            desk.wait(STEP_MS);
            waited += STEP_MS;
            match desk.before_cursor() {
                Some(now) if now != *before => return Ok(Landed::Checked),
                Some(_) => {}
                None => return Ok(Landed::Unchecked), // it stopped telling: do not press again
            }
        }
    }
    Err("the app did not take it".into())
}

/// Does a space belong between what stands there and what comes now?
pub fn needs_space(before: Option<char>, text: &str) -> bool {
    let Some(before) = before else { return false };
    let Some(first) = text.chars().next() else {
        return false;
    };
    !before.is_whitespace()
        && !"([{\"'\u{201c}\u{2018}/@#-".contains(before)
        && !first.is_whitespace()
        && !",.;:!?)]}".contains(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An app and a clipboard with faults that can be switched on.
    #[derive(Default)]
    struct Fake {
        clipboard: String,
        text: String,
        presses: u32,
        clock: u64,
        /// Another program opens the clipboard after each change, for this long.
        hog_ms: u64,
        held_until: u64,
        /// The app ignores this many presses for a reason of its own.
        deaf: u32,
        tells: bool,
    }

    impl Desk for Fake {
        fn clipboard_free(&mut self) -> bool {
            self.clock >= self.held_until
        }
        fn put(&mut self, text: &str) -> Result<(), String> {
            self.clipboard = text.into();
            self.held_until = self.clock + self.hog_ms;
            Ok(())
        }
        fn press(&mut self) -> Result<(), String> {
            self.presses += 1;
            if self.deaf > 0 {
                self.deaf -= 1;
            } else if self.clock >= self.held_until {
                self.text += &self.clipboard;
            }
            Ok(())
        }
        fn before_cursor(&mut self) -> Option<String> {
            self.tells.then(|| self.text.clone())
        }
        fn wait(&mut self, ms: u64) {
            self.clock += ms;
        }
    }

    #[test]
    fn it_waits_for_a_program_that_holds_the_clipboard() {
        for tells in [true, false] {
            for hog_ms in [0, 30, 150, 900] {
                let mut desk = Fake {
                    hog_ms,
                    tells,
                    ..Default::default()
                };
                paste(&mut desk, "hello").unwrap();
                assert_eq!((desk.text.as_str(), desk.presses), ("hello", 1), "{hog_ms}");
            }
        }
    }

    #[test]
    fn a_press_that_did_nothing_is_seen_and_done_again() {
        let mut desk = Fake {
            deaf: 1,
            tells: true,
            ..Default::default()
        };
        assert_eq!(paste(&mut desk, "hello"), Ok(Landed::Checked));
        assert_eq!((desk.text.as_str(), desk.presses), ("hello", 2));
    }

    #[test]
    fn it_never_says_done_when_nothing_arrived() {
        let mut desk = Fake {
            deaf: 9,
            tells: true,
            ..Default::default()
        };
        assert!(paste(&mut desk, "hello").is_err());
        assert_eq!(desk.text, "");
    }

    #[test]
    fn it_never_presses_twice_blindly() {
        let mut desk = Fake::default();
        assert_eq!(paste(&mut desk, "hello"), Ok(Landed::Unchecked));
        assert_eq!((desk.text.as_str(), desk.presses), ("hello", 1));
    }

    #[test]
    fn a_clipboard_that_is_never_free_is_said() {
        let mut desk = Fake {
            hog_ms: 60_000,
            ..Default::default()
        };
        assert!(paste(&mut desk, "hello").unwrap_err().contains("clipboard"));
        assert_eq!(desk.presses, 0);
    }

    #[test]
    fn two_sentences_get_a_space_between_them() {
        assert!(needs_space(Some('.'), "Hello"));
        assert!(needs_space(Some('n'), "hello"));
        for (before, text) in [
            (None, "Hello"),
            (Some(' '), "Hello"),
            (Some('\n'), "Hello"),
            (Some('('), "hello"),
            (Some('n'), ", and"),
            (Some('.'), "\nNext"),
        ] {
            assert!(!needs_space(before, text), "{before:?} {text:?}");
        }
    }
}
