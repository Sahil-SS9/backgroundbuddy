//! Windows: putting text into the app in front, and seeing whether it got there.
//!
//! Text boxes that Windows itself knows (Notepad, most dialogs, WordPad) take text straight
//! from another program: no clipboard, no key presses. Everything else gets a paste that
//! waits for the clipboard and is checked where the app tells what stands in it.
use super::paste::{self, Desk, Landed};
use super::windows::{Clipboard, chord, typed};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::{EM_GETSEL, EM_REPLACESEL};
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_CONTROL};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Interface;

/// Puts text where the cursor is. A selection there is replaced. `join`: this goes on after
/// what stands there, so a space goes in between if one is missing.
pub fn type_text(value: &str, join: bool) -> Result<Landed, String> {
    if let Some(edit) = text_box()
        && into_box(edit, value, join)
    {
        return Ok(Landed::Checked);
    }
    let last = before_cursor(1).and_then(|t| t.chars().next_back());
    let value = if join && paste::needs_space(last, value) {
        format!(" {value}")
    } else {
        value.to_string()
    };
    let old = {
        let clip = Clipboard::open()?;
        let old = clip.read();
        if old.is_none() && clip.holds_something() {
            None // a picture or files: those could not be given back, so leave them alone
        } else {
            Some(old)
        }
    };
    let Some(old) = old else {
        typed(&value)?;
        return Ok(Landed::Unchecked);
    };
    let outcome = paste::paste(&mut Real, &value);
    // Giving the old clipboard back is a courtesy. That it failed says nothing about the text.
    if let Ok(clip) = Clipboard::open() {
        let _ = match old {
            Some(text) => clip.write(&text),
            None => clip.empty(),
        };
    }
    outcome
}

struct Real;
impl Desk for Real {
    fn clipboard_free(&mut self) -> bool {
        Clipboard::try_open().is_some()
    }
    fn put(&mut self, text: &str) -> Result<(), String> {
        Clipboard::open()?.write_quietly(text)
    }
    fn press(&mut self) -> Result<(), String> {
        chord(VK_CONTROL, VIRTUAL_KEY(b'V' as u16))
    }
    fn before_cursor(&mut self) -> Option<String> {
        before_cursor(80)
    }
    fn wait(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

/// The control with the keyboard, if it is one of Windows' own text boxes.
pub fn text_box() -> Option<HWND> {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        GetGUIThreadInfo(thread, &mut info).ok()?;
        let mut name = [0u16; 128];
        let n = GetClassNameW(info.hwndFocus, &mut name);
        let class = String::from_utf16_lossy(&name[..n.max(0) as usize]).to_uppercase();
        class.contains("EDIT").then_some(info.hwndFocus)
    }
}

/// Asks another program's window something. None if it does not answer in time.
fn ask(hwnd: HWND, message: u32, a: usize, b: isize) -> Option<usize> {
    let mut out = 0usize;
    let ok = unsafe {
        SendMessageTimeoutW(
            hwnd,
            message,
            WPARAM(a),
            LPARAM(b),
            SMTO_ABORTIFHUNG,
            1000,
            Some(&mut out),
        )
    };
    (ok.0 != 0).then_some(out)
}

fn selection(edit: HWND) -> Option<(u32, u32)> {
    let (mut start, mut end) = (u32::MAX, u32::MAX);
    ask(
        edit,
        EM_GETSEL,
        &raw mut start as usize,
        &raw mut end as isize,
    )?;
    (start != u32::MAX && end != u32::MAX).then_some((start, end))
}

pub fn has_selection(edit: HWND) -> Option<bool> {
    selection(edit).map(|(start, end)| start != end)
}

/// All the text in one of Windows' own boxes.
pub fn text_of(edit: HWND) -> Option<String> {
    let length = ask(edit, WM_GETTEXTLENGTH, 0, 0)?;
    let mut buffer = vec![0u16; length + 1];
    let got = ask(edit, WM_GETTEXT, buffer.len(), buffer.as_mut_ptr() as isize)?;
    Some(String::from_utf16_lossy(&buffer[..got.min(length)]))
}

/// Puts text straight into the box. True only when the box shows that it took it.
fn into_box(edit: HWND, value: &str, join: bool) -> bool {
    let Some((start, end)) = selection(edit) else {
        return false;
    };
    let Some(length) = ask(edit, WM_GETTEXTLENGTH, 0, 0) else {
        return false;
    };
    let last = before_cursor(1)
        .and_then(|t| t.chars().next_back())
        .or_else(|| {
            // a plain box counts its letters the way we do; asking for all of a huge one is slow
            (length < 200_000)
                .then(|| text_of(edit))
                .flatten()
                .and_then(|t| {
                    let units: Vec<u16> = t.encode_utf16().take(start as usize).collect();
                    String::from_utf16_lossy(&units).chars().next_back()
                })
        });
    let space = if join && paste::needs_space(last, value) {
        " "
    } else {
        ""
    };
    let wide: Vec<u16> = format!(
        "{space}{}",
        value.replace("\r\n", "\n").replace('\n', "\r\n")
    )
    .encode_utf16()
    .chain([0])
    .collect();
    if ask(edit, EM_REPLACESEL, 1, wide.as_ptr() as isize).is_none() {
        return false;
    }
    let now = ask(edit, WM_GETTEXTLENGTH, 0, 0);
    let moved = selection(edit).is_some_and(|(at, _)| at > start);
    moved && (now != Some(length) || end > start)
}

/// The last `count` letters before the cursor, where the app tells. Asking a browser for the
/// first time also wakes the part of it that can answer.
pub fn before_cursor(count: i32) -> Option<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let walker = uia.ControlViewWalker().ok()?;
        let mut element = uia.GetFocusedElement().ok()?;
        for _ in 0..4 {
            if let Ok(raw) = element.GetCurrentPattern(UIA_TextPatternId)
                && let Ok(pattern) = raw.cast::<IUIAutomationTextPattern>()
            {
                let ranges = pattern.GetSelection().ok()?;
                if ranges.Length().ok()? < 1 {
                    return None;
                }
                let cursor = ranges.GetElement(0).ok()?;
                let range = cursor.Clone().ok()?;
                range
                    .MoveEndpointByRange(
                        TextPatternRangeEndpoint_End,
                        &cursor,
                        TextPatternRangeEndpoint_Start,
                    )
                    .ok()?;
                range
                    .MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -count)
                    .ok()?;
                return Some(range.GetText(-1).ok()?.to_string());
            }
            element = walker.GetParentElement(&element).ok()?;
        }
        None
    }
}
