//! Windows: the steps of a shortcut. Each one looks afterwards whether it really happened.

use super::windows::{active_window, send};
use crate::shortcuts::Step;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The windows that were minimised last, front to back.
static PUT_AWAY: Mutex<Vec<isize>> = Mutex::new(Vec::new());
/// Goes up when scrolling starts or stops, so an older one knows that it is over.
static SCROLLS: AtomicU64 = AtomicU64::new(0);

pub fn perform(step: &Step) -> Result<(), String> {
    match step {
        Step::MinimiseAll => minimise(windows(), true),
        Step::MinimiseThis => minimise(vec![front()?], false),
        Step::MaximiseThis => {
            let window = front()?;
            let _ = unsafe { ShowWindowAsync(window, SW_MAXIMIZE) };
            soon(|| unsafe { IsZoomed(window) }.as_bool())
                .then_some(())
                .ok_or_else(|| "this window does not get any larger".into())
        }
        Step::CloseThis => {
            let close = WPARAM(SC_CLOSE as usize);
            unsafe { PostMessageW(Some(front()?), WM_SYSCOMMAND, close, LPARAM(0)) }
                .map_err(|e| e.to_string())
        }
        Step::BringBack => bring_back(),
        Step::ScrollDown => scroll(-1),
        Step::ScrollUp => scroll(1),
        Step::StopScrolling => {
            SCROLLS.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
        Step::PlayPause => press(VK_MEDIA_PLAY_PAUSE, 1),
        Step::NextTrack => press(VK_MEDIA_NEXT_TRACK, 1),
        Step::PreviousTrack => press(VK_MEDIA_PREV_TRACK, 1),
        Step::Mute => press(VK_VOLUME_MUTE, 1),
        // one press is two percent
        Step::VolumeUp => press(VK_VOLUME_UP, 5),
        Step::VolumeDown => press(VK_VOLUME_DOWN, 5),
        Step::TellMe | Step::Open(_) | Step::Use(_) | Step::Ask(_) => {
            Err("this is no step for a window".into())
        }
    }
}

/// Waits until a window that was just opened is really there: another one than before, and one
/// that stays. Some apps show a small window first while they look for updates.
pub fn settle_in(before: &str) {
    let start = Instant::now();
    let (mut last, mut since) = (String::new(), Instant::now());
    while start.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(60));
        let now = active_window();
        if now != last {
            (last, since) = (now.clone(), Instant::now());
        }
        let hwnd = unsafe { GetForegroundWindow() };
        let another = now != before || start.elapsed() > Duration::from_secs(3);
        let large = size(hwnd).is_some_and(|(w, h)| w >= 400 && h >= 300);
        if another && his(hwnd) && large && since.elapsed() > Duration::from_millis(500) {
            crate::logging::note(&format!(
                "it was in front after {} ms",
                start.elapsed().as_millis()
            ));
            return;
        }
    }
    // what is in front instead, for the log: the kind of window and never its title
    let hwnd = unsafe { GetForegroundWindow() };
    crate::logging::note(&format!("nothing came to the front: {}", kind(hwnd)));
}

fn soon(done: impl Fn() -> bool) -> bool {
    for _ in 0..40 {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    false
}

fn size(hwnd: HWND) -> Option<(i32, i32)> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r) }.ok()?;
    Some((r.right - r.left, r.bottom - r.top))
}

/// Is this a window that a person would call one? Not the desktop, the task bar, or something
/// that only floats, like our own glass.
fn his(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return false;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let more = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if more & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 || style & WS_CHILD.0 != 0 {
            return false;
        }
        // clicks go through it: something a graphics driver or a recorder lays over the screen
        if more & WS_EX_TRANSPARENT.0 != 0 && more & WS_EX_LAYERED.0 != 0 {
            return false;
        }
        // Windows keeps some apps ready that nobody can see
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        let mut name = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut name);
        let class = String::from_utf16_lossy(&name[..n.max(0) as usize]);
        let desktop = [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "#32769",
        ];
        cloaked == 0 && !desktop.contains(&class.as_str()) && GetWindowTextLengthW(hwnd) > 0
    }
}

fn kind(hwnd: HWND) -> String {
    unsafe {
        let mut name = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut name);
        let class = String::from_utf16_lossy(&name[..n.max(0) as usize]);
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let more = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let (w, h) = size(hwnd).unwrap_or_default();
        format!("{class}, {w} by {h}, style {style:x}, {more:x}")
    }
}

/// All of his windows, front to back.
fn windows() -> Vec<HWND> {
    unsafe extern "system" fn visit(hwnd: HWND, found: LPARAM) -> windows::core::BOOL {
        let found = unsafe { &mut *(found.0 as *mut Vec<HWND>) };
        let owned = unsafe { GetWindow(hwnd, GW_OWNER) }.is_ok_and(|o| !o.is_invalid());
        if his(hwnd) && !owned {
            found.push(hwnd);
        }
        true.into()
    }
    let mut found: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut found as isize)) };
    found
}

fn front() -> Result<HWND, String> {
    let hwnd = unsafe { GetForegroundWindow() };
    // a question of an app belongs to the window under it
    let hwnd = match unsafe { GetAncestor(hwnd, GA_ROOTOWNER) } {
        root if root.is_invalid() => hwnd,
        root => root,
    };
    his(hwnd)
        .then_some(hwnd)
        .ok_or_else(|| "there is no window in front".into())
}

fn minimise(list: Vec<HWND>, all: bool) -> Result<(), String> {
    if list.is_empty() {
        return Ok(()); // the desktop is clear already
    }
    for hwnd in &list {
        // without waiting for each other, and without the next one coming to the front
        let _ = unsafe { ShowWindowAsync(*hwnd, SW_SHOWMINNOACTIVE) };
    }
    let away = |h: &HWND| unsafe { IsIconic(*h) }.as_bool();
    soon(|| list.iter().all(away));
    let (gone, left): (Vec<HWND>, Vec<HWND>) = list.into_iter().partition(away);
    if !gone.is_empty() {
        *PUT_AWAY.lock().unwrap() = gone.iter().map(|h| h.0 as isize).collect();
    }
    for hwnd in &left {
        // what kind of window it is, and never its title
        crate::logging::note(&format!("did not minimise: {}", kind(*hwnd)));
    }
    // a window without a button for it is not meant to be minimised
    let can =
        |h: &&HWND| unsafe { GetWindowLongPtrW(**h, GWL_STYLE) } as u32 & WS_MINIMIZEBOX.0 != 0;
    let refused = left.iter().filter(can).count();
    if all && refused == 0 {
        return Ok(());
    }
    match left.len() {
        0 => Ok(()),
        1 => Err("one window did not let me minimise it".into()),
        n => Err(format!("{n} windows did not let me minimise them")),
    }
}

fn bring_back() -> Result<(), String> {
    let list = std::mem::take(&mut *PUT_AWAY.lock().unwrap());
    let there = |h: &HWND| unsafe { IsWindow(Some(*h)).as_bool() && IsIconic(*h).as_bool() };
    let list: Vec<HWND> = list
        .into_iter()
        .map(|h| HWND(h as *mut _))
        .filter(there)
        .collect();
    let Some(first) = list.first() else {
        return Err("there is no window that I minimised".into());
    };
    for hwnd in list.iter().skip(1).rev() {
        let _ = unsafe { ShowWindowAsync(*hwnd, SW_SHOWNOACTIVATE) };
    }
    let _ = unsafe { ShowWindowAsync(*first, SW_RESTORE) };
    let _ = unsafe { SetForegroundWindow(*first) };
    soon(|| !there(first))
        .then_some(())
        .ok_or_else(|| "your windows did not come back".into())
}

/// Scrolls slowly, as somebody does who reads, until it is told to stop, he takes the mouse or
/// presses Escape, or something else comes to the front.
fn scroll(way: i32) -> Result<(), String> {
    let window = front()?;
    let mut rect = RECT::default();
    let mut mouse = POINT::default();
    unsafe {
        GetWindowRect(window, &mut rect).map_err(|e| e.to_string())?;
        let _ = GetCursorPos(&mut mouse);
        // the wheel turns what is under the mouse
        if WindowFromPoint(mouse).is_invalid()
            || GetAncestor(WindowFromPoint(mouse), GA_ROOT) != window
        {
            mouse.x = (rect.left + rect.right) / 2;
            mouse.y = (rect.top + rect.bottom) / 2;
            SetCursorPos(mouse.x, mouse.y).map_err(|e| e.to_string())?;
        }
        GetAsyncKeyState(i32::from(VK_ESCAPE.0)); // an old press does not count
    }
    let me = SCROLLS.fetch_add(1, Ordering::Relaxed) + 1;
    let (window, start) = (window.0 as isize, Instant::now());
    std::thread::spawn(move || {
        let why = loop {
            std::thread::sleep(Duration::from_millis(200));
            let mut now = POINT::default();
            let _ = unsafe { GetCursorPos(&mut now) };
            if SCROLLS.load(Ordering::Relaxed) != me {
                break "it was told to";
            }
            if unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } != 0 {
                break "Escape was pressed";
            }
            if (now.x - mouse.x).abs() + (now.y - mouse.y).abs() > 40 {
                break "the mouse was moved";
            }
            if front().map(|w| w.0 as isize) != Ok(window) {
                break "another window came to the front";
            }
            if start.elapsed() > Duration::from_secs(900) {
                break "a quarter of an hour is over";
            }
            if wheel(way * 40).is_err() {
                break "Windows did not take it";
            }
        };
        crate::logging::note(&format!(
            "scrolling ended after {} s: {why}",
            start.elapsed().as_secs()
        ));
    });
    Ok(())
}

fn wheel(turn: i32) -> Result<(), String> {
    send(&[INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                mouseData: turn as u32,
                dwFlags: MOUSEEVENTF_WHEEL,
                ..Default::default()
            },
        },
    }])
}

fn press(key: VIRTUAL_KEY, times: usize) -> Result<(), String> {
    let one = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let both = [one(KEYBD_EVENT_FLAGS(0)), one(KEYEVENTF_KEYUP)];
    send(&both.repeat(times))
}
