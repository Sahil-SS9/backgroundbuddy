//! Windows: what is needed in the background. Notifications of other apps, whether somebody is in
//! a call, and starting with Windows.

use crate::notices::Notice;
use windows::UI::Notifications::KnownNotificationBindings;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus as Status,
};
use windows::UI::Notifications::NotificationKinds;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, PCWSTR, w};

/// May this program read the notifications of others? It only looks: nothing is read, and nobody
/// is asked.
pub fn notifications_allowed() -> String {
    match UserNotificationListener::Current().and_then(|l| l.GetAccessStatus()) {
        Ok(Status::Allowed) => "allowed".into(),
        Ok(Status::Denied) => "denied".into(),
        Ok(_) => "not asked yet".into(),
        Err(e) => format!("not possible here ({:#x})", e.code().0),
    }
}

/// Everything that Windows shows in its notification centre right now.
pub fn notices() -> Result<Vec<Notice>, String> {
    let odd =
        |e: windows::core::Error| format!("Windows did not hand them over ({:#x})", e.code().0);
    let listener = UserNotificationListener::Current().map_err(odd)?;
    let mut status = listener.GetAccessStatus().map_err(odd)?;
    if status == Status::Unspecified {
        status = listener
            .RequestAccessAsync()
            .and_then(|asked| asked.join())
            .map_err(odd)?;
    }
    if status != Status::Allowed {
        return Err(
            "Windows does not let me read notifications. You can allow it in Settings, \
                    Privacy & security, Notifications"
                .into(),
        );
    }
    let list = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .and_then(|asked| asked.join())
        .map_err(odd)?;
    let generic = KnownNotificationBindings::ToastGeneric().map_err(odd)?;
    let mut out = Vec::new();
    for one in list {
        // one that cannot be read is no reason to miss the others
        let read = || -> windows::core::Result<Notice> {
            let texts = one
                .Notification()?
                .Visual()?
                .GetBinding(&generic)?
                .GetTextElements()?;
            let mut texts = texts.into_iter().filter_map(|t| t.Text().ok());
            let title = texts.next().unwrap_or_default().to_string_lossy();
            let body: Vec<String> = texts.map(|t| t.to_string_lossy()).collect();
            // counted in 100 ns since 1601
            let when = one.CreationTime()?.UniversalTime / 10_000_000 - 11_644_473_600;
            Ok(Notice {
                id: one.Id()?,
                app: one
                    .AppInfo()
                    .and_then(|a| a.DisplayInfo())
                    .and_then(|d| d.DisplayName())
                    .map_or_else(|_| String::new(), |n| n.to_string_lossy()),
                title,
                body: body.join("\n"),
                when: when.max(0) as u64,
            })
        };
        if let Ok(notice) = read()
            && notice.app != "BackgroundBuddy"
        {
            out.push(notice);
        }
    }
    out.sort_by_key(|n| n.when);
    Ok(out)
}

/// Is another program using the microphone? Windows writes that down for its own little sign:
/// a program that has started and not stopped is still at it.
pub fn somebody_else_listens() -> bool {
    const BASE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
    let me = std::env::current_exe()
        .map(|p| p.to_string_lossy().replace('\\', "#").to_lowercase())
        .unwrap_or_default();
    [BASE.to_string(), format!(r"{BASE}\NonPackaged")]
        .iter()
        .any(|place| {
            keys(place)
                .into_iter()
                .filter(|name| name != "NonPackaged" && name.to_lowercase() != me)
                .any(|name| number(&format!(r"{place}\{name}"), "LastUsedTimeStop") == Some(0))
        })
}

fn keys(place: &str) -> Vec<String> {
    let mut key = HKEY::default();
    let mut found = Vec::new();
    unsafe {
        let place = HSTRING::from(place);
        if RegOpenKeyExW(HKEY_CURRENT_USER, &place, None, KEY_READ, &mut key) != ERROR_SUCCESS {
            return found;
        }
        for i in 0..500 {
            let mut name = [0u16; 512];
            let mut length = name.len() as u32;
            let text = Some(windows::core::PWSTR(name.as_mut_ptr()));
            if RegEnumKeyExW(key, i, text, &mut length, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            found.push(String::from_utf16_lossy(&name[..length as usize]));
        }
        let _ = RegCloseKey(key);
    }
    found
}

fn number(place: &str, name: &str) -> Option<u64> {
    let (mut value, mut size) = (0u64, 8u32);
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(place),
            &HSTRING::from(name),
            RRF_RT_REG_QWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    (read == ERROR_SUCCESS).then_some(value)
}

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("BackgroundBuddy");

/// Does it start together with Windows?
pub fn starts_with_windows() -> bool {
    let kind = RRF_RT_REG_SZ;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, kind, None, None, None) == ERROR_SUCCESS }
}

pub fn start_with_windows(on: bool) -> Result<(), String> {
    let done = unsafe {
        if on {
            let program = std::env::current_exe().map_err(|e| e.to_string())?;
            let line = format!("\"{}\" --hidden", program.display());
            let wide: Vec<u16> = line.encode_utf16().chain([0]).collect();
            let size = (wide.len() * 2) as u32;
            let text = Some(wide.as_ptr().cast());
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, text, size)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME)
        }
    };
    if done == ERROR_SUCCESS && starts_with_windows() == on {
        Ok(())
    } else {
        Err(format!("Windows did not take it (code {})", done.0))
    }
}
