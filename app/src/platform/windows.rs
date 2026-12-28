//! Windows: selected text (accessibility first, clipboard second), typing, screenshot, focus.
use crate::backend::Screen;
use crate::router::Place;
use std::time::Duration;
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, RECT,
    WAIT_OBJECT_0,
};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, w};

fn text<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub fn active_window_title() -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(GetForegroundWindow(), &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// The window in front, as a number that no other open window has.
pub fn active_window() -> String {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() {
        String::new()
    } else {
        (hwnd.0 as usize).to_string()
    }
}

/// The program and the number of a window, as others want to know them.
pub fn window_ids(window: &str) -> Result<(u32, u64), String> {
    let id: usize = window.parse().map_err(|_| "There is no window in front")?;
    let mut process = 0u32;
    unsafe { GetWindowThreadProcessId(HWND(id as *mut _), Some(&mut process)) };
    if process == 0 {
        return Err("That window is not there any more".into());
    }
    if process == std::process::id() {
        return Err("I am in front myself. Click into the other window first".into());
    }
    Ok((process, id as u64))
}

/// Is that window still in front? If one of our own took its place, it is brought back.
pub fn still_in(window: &str) -> bool {
    let Ok(wanted) = window.parse::<usize>() else {
        return true; // it was never known, so nothing speaks against it
    };
    let wanted = HWND(wanted as *mut _);
    for _ in 0..15 {
        let front = unsafe { GetForegroundWindow() };
        if front == wanted {
            return true;
        }
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(front, Some(&mut owner)) };
        if owner != std::process::id() || !unsafe { IsWindow(Some(wanted)) }.as_bool() {
            return false;
        }
        let _ = unsafe { SetForegroundWindow(wanted) };
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

pub fn copy_text(value: &str) -> Result<(), String> {
    Clipboard::open()?.write(value)
}

/// Is Ctrl, Alt, Shift or the Windows key down right now?
pub fn modifiers_down() -> bool {
    [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
        .iter()
        .any(|k| unsafe { GetAsyncKeyState(i32::from(k.0)) } < 0)
}

/// The selected text in the active app. Tries the accessibility tree first (it does
/// not touch the clipboard), then Ctrl+C with the clipboard saved and restored.
pub fn selected_text() -> Result<String, String> {
    if let Ok(found) = accessible_selection()
        && !found.is_empty()
    {
        return Ok(found);
    }
    // in a terminal Ctrl+C stops the program that is running there
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(GetForegroundWindow(), &mut buf) };
    let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    if ["ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS"].contains(&class.as_str()) {
        return Err("I cannot read what is selected in a terminal".into());
    }
    copied_selection()
}

/// Everything in the start menu: its name, and how to start it.
fn installed() -> Vec<(String, String)> {
    let mut apps = Vec::new();
    // the list that Windows itself shows, with the apps from its store
    let _ = (|| -> windows::core::Result<()> {
        unsafe {
            let folder: IShellItem =
                SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
            let list: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
            loop {
                let mut one = [None];
                if list.Next(&mut one, None).is_err() {
                    break;
                }
                let Some(item) = one[0].take() else { break };
                let read = |kind| -> windows::core::Result<String> {
                    let text = item.GetDisplayName(kind)?;
                    let out = text.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(text.0.cast()));
                    Ok(out)
                };
                let (name, id) = (
                    read(SIGDN_NORMALDISPLAY)?,
                    read(SIGDN_PARENTRELATIVEPARSING)?,
                );
                apps.push((name, format!("shell:AppsFolder\\{id}")));
            }
        }
        Ok(())
    })();
    // the shortcuts, for when there is no such list
    let mut folders: Vec<std::path::PathBuf> = ["ProgramData", "APPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|f| std::path::Path::new(&f).join("Microsoft\\Windows\\Start Menu\\Programs"))
        .collect();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
                && let Some(name) = path.file_stem()
            {
                let name = name.to_string_lossy().into_owned();
                apps.push((name, path.to_string_lossy().into_owned()));
            }
        }
    }
    // these belong to Windows and are always there
    for (name, program) in [
        ("Notepad", "notepad.exe"),
        ("File Explorer", "explorer.exe"),
        ("Command Prompt", "cmd.exe"),
        ("Browser", "https://www.google.com"),
    ] {
        apps.push((name.into(), program.into()));
    }
    apps
}

pub fn open_app(name: &str) -> Result<Option<String>, String> {
    let name = name.to_string();
    for_the_shell(move || {
        let apps = installed();
        crate::logging::note(&format!("{} apps to choose from", apps.len()));
        let Some(found) = crate::local::pick(&name, apps.iter().map(|(n, _)| n.as_str())) else {
            return Ok(None);
        };
        let name = apps[found].0.clone();
        let before = active_window();
        // the same app may be listed twice; the second way is for when the first fails
        let mut result = Err("it is not there any more".into());
        for (_, how) in apps.iter().filter(|(n, _)| *n == name) {
            result = start(how);
            if result.is_ok() {
                break;
            }
        }
        result?;
        // Windows opens it behind the others if it thinks that nobody asked for it
        let title = name.clone();
        std::thread::spawn(move || {
            for _ in 0..30 {
                std::thread::sleep(Duration::from_millis(100));
                if active_window() != before {
                    return;
                }
            }
            focus_window(&title);
        });
        Ok(Some(name))
    })
}

pub fn open_site(address: &str) -> Result<(), String> {
    let address = address.to_string();
    for_the_shell(move || start(&address))
}

/// What the Windows shell does wants a thread of its own that is set up in the old way.
fn for_the_shell<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        work()
    })
    .join()
    .unwrap_or_else(|_| Err("Windows did not answer".into()))
}

fn start(what: &str) -> Result<(), String> {
    let wide: Vec<u16> = what.encode_utf16().chain([0]).collect();
    let file = windows::core::PCWSTR(wide.as_ptr());
    let none = windows::core::PCWSTR::null();
    let code = unsafe { ShellExecuteW(None, w!("open"), file, none, none, SW_SHOWNORMAL) };
    // its own way of saying that it worked
    if code.0 as usize > 32 {
        Ok(())
    } else {
        Err(format!(
            "Windows could not start it (code {})",
            code.0 as usize
        ))
    }
}

/// What the app in front says about the place where the cursor is. Some apps say nothing, and
/// some take a while when they are asked for the first time.
pub fn place() -> Place {
    if let Some(edit) = super::insert::text_box() {
        return Place {
            writable: Some(true),
            selected: super::insert::has_selection(edit),
            ..Place::default()
        };
    }
    accessible_place().unwrap_or_default()
}

fn accessible_place() -> windows::core::Result<Place> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let element = uia.GetFocusedElement()?;
        let kind = element.CurrentControlType()?;
        let read_only = element
            .GetCurrentPattern(UIA_ValuePatternId)
            .and_then(|p| p.cast::<IUIAutomationValuePattern>())
            .and_then(|p| p.CurrentIsReadOnly())
            .map(|b| b.as_bool())
            .ok();
        let text = element
            .GetCurrentPattern(UIA_TextPatternId)
            .and_then(|p| p.cast::<IUIAutomationTextPattern>());
        let selected = text.as_ref().ok().and_then(|t| {
            let ranges = t.GetSelection().ok()?;
            if ranges.Length().ok()? == 0 {
                return Some(false);
            }
            let got = ranges.GetElement(0).ok()?.GetText(2).ok()?;
            Some(!got.is_empty())
        });
        let is = |kinds: &[UIA_CONTROLTYPE_ID]| kinds.contains(&kind);
        // a button, a list, the desktop: nothing can be written there
        let never = [
            UIA_ButtonControlTypeId,
            UIA_ListControlTypeId,
            UIA_ListItemControlTypeId,
            UIA_TreeItemControlTypeId,
            UIA_TabItemControlTypeId,
            UIA_MenuItemControlTypeId,
            UIA_ImageControlTypeId,
            UIA_HyperlinkControlTypeId,
            UIA_CheckBoxControlTypeId,
            UIA_DataItemControlTypeId,
        ];
        let writable = if is(&never) {
            Some(false)
        } else if let Some(fixed) = read_only {
            Some(!fixed)
        } else {
            // Word and terminals are documents that do not say more
            is(&[UIA_EditControlTypeId]).then_some(true)
        };
        Ok(Place {
            writable,
            selected,
            ..Place::default()
        })
    }
}

/// The window in front, without its invisible border.
pub fn front_window() -> Option<[f32; 4]> {
    let mut r = RECT::default();
    unsafe {
        DwmGetWindowAttribute(
            GetForegroundWindow(),
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut r).cast(),
            size_of::<RECT>() as u32,
        )
        .ok()?;
    }
    Some([r.left as f32, r.top as f32, r.right as f32, r.bottom as f32])
}

/// Windows opens the start menu when its key goes up and nothing else was pressed with it.
/// So something is pressed that no program knows.
pub fn keep_the_start_menu_shut() {
    let nobody_knows = VIRTUAL_KEY(0xE8);
    let _ = send(&[
        key(nobody_knows, 0, KEYBD_EVENT_FLAGS(0)),
        key(nobody_knows, 0, KEYEVENTF_KEYUP),
    ]);
}

fn accessible_selection() -> windows::core::Result<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let walker = uia.ControlViewWalker()?;
        let mut element = uia.GetFocusedElement()?;
        // The focused element or one of its parents holds the text.
        for _ in 0..6 {
            if let Ok(raw) = element.GetCurrentPattern(UIA_TextPatternId)
                && let Ok(pattern) = raw.cast::<IUIAutomationTextPattern>()
            {
                let ranges = pattern.GetSelection()?;
                if ranges.Length()? > 0 {
                    let got = ranges.GetElement(0)?.GetText(2000)?.to_string();
                    if !got.trim().is_empty() {
                        return Ok(got.trim().to_string());
                    }
                }
            }
            element = walker.GetParentElement(&element)?;
        }
        Ok(String::new())
    }
}

pub(super) struct Clipboard;
impl Clipboard {
    pub(super) fn try_open() -> Option<Self> {
        unsafe { OpenClipboard(None) }.is_ok().then_some(Self)
    }
    pub(super) fn open() -> Result<Self, String> {
        for _ in 0..80 {
            if let Some(clip) = Self::try_open() {
                return Ok(clip);
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        Err("the clipboard is busy".into())
    }
    /// Is anything at all on it?
    pub(super) fn holds_something(&self) -> bool {
        unsafe { CountClipboardFormats() > 0 }
    }
    pub(super) fn empty(&self) -> Result<(), String> {
        unsafe { EmptyClipboard() }.map_err(text)
    }
    /// Like `write`, but asks clipboard histories and sync tools to look away. What somebody
    /// dictates has no business there, and they would hold the clipboard while they read it.
    pub(super) fn write_quietly(&self, value: &str) -> Result<(), String> {
        self.write(value)?;
        for name in [
            w!("ExcludeClipboardContentFromMonitorProcessing"),
            w!("CanIncludeInClipboardHistory"),
            w!("CanUploadToCloudClipboard"),
        ] {
            unsafe {
                let format = RegisterClipboardFormatW(name);
                if format != 0
                    && let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, 4)
                    && SetClipboardData(format, Some(HANDLE(memory.0))).is_err()
                {
                    let _ = GlobalFree(Some(memory));
                }
            }
        }
        Ok(())
    }
    pub(super) fn read(&self) -> Option<String> {
        unsafe {
            let handle = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
            let memory = HGLOBAL(handle.0);
            let start = GlobalLock(memory) as *const u16;
            if start.is_null() {
                return None;
            }
            let limit = GlobalSize(memory) / 2;
            let len = (0..limit).take_while(|&i| *start.add(i) != 0).count();
            let out = String::from_utf16_lossy(std::slice::from_raw_parts(start, len));
            let _ = GlobalUnlock(memory);
            Some(out)
        }
    }
    pub(super) fn write(&self, value: &str) -> Result<(), String> {
        let wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
        unsafe {
            EmptyClipboard().map_err(text)?;
            let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).map_err(text)?;
            let start = GlobalLock(memory) as *mut u16;
            if start.is_null() {
                let _ = GlobalFree(Some(memory));
                return Err("no memory for the clipboard".into());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), start, wide.len());
            let _ = GlobalUnlock(memory);
            SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0))).map_err(text)?;
        }
        Ok(())
    }
}
impl Drop for Clipboard {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

/// Fallback: press Ctrl+C, read the result, and put the old clipboard back.
fn copied_selection() -> Result<String, String> {
    let old = {
        let clip = Clipboard::open()?;
        let old = clip.read();
        // Never throw away an image or files we could not restore.
        if old.is_none() && unsafe { CountClipboardFormats() } > 0 {
            return Err("the clipboard holds something other than text, so I left it alone".into());
        }
        old
    };
    let before = unsafe { GetClipboardSequenceNumber() };
    chord(VK_CONTROL, VIRTUAL_KEY(b'C' as u16))?;
    let mut changed = false;
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(50));
        changed = unsafe { GetClipboardSequenceNumber() } != before;
        if changed {
            break;
        }
    }
    if !changed {
        return Err("nothing was selected".into());
    }
    let clip = Clipboard::open()?;
    let got = clip.read().unwrap_or_default();
    match old {
        Some(value) => clip.write(&value)?,
        None => unsafe { EmptyClipboard().map_err(text)? },
    }
    Ok(got.trim().to_string())
}

fn key(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    let ki = KEYBDINPUT {
        wVk: vk,
        wScan: scan,
        dwFlags: flags,
        time: 0,
        dwExtraInfo: 0,
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    }
}

pub(super) fn send(inputs: &[INPUT]) -> Result<(), String> {
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) } as usize;
    if sent == inputs.len() {
        Ok(())
    } else {
        Err("Windows blocked the typing".into())
    }
}

/// Presses a shortcut such as Ctrl+V.
///
/// Some apps go on believing that Alt is down after the talk key was let go: they are told
/// by a message that reaches them late, and Ctrl+V arrives as Ctrl+Alt+V, which does nothing.
/// So every other modifier is said to be up first. That happens while Ctrl is down, or a
/// lone Alt would open the app's menu. Ctrl is pressed once more afterwards, because on
/// keyboards with AltGr (the British one too) letting go of the right Alt lets go of Ctrl.
pub fn chord(modifier: VIRTUAL_KEY, vk: VIRTUAL_KEY) -> Result<(), String> {
    let up = KEYEVENTF_KEYUP;
    let none = KEYBD_EVENT_FLAGS(0);
    let mut keys = vec![key(modifier, 0, none)];
    let others = [VK_LMENU, VK_RMENU, VK_LSHIFT, VK_RSHIFT, VK_LWIN, VK_RWIN];
    keys.extend(others.map(|k| key(k, 0, up)));
    keys.extend([
        key(modifier, 0, none),
        key(vk, 0, none),
        key(vk, 0, up),
        key(modifier, 0, up),
    ]);
    send(&keys)
}

/// Types letter by letter. Slow, and some apps drop letters: only for when nothing else can be used.
pub(super) fn typed(value: &str) -> Result<(), String> {
    typed_every(value, 8)
}

pub(super) fn typed_every(value: &str, ms: u64) -> Result<(), String> {
    for unit in value.encode_utf16() {
        let none = VIRTUAL_KEY(0);
        send(&[
            key(none, unit, KEYEVENTF_UNICODE),
            key(none, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
        ])?;
        std::thread::sleep(Duration::from_millis(ms));
    }
    Ok(())
}

/// Plays a WAV file, or ends the one that is playing.
pub fn play(wav: Option<Vec<u8>>) {
    use windows::Win32::Media::Audio::*;
    // Windows reads it while it plays, so it must stay where it is until the next one
    static PLAYING: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    let mut playing = PLAYING.lock().unwrap();
    unsafe {
        let _ = PlaySoundW(windows::core::PCWSTR::null(), None, SND_FLAGS(0));
        *playing = wav.unwrap_or_default();
        if !playing.is_empty() {
            let sound = windows::core::PCWSTR(playing.as_ptr().cast());
            let how = SND_MEMORY | SND_ASYNC | SND_NODEFAULT;
            if !PlaySoundW(sound, None, how).as_bool() {
                crate::logging::note("Windows did not play the voice");
            }
        }
    }
}

/// What is on the screen in this rectangle, as red, green, blue and nothing.
pub fn pixels(x: i32, y: i32, w: i32, h: i32) -> Option<Vec<[u8; 4]>> {
    let mut pixels = vec![[0u8; 4]; (w.max(0) * h.max(0)) as usize];
    if pixels.is_empty() {
        return None;
    }
    let ok = unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(memory, bitmap.into());
        let copied = BitBlt(memory, 0, 0, w, h, Some(screen), x, y, SRCCOPY | CAPTUREBLT);
        SelectObject(memory, old);
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h; // top row first
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let rows = GetDIBits(
            memory,
            bitmap,
            0,
            h as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        copied.is_ok() && rows != 0
    };
    for p in &mut pixels {
        p.swap(0, 2);
    }
    ok.then_some(pixels)
}

/// A picture of the main screen.
pub fn screenshot() -> Result<Screen, String> {
    let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    if w <= 8 || h <= 8 {
        return Err("Windows did not report a screen size".into());
    }
    let mut pixels = pixels(0, 0, w, h).ok_or("Windows would not share the screen")?;
    for p in &mut pixels {
        p[3] = 255;
    }
    Ok(Screen {
        width: w as u32,
        height: h as u32,
        rgba: pixels.into_flattened(),
    })
}

/// Brings the first visible window whose title contains `title_part` to the front.
pub fn focus_window(title_part: &str) -> bool {
    struct Search {
        part: String,
        found: Option<HWND>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            let mut buf = [0u16; 512];
            let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
            let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]).to_lowercase();
            if !search.part.is_empty() && title.contains(&search.part) {
                search.found = Some(hwnd);
                return false.into();
            }
        }
        true.into()
    }
    let mut search = Search {
        part: title_part.to_lowercase(),
        found: None,
    };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&raw mut search as isize));
        if let Some(hwnd) = search.found {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
            return true;
        }
    }
    false
}

/// True when a visible window with `title_part` in its title exists.
pub fn window_exists(title_part: &str) -> bool {
    struct Search {
        part: String,
        found: bool,
    }
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            let mut buf = [0u16; 512];
            let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
            let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]).to_lowercase();
            if !search.part.is_empty() && title.contains(&search.part) {
                search.found = true;
                return false.into();
            }
        }
        true.into()
    }
    let mut search = Search {
        part: title_part.to_lowercase(),
        found: false,
    };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&raw mut search as isize));
    }
    search.found
}

/// A plain message box. Rehearsals run without anybody to close it.
pub fn tell_and_wait(message: &str) {
    if std::env::var_os("BB_AUDIO_FILE").is_some() {
        return;
    }
    let wide: Vec<u16> = message.encode_utf16().chain([0]).collect();
    let text = windows::core::PCWSTR(wide.as_ptr());
    unsafe {
        MessageBoxW(
            None,
            text,
            w!("BackgroundBuddy"),
            MB_OK | MB_ICONINFORMATION,
        )
    };
}

/// The bell that a second start rings. It stays open until the program ends.
static BELL: std::sync::OnceLock<isize> = std::sync::OnceLock::new();

/// Is this the only one running? Two would both hear the talk keys and write everything twice.
/// If there is one already, it is told to show itself.
pub fn first_one() -> bool {
    unsafe {
        let Ok(bell) = CreateEventW(None, false, false, w!("Local\\BackgroundBuddyShow")) else {
            return true;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = SetEvent(bell);
            return false;
        }
        let _ = BELL.set(bell.0 as isize);
        true
    }
}

pub fn when_started_again(show: impl Fn() + Send + 'static) {
    let Some(bell) = BELL.get().copied() else {
        return;
    };
    std::thread::spawn(move || {
        while unsafe { WaitForSingleObject(HANDLE(bell as *mut _), INFINITE) } == WAIT_OBJECT_0 {
            show();
        }
    });
}
