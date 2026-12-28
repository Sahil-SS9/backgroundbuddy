//! Linux: Hyprland/wlroots (Wayland) first, with X11 fallbacks.
//! Selected text comes from the Wayland primary selection (`wl-paste --primary`).
use super::paste::Landed;
use crate::backend::Screen;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

struct Output {
    ok: bool,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn temp_file(tag: &str) -> PathBuf {
    let mut name = std::env::temp_dir();
    name.push(format!(
        "backgroundbuddy-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    name
}

/// Runs a command, collecting output through files (safe for large output) and
/// killing it after `millis`. Returns None when the program is missing or timed out.
fn run(program: &str, args: &[&str], millis: u64) -> Option<Output> {
    let out = temp_file("out");
    let err = temp_file("err");
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(std::fs::File::create(&out).ok()?)
        .stderr(std::fs::File::create(&err).ok()?)
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(_) => {
            let _ = std::fs::remove_file(&out);
            let _ = std::fs::remove_file(&err);
            return None;
        }
    };
    let deadline = Instant::now() + Duration::from_millis(millis);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(_) => break None,
        }
    };
    let stdout = std::fs::read(&out).unwrap_or_default();
    let stderr = std::fs::read(&err).unwrap_or_default();
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&err);
    status.map(|s| Output {
        ok: s.success(),
        stdout,
        stderr,
    })
}

fn text_of(out: &Option<Output>) -> String {
    out.as_ref()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

pub fn active_window_title() -> String {
    if let Some(out) = run("hyprctl", &["activewindow", "-j"], 1500)
        && out.ok
    {
        let raw = String::from_utf8_lossy(&out.stdout);
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw)
            && let Some(title) = value["title"].as_str()
        {
            return title.to_string();
        }
    }
    let x = text_of(&run("xdotool", &["getactivewindow", "getwindowname"], 1500));
    if !x.is_empty() {
        return x;
    }
    String::new()
}

/// The window in front, as something that no other open window has.
pub fn active_window() -> String {
    if let Some(out) = run("hyprctl", &["activewindow", "-j"], 1500)
        && out.ok
        && let Ok(value) = serde_json::from_slice::<serde_json::Value>(&out.stdout)
        && let Some(address) = value["address"].as_str()
    {
        return address.to_string();
    }
    text_of(&run("xdotool", &["getactivewindow"], 1500))
}

/// Is that window still in front? Unknown counts as yes: nothing speaks against it.
pub fn still_in(window: &str) -> bool {
    let now = active_window();
    window.is_empty() || now.is_empty() || now == window
}

pub fn copy_text(value: &str) -> Result<(), String> {
    match run("wl-copy", &["--", value], 3000) {
        Some(out) if out.ok => Ok(()),
        _ => Err("wl-copy is not installed (needed for the clipboard)".into()),
    }
}

/// Is Ctrl, Alt, Shift or Super down right now? Wayland tells no program, so this is
/// what our own keyboard listener saw last.
pub fn modifiers_down() -> bool {
    crate::platform::MODIFIERS_SEEN.load(std::sync::atomic::Ordering::Relaxed)
}

/// The primary selection (what was highlighted with the mouse).
pub fn selected_text() -> Result<String, String> {
    if let Some(out) = run("wl-paste", &["--primary", "--no-newline"], 1500)
        && out.ok
    {
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !text.is_empty() {
            return Ok(text);
        }
    }
    if let Some(out) = run("xclip", &["-o", "-selection", "primary"], 1500)
        && out.ok
    {
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !text.is_empty() {
            return Ok(text);
        }
    }
    Err("nothing is selected".into())
}

/// Types text with the virtual keyboard (replaces a selection if one is active). Wayland
/// tells nobody what stands in another app, so this can neither join nor check.
pub fn type_text(text: &str, _join: bool) -> Result<Landed, String> {
    let out = run("wtype", &["--", text], 60_000)
        .ok_or_else(|| "wtype is not installed (needed to type into other apps)".to_string())?;
    if out.ok {
        Ok(Landed::Unchecked)
    } else {
        Err(format!(
            "wtype failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

/// A picture of the main screen, via grim on Wayland or ImageMagick on X11.
pub fn screenshot() -> Result<Screen, String> {
    let mut png: Vec<u8> = Vec::new();
    if let Some(out) = run("grim", &["-"], 8000)
        && out.ok
        && out.stdout.starts_with(&[0x89, b'P', b'N', b'G'])
    {
        png = out.stdout;
    }
    if png.is_empty()
        && let Some(out) = run("import", &["-window", "root", "png:-"], 8000)
        && out.ok
        && out.stdout.starts_with(&[0x89, b'P', b'N', b'G'])
    {
        png = out.stdout;
    }
    if png.is_empty() {
        return Err(
            "no screenshot tool worked (install grim on Wayland or ImageMagick on X11)".into(),
        );
    }
    let image = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .map_err(|e| format!("could not read the screenshot: {e}"))?
        .to_rgba8();
    Ok(Screen {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
    })
}

/// Brings a window whose title contains `title_part` to the front.
pub fn focus_window(title_part: &str) -> bool {
    if title_part.is_empty() {
        return false;
    }
    if let Some(out) = run(
        "hyprctl",
        &["dispatch", "focuswindow", &format!("title:{title_part}")],
        1500,
    ) && out.ok
        && !String::from_utf8_lossy(&out.stdout)
            .to_lowercase()
            .contains("no window")
    {
        return true;
    }
    if let Some(out) = run("wmctrl", &["-a", title_part], 1500) {
        return out.ok;
    }
    false
}

/// True when a window whose title contains `title_part` exists.
pub fn window_exists(title_part: &str) -> bool {
    if title_part.is_empty() {
        return false;
    }
    if let Some(out) = run("hyprctl", &["clients", "-j"], 1500)
        && out.ok
        && let Ok(clients) =
            serde_json::from_str::<serde_json::Value>(&String::from_utf8_lossy(&out.stdout))
        && let Some(list) = clients.as_array()
    {
        let part = title_part.to_lowercase();
        return list.iter().any(|c| {
            c["title"]
                .as_str()
                .map(|t| t.to_lowercase().contains(&part))
                .unwrap_or(false)
        });
    }
    if let Some(out) = run("wmctrl", &["-l"], 1500) {
        return String::from_utf8_lossy(&out.stdout)
            .to_lowercase()
            .lines()
            .any(|line| line.contains(&title_part.to_lowercase()));
    }
    false
}

/// Wayland tells no program where the cursor of another one is.
pub fn place() -> crate::router::Place {
    crate::router::Place::default()
}

pub fn front_window() -> Option<[f32; 4]> {
    let out = run("hyprctl", &["activewindow", "-j"], 1500)?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let n = |key: &str, i: usize| v[key][i].as_f64().map(|n| n as f32);
    let (x, y, w, h) = (n("at", 0)?, n("at", 1)?, n("size", 0)?, n("size", 1)?);
    Some([x, y, x + w, y + h])
}

pub fn keep_the_start_menu_shut() {}

pub fn perform(step: &crate::shortcuts::Step) -> Result<(), String> {
    Err(format!("on Linux I cannot {} yet", step.words()))
}

pub fn window_ids(_window: &str) -> Result<(u32, u64), String> {
    Err("On Linux I cannot use other windows yet".into())
}

pub fn settle_in(_before: &str) {
    std::thread::sleep(Duration::from_millis(1500));
}

pub fn notifications_allowed() -> String {
    "not built for Linux yet".into()
}

pub fn notices() -> Result<Vec<crate::notices::Notice>, String> {
    Err("On Linux I cannot read notifications yet".into())
}

pub fn somebody_else_listens() -> bool {
    false
}

pub fn starts_with_windows() -> bool {
    false
}

pub fn start_with_windows(_on: bool) -> Result<(), String> {
    Err("This is not built for Linux yet".into())
}

/// The name of an app and the file that describes it, for everything in the menu.
fn installed() -> Vec<(String, String)> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut apps = Vec::new();
    for folder in [
        format!("{home}/.local/share/applications"),
        "/usr/share/applications".into(),
    ] {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let value = |key: &str| text.lines().find_map(|l| l.strip_prefix(key));
            if value("NoDisplay=").is_some_and(|v| v.trim() == "true") {
                continue;
            }
            if let (Some(name), Some(id)) = (value("Name="), path.file_stem()) {
                apps.push((name.trim().into(), id.to_string_lossy().into_owned()));
            }
        }
    }
    apps
}

pub fn open_app(name: &str) -> Result<Option<String>, String> {
    let mut apps = installed();
    let Some(found) = crate::local::pick(name, apps.iter().map(|(n, _)| n.as_str())) else {
        return Ok(None);
    };
    let (name, id) = apps.swap_remove(found);
    match run("gtk-launch", &[&id], 5000) {
        Some(out) if out.ok => Ok(Some(name)),
        _ => Err(format!("{name} could not be started")),
    }
}

pub fn open_site(address: &str) -> Result<(), String> {
    match run("xdg-open", &[address], 5000) {
        Some(out) if out.ok => Ok(()),
        _ => Err("no browser could be started".into()),
    }
}

pub fn let_go() {}

/// Plays a WAV file, or ends the one that is playing.
pub fn play(wav: Option<Vec<u8>>) {
    static PLAYER: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);
    let mut player = PLAYER.lock().unwrap();
    if let Some(mut old) = player.take() {
        let _ = old.kill();
        let _ = old.wait();
    }
    if cfg!(test) {
        return;
    }
    let Some(wav) = wav else { return };
    let child = Command::new("aplay")
        .arg("-q")
        .stdin(Stdio::piped())
        .spawn();
    if let Ok(mut child) = child {
        if let Some(mut to) = child.stdin.take() {
            std::thread::spawn(move || {
                let _ = std::io::Write::write_all(&mut to, &wav);
            });
        }
        *player = Some(child);
    }
}

/// There is no message box that every Linux desktop has, but nearly all show notifications.
pub fn tell_and_wait(message: &str) {
    let _ = run("notify-send", &["BackgroundBuddy", message], 3000);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_program_is_not_an_error() {
        assert!(run("backgroundbuddy-no-such-program", &[], 500).is_none());
    }

    #[test]
    fn a_command_that_hangs_is_killed() {
        let start = Instant::now();
        assert!(run("sleep", &["10"], 200).is_none());
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn output_is_captured() {
        let out = run("echo", &["hello"], 1000).unwrap();
        assert!(out.ok);
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "hello");
    }
}
