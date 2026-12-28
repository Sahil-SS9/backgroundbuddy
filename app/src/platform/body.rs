//! Windows: the screen, the mouse and the keyboard for `live.rs`.
//!
//! What is on the screen comes from UI Automation, all of it in one go, because asking for each
//! thing by itself takes seconds. An app that does not answer in time counts as one that tells
//! nothing. Everything is done with the real mouse and the real keyboard, so it works wherever he
//! could do it himself, and he sees what happens.

use super::windows::{
    active_window, active_window_title, front_window, open_app, open_site, pixels, screenshot,
    send, typed_every,
};
use crate::live::{self, Body, Picture, Press, Rein, Thing, View};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BSTR;

/// He has let go of the mouse when nothing has moved for so long.
const HIS_PAUSE: Duration = Duration::from_secs(2);

/// For how long nobody has touched the mouse or the keyboard. Only asked while it waits, so none
/// of it is its own doing.
fn idle() -> Duration {
    let mut last = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    let known = unsafe { GetLastInputInfo(&mut last) }.as_bool();
    let now = unsafe { windows::Win32::System::SystemInformation::GetTickCount() };
    let ms = if known {
        now.wrapping_sub(last.dwTime)
    } else {
        0
    };
    Duration::from_millis(u64::from(ms))
}

/// Goes up when he wants it to stop.
static STOPS: AtomicU64 = AtomicU64::new(0);

/// Whatever is moving the mouse now lets go of it.
pub fn let_go() {
    STOPS.fetch_add(1, Ordering::SeqCst);
}

/// Finds a website that somebody calls by its name.
pub type SiteOf<'a> = &'a dyn Fn(&str) -> Option<String>;

pub struct Real<'a> {
    site_of: SiteOf<'a>,
    stops: u64,
    /// How he stopped it: it stays stopped, and the reason stays the first one.
    how: Option<&'static str>,
    /// Where it left the mouse. Anywhere else means that he has taken it.
    mouse: POINT,
    /// He has it, and since when nothing has moved.
    his: Option<Instant>,
}

impl<'a> Real<'a> {
    pub fn new(site_of: SiteOf<'a>) -> Self {
        forget_escape();
        Self {
            site_of,
            stops: STOPS.load(Ordering::SeqCst),
            how: None,
            mouse: mouse(),
            his: None,
        }
    }

    /// The mouse goes there so that he can follow it, but does not dawdle.
    fn go_to(&mut self, x: i32, y: i32) -> Result<(), String> {
        const STEPS: i32 = 7;
        let from = mouse();
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let t = t * t * (3.0 - 2.0 * t);
            let at = |a: i32, b: i32| a + ((b - a) as f32 * t).round() as i32;
            unsafe { SetCursorPos(at(from.x, x), at(from.y, y)) }.map_err(|e| e.to_string())?;
            std::thread::sleep(Duration::from_millis(9));
        }
        self.mouse = mouse();
        Ok(())
    }
}

fn mouse() -> POINT {
    let mut at = POINT::default();
    let _ = unsafe { GetCursorPos(&mut at) };
    at
}

/// Presses from before now, and our own, do not count as his.
fn forget_escape() {
    unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) };
}

fn button(flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn stroke(key: VIRTUAL_KEY, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    // arrows and their neighbours are the ones of the number block without this
    let far = [
        VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_DELETE, VK_LWIN,
    ];
    if far.contains(&key) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn key_of(name: &str) -> Option<VIRTUAL_KEY> {
    Some(match name {
        "ctrl" => VK_CONTROL,
        "shift" => VK_SHIFT,
        "alt" => VK_MENU,
        "win" => VK_LWIN,
        "enter" => VK_RETURN,
        "escape" => VK_ESCAPE,
        "tab" => VK_TAB,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "pageup" => VK_PRIOR,
        "pagedown" => VK_NEXT,
        "home" => VK_HOME,
        "end" => VK_END,
        "delete" => VK_DELETE,
        "backspace" => VK_BACK,
        "f4" => VK_F4,
        "f5" => VK_F5,
        "f11" => VK_F11,
        one if one.len() == 1 && one.as_bytes()[0].is_ascii_lowercase() => {
            VIRTUAL_KEY(u16::from(one.as_bytes()[0].to_ascii_uppercase()))
        }
        _ => return None,
    })
}

/// "youtube.com/results?search_query=lofi". Only addresses of websites, never a file or program.
fn web_address(name: &str) -> Option<String> {
    let bare = name.trim();
    let bare = bare
        .strip_prefix("https://")
        .or(bare.strip_prefix("http://"))
        .unwrap_or(bare);
    let (host, rest) = match bare.find(['/', '?']) {
        Some(i) => bare.split_at(i),
        None => (bare, ""),
    };
    let label = |l: &str| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let end = host.rsplit('.').next()?;
    let site = host.contains('.')
        && host.split('.').all(label)
        && end.len() >= 2
        && end.chars().all(|c| c.is_ascii_alphabetic());
    let program = ["exe", "bat", "cmd", "msi", "lnk", "txt", "pdf", "docx"].contains(&end);
    (site && (!program || !rest.is_empty()))
        .then(|| format!("https://{host}{}", rest.replace(' ', "+")))
}

impl Body for Real<'_> {
    fn look(&mut self) -> Result<View, String> {
        let window = unsafe { GetForegroundWindow() };
        if window.is_invalid() {
            return Ok(View {
                app: "the desktop".into(),
                ..View::default()
            });
        }
        let place = front_window()
            .map(|r| r.map(|v| v as i32))
            .unwrap_or_default();
        let title = active_window_title();
        let started = Instant::now();
        let (tx, rx) = mpsc::channel();
        let front = window.0 as isize;
        std::thread::spawn(move || {
            let _ = tx.send(things(front, place));
        });
        let things = match rx.recv_timeout(Duration::from_millis(1800)) {
            Ok(Ok(things)) => things,
            Ok(Err(e)) => {
                crate::logging::note(&format!("this window tells nothing: {e}"));
                Vec::new()
            }
            Err(_) => {
                crate::logging::note("this window took too long to tell what is in it");
                Vec::new()
            }
        };
        if started.elapsed() > Duration::from_millis(400) {
            crate::logging::note(&format!(
                "reading the names took {} ms",
                started.elapsed().as_millis()
            ));
        }
        Ok(View {
            window: active_window(),
            app: crate::ui::app_name(&title),
            title,
            place,
            things,
        })
    }

    fn picture(&mut self) -> Result<Picture, String> {
        let whole = screenshot()?;
        let (w, h) = (whole.width as f32, whole.height as f32);
        let region = front_window()
            .map(|[l, t, r, b]| [l.max(0.0), t.max(0.0), r.min(w), b.min(h)])
            .filter(|[l, t, r, b]| r - l > 60.0 && b - t > 60.0);
        let part = super::crop(&whole, region)?;
        let before = part.width as f32;
        let small = super::small_enough(part);
        let [left, top, ..] = region.unwrap_or_default();
        Ok(Picture {
            png: super::encode_png(&small)?,
            width: small.width,
            height: small.height,
            left: left as i32,
            top: top as i32,
            scale: before / small.width as f32,
        })
    }

    fn at(&mut self, x: i32, y: i32) -> Option<Thing> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(under(x, y).ok());
        });
        rx.recv_timeout(Duration::from_millis(700)).ok().flatten()
    }

    fn click(&mut self, x: i32, y: i32, how: Press) -> Result<(), String> {
        self.go_to(x, y)?;
        let (down, up) = match how {
            Press::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        };
        let one = [button(down), button(up)];
        send(&one)?;
        if how == Press::Twice {
            std::thread::sleep(Duration::from_millis(50));
            send(&one)?;
        }
        Ok(())
    }

    fn write(&mut self, text: &str, clear: bool) -> Result<(), String> {
        // the click that chose the field may still be on its way
        std::thread::sleep(Duration::from_millis(40));
        if secret() {
            return Err("I never type in a password field".into());
        }
        if clear {
            self.keys("ctrl+a")?;
        }
        if text.contains('\n') || text.chars().count() > 300 {
            return super::insert::type_text(text, false).map(|_| ());
        }
        typed_every(text, 2)
    }

    fn keys(&mut self, keys: &str) -> Result<(), String> {
        let names: Option<Vec<VIRTUAL_KEY>> = keys.split('+').map(key_of).collect();
        let names = names.ok_or("I do not know that key")?;
        let down = names.iter().map(|k| stroke(*k, false));
        let up = names.iter().rev().map(|k| stroke(*k, true));
        send(&down.chain(up).collect::<Vec<_>>())?;
        std::thread::sleep(Duration::from_millis(20));
        forget_escape();
        Ok(())
    }

    fn scroll(&mut self, x: i32, y: i32, down: bool) -> Result<(), String> {
        let [l, t, r, b] = front_window().unwrap_or_default().map(|v| v as i32);
        let (x, y) = if x < 0 {
            ((l + r) / 2, (t + b) / 2)
        } else {
            (x, y)
        };
        self.go_to(x, y)?;
        for _ in 0..5 {
            let turn = if down { -120 } else { 120 };
            send(&[INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        mouseData: turn as u32,
                        dwFlags: MOUSEEVENTF_WHEEL,
                        ..Default::default()
                    },
                },
            }])?;
            std::thread::sleep(Duration::from_millis(15));
        }
        Ok(())
    }

    fn open(&mut self, name: &str, only_app: bool) -> Result<bool, String> {
        let (window, title) = (active_window(), active_window_title());
        if let Some(address) = web_address(name) {
            open_site(&address)?;
        } else if open_app(name)?.is_none() {
            if only_app {
                return Ok(false);
            }
            let Some(address) = (self.site_of)(name) else {
                return Ok(false);
            };
            open_site(&address)?;
        }
        // a new window, or another page in the one that is there
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(6) && self.stopped().is_none() {
            std::thread::sleep(Duration::from_millis(40));
            if active_window() != window || active_window_title() != title {
                break;
            }
        }
        Ok(true)
    }

    /// Two pictures in a row that are the same. Our own note at the top moves all the time and
    /// does not count.
    fn settle(&mut self) {
        let start = Instant::now();
        std::thread::sleep(Duration::from_millis(70));
        let wide = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let sample = || {
            let [l, t, r, b] = front_window().unwrap_or_default().map(|v| v as i32);
            let (l, t) = (l.max(0), t.max(0));
            let (w, h) = (r - l, b - t);
            let all = pixels(l, t, w, h).unwrap_or_default();
            let ours = |i: usize| {
                let (x, y) = (l + (i as i32 % w.max(1)), t + (i as i32 / w.max(1)));
                y < 170 && (x - wide / 2).abs() < 340
            };
            let some = all.iter().enumerate().step_by(31);
            let some = some.filter(|(i, _)| !ours(*i));
            some.map(|(_, p)| (p[0] / 8, p[1] / 8, p[2] / 8))
                .collect::<Vec<_>>()
        };
        let mut last = sample();
        while start.elapsed() < Duration::from_millis(1100) && self.stopped().is_none() {
            std::thread::sleep(Duration::from_millis(45));
            let now = sample();
            let other = now.iter().zip(&last).filter(|(a, b)| a != b).count();
            if now.len() == last.len() && other * 400 <= now.len() {
                return;
            }
            last = now;
        }
    }

    /// While he moves the mouse it waits. It goes on when he has let go of everything for a while.
    fn rein(&mut self) -> Rein {
        let now = mouse();
        let far = |a: POINT, b: POINT| (a.x - b.x).abs() + (a.y - b.y).abs();
        if let Some(since) = self.his {
            if far(now, self.mouse) > 2 || idle() < Duration::from_millis(400) {
                (self.mouse, self.his) = (now, Some(Instant::now()));
            } else if since.elapsed() > HIS_PAUSE {
                crate::logging::note("it goes on, the mouse is free again");
                self.his = None;
                return live::wish();
            }
            return Rein::Wait("Paused, the mouse is yours");
        }
        if far(now, self.mouse) > 40 {
            crate::logging::note("it waits, he has taken the mouse");
            (self.mouse, self.his) = (now, Some(Instant::now()));
            return Rein::Wait("Paused, the mouse is yours");
        }
        live::wish()
    }

    fn begun(&mut self) -> Option<String> {
        live::begun()
    }

    fn stopped(&mut self) -> Option<&'static str> {
        if self.how.is_some() {
            return self.how;
        }
        self.how = if STOPS.load(Ordering::SeqCst) != self.stops {
            Some("you told me to")
        } else if unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } != 0 {
            Some("you pressed Escape")
        } else {
            None
        };
        self.how
    }
}

fn automation() -> windows::core::Result<IUIAutomation> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
    }
}

/// Is the cursor in a password field?
fn secret() -> bool {
    let ask = || unsafe {
        automation()?
            .GetFocusedElement()?
            .CurrentIsPassword()
            .map(|b| b.as_bool())
    };
    ask().unwrap_or(false)
}

fn under(x: i32, y: i32) -> windows::core::Result<Thing> {
    unsafe {
        let uia = automation()?;
        let mut element = uia.ElementFromPoint(POINT { x, y })?;
        let walker = uia.ControlViewWalker()?;
        // the words or the picture on a button belong to the button
        for _ in 0..3 {
            let kind = element.CurrentControlType()?;
            if kind != UIA_TextControlTypeId && kind != UIA_ImageControlTypeId {
                break;
            }
            match walker.GetParentElement(&element) {
                Ok(parent) if role(parent.CurrentControlType()?).is_some() => element = parent,
                _ => break,
            }
        }
        let place = element.CurrentBoundingRectangle()?;
        Ok(Thing {
            role: role(element.CurrentControlType()?).unwrap_or("pane").into(),
            name: element.CurrentName()?.to_string(),
            password: element.CurrentIsPassword()?.as_bool(),
            place: [place.left, place.top, place.right, place.bottom],
            ..Thing::default()
        })
    }
}

/// What a person would call it. None: it only holds other things.
fn role(kind: UIA_CONTROLTYPE_ID) -> Option<&'static str> {
    let names = [
        (UIA_ButtonControlTypeId, "button"),
        (UIA_SplitButtonControlTypeId, "button"),
        (UIA_EditControlTypeId, "edit"),
        (UIA_DocumentControlTypeId, "document"),
        (UIA_HyperlinkControlTypeId, "link"),
        (UIA_ListItemControlTypeId, "listitem"),
        (UIA_DataItemControlTypeId, "dataitem"),
        (UIA_TreeItemControlTypeId, "treeitem"),
        (UIA_TabItemControlTypeId, "tabitem"),
        (UIA_MenuItemControlTypeId, "menuitem"),
        (UIA_CheckBoxControlTypeId, "checkbox"),
        (UIA_RadioButtonControlTypeId, "radiobutton"),
        (UIA_ComboBoxControlTypeId, "combobox"),
        (UIA_SliderControlTypeId, "slider"),
        (UIA_SpinnerControlTypeId, "edit"),
        (UIA_HeaderItemControlTypeId, "headeritem"),
        (UIA_TextControlTypeId, "text"),
        (UIA_ImageControlTypeId, "image"),
    ];
    names.iter().find(|(k, _)| *k == kind).map(|(_, n)| *n)
}

/// The window in front, and what it has opened over itself: menus, lists, questions.
fn roots(front: HWND) -> Vec<HWND> {
    struct Search {
        front: HWND,
        thread: u32,
        found: Vec<HWND>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, search: LPARAM) -> windows::core::BOOL {
        unsafe {
            let search = &mut *(search.0 as *mut Search);
            let mut r = RECT::default();
            let _ = GetWindowRect(hwnd, &mut r);
            let floats = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_POPUP.0 != 0;
            if hwnd != search.front
                && floats
                && IsWindowVisible(hwnd).as_bool()
                && GetWindowThreadProcessId(hwnd, None) == search.thread
                && r.right - r.left > 20
                && r.bottom - r.top > 15
                && search.found.len() < 4
            {
                search.found.push(hwnd);
            }
        }
        true.into()
    }
    let mut search = Search {
        front,
        thread: unsafe { GetWindowThreadProcessId(front, None) },
        found: Vec::new(),
    };
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut search as isize)) };
    search.found.push(front);
    search.found
}

fn things(front: isize, window: [i32; 4]) -> windows::core::Result<Vec<Thing>> {
    let mut found: Vec<Thing> = Vec::new();
    unsafe {
        let uia = automation()?;
        let request = uia.CreateCacheRequest()?;
        for property in [
            UIA_NamePropertyId,
            UIA_ControlTypePropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_IsPasswordPropertyId,
            UIA_HasKeyboardFocusPropertyId,
            UIA_IsEnabledPropertyId,
            UIA_ValueValuePropertyId,
            UIA_ValueIsReadOnlyPropertyId,
            UIA_ToggleToggleStatePropertyId,
            UIA_SelectionItemIsSelectedPropertyId,
        ] {
            request.AddProperty(property)?;
        }
        request.SetAutomationElementMode(AutomationElementMode_None)?;
        let seen = uia.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?;
        let wanted = uia.CreateAndCondition(&uia.ControlViewCondition()?, &seen)?;
        for root in roots(HWND(front as *mut _)) {
            let Ok(root) = uia.ElementFromHandle(root) else {
                continue;
            };
            let Ok(all) = root.FindAllBuildCache(TreeScope_Descendants, &wanted, &request) else {
                continue;
            };
            for i in 0..all.Length()?.min(3000) {
                let e = all.GetElement(i)?;
                if let Some(thing) = thing(&e, window) {
                    found.push(thing);
                }
            }
        }
    }
    Ok(tidy(found))
}

unsafe fn thing(e: &IUIAutomationElement, window: [i32; 4]) -> Option<Thing> {
    unsafe {
        let role = role(e.CachedControlType().ok()?)?;
        let r = e.CachedBoundingRectangle().ok()?;
        let place = [r.left, r.top, r.right, r.bottom];
        if r.right - r.left < 3 || r.bottom - r.top < 3 {
            return None;
        }
        // scrolled out of sight, although the app does not say so
        let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        let near =
            x > window[0] - 400 && x < window[2] + 400 && y > window[1] && y < window[3] + 400;
        if !near || !e.CachedIsEnabled().is_ok_and(|b| b.as_bool()) {
            return None;
        }
        let value = |id| e.GetCachedPropertyValue(id).ok();
        let yes = |id| value(id).and_then(|v| bool::try_from(&v).ok());
        let fixed = yes(UIA_ValueIsReadOnlyPropertyId);
        // a web page is a document that nobody can write in
        if role == "document" && fixed == Some(true) {
            return None;
        }
        let holds = value(UIA_ValueValuePropertyId)
            .and_then(|v| BSTR::try_from(&v).ok())
            .map(|v| v.to_string().chars().take(400).collect::<String>())
            .filter(|_| role != "link")
            .unwrap_or_default();
        let ticked = match role {
            "checkbox" | "button" => value(UIA_ToggleToggleStatePropertyId)
                .and_then(|v| i32::try_from(&v).ok())
                .filter(|s| role == "checkbox" || *s == 1)
                .map(|s| s == 1),
            "radiobutton" | "tabitem" => {
                yes(UIA_SelectionItemIsSelectedPropertyId).filter(|on| *on)
            }
            _ => None,
        };
        let password = e.CachedIsPassword().is_ok_and(|b| b.as_bool());
        Some(Thing {
            role: role.into(),
            name: e.CachedName().ok()?.to_string().chars().take(300).collect(),
            value: if password { String::new() } else { holds },
            password,
            ticked,
            focused: e.CachedHasKeyboardFocus().is_ok_and(|b| b.as_bool()),
            place,
        })
    }
}

/// Without what says nothing new: the words on a button are its name already. What can be clicked
/// comes first, because a long page has more text than fits.
fn tidy(all: Vec<Thing>) -> Vec<Thing> {
    let reads = |t: &Thing| t.role == "text" || t.role == "image";
    let (texts, mut out): (Vec<Thing>, Vec<Thing>) = all.into_iter().partition(reads);
    let inside = |a: &Thing, b: &Thing| {
        let ([l, t, r, u], [bl, bt, br, bu]) = (a.place, b.place);
        l >= bl - 2 && t >= bt - 2 && r <= br + 2 && u <= bu + 2
    };
    let texts: Vec<Thing> = texts
        .into_iter()
        .filter(|t| t.role == "text" && !t.name.trim().is_empty())
        .filter(|t| {
            !out.iter()
                .any(|b| b.name.contains(t.name.trim()) && inside(t, b))
        })
        .collect();
    // a row without a name is called what stands in it
    for row in out.iter_mut().filter(|o| o.name.trim().is_empty()) {
        let words = texts.iter().filter(|t| inside(t, row)).take(4);
        row.name = words.map(|t| t.name.trim()).collect::<Vec<_>>().join(", ");
    }
    out.extend(texts);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_addresses_are_opened() {
        assert_eq!(
            web_address("youtube.com/results?search_query=lo fi").as_deref(),
            Some("https://youtube.com/results?search_query=lo+fi")
        );
        assert_eq!(
            web_address("http://bbc.co.uk").as_deref(),
            Some("https://bbc.co.uk")
        );
        for no in [
            "Discord",
            "notepad.exe",
            "C:\\Windows\\cmd.exe",
            "file:///c:/x.y",
            "\\\\server.a\\x",
            "javascript:alert(1.com)",
        ] {
            assert_eq!(web_address(no), None, "{no}");
        }
    }
}
