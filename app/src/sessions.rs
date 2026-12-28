//! Coding sessions: recognising what was asked for by voice, the session list, and
//! the command lines used to open a terminal with a coding agent.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub enum SessionIntent {
    List,
    Focus(String),
}

/// Understands the two spoken session requests. Anything else is left for Hermes.
pub fn match_intent(text: &str) -> Option<SessionIntent> {
    let t = text.trim().trim_end_matches(['?', '.', '!']).to_lowercase();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if !t.contains("session") {
        return None;
    }
    // "list sessions", "show my sessions"
    if t.starts_with("list ") || t.starts_with("show ") {
        return Some(SessionIntent::List);
    }
    // "which sessions are open", "what sessions are running"
    if t.starts_with("which ") || t.starts_with("what ") || t.starts_with("how many ") {
        let asking = ["open", "running", "active", "have", "exist", "started"];
        if asking.iter().any(|w| t.contains(w)) {
            return Some(SessionIntent::List);
        }
        return None;
    }
    // "open the paste password session", "switch to the login bug session"
    let prefixes = [
        "open the ",
        "switch to the ",
        "focus the ",
        "focus ",
        "open ",
        "switch to ",
        "go to the ",
        "bring up the ",
    ];
    for prefix in prefixes {
        if let Some(rest) = t.strip_prefix(prefix) {
            let name = rest
                .trim()
                .strip_suffix(" session")
                .or_else(|| rest.trim().strip_suffix(" terminal"))
                .unwrap_or(rest)
                .trim();
            if !name.is_empty() && name.split(' ').count() <= 8 {
                return Some(SessionIntent::Focus(name.to_string()));
            }
        }
    }
    None
}

/// A safe directory and branch name from a spoken session name.
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            gap = false;
        } else if !gap && !out.is_empty() {
            out.push('-');
            gap = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// The window title that marks a session's terminal.
pub fn title_for(name: &str) -> String {
    format!("BackgroundBuddy: {name}")
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionRecord {
    pub name: String,
    pub title: String,
    pub path: String,
    #[serde(default)]
    pub pid: Option<u32>,
    #[serde(default)]
    pub started: u64,
}

pub fn load_records(file: &Path) -> Vec<SessionRecord> {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn save_records(file: &Path, records: &[SessionRecord]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(records).map_err(|e| e.to_string())?;
    std::fs::write(file, text).map_err(|e| format!("{}: {e}", file.display()))
}

/// The first terminal found for a Linux desktop, in order of preference.
#[cfg_attr(windows, allow(dead_code))]
pub fn pick_linux_terminal(configured: &str, exists: &dyn Fn(&str) -> bool) -> Option<String> {
    if !configured.trim().is_empty() {
        return Some(configured.trim().to_string());
    }
    ["foot", "kitty", "alacritty", "wezterm", "xterm"]
        .into_iter()
        .find(|t| exists(t))
        .map(str::to_string)
}

/// Command line for a Linux terminal: program, then its arguments.
#[cfg_attr(windows, allow(dead_code))]
pub fn linux_terminal_command(
    terminal: &str,
    dir: &Path,
    title: &str,
    agent: &[String],
    message: &str,
) -> (String, Vec<String>) {
    let dir = dir.display().to_string();
    let mut run: Vec<String> = agent.to_vec();
    if !message.trim().is_empty() {
        run.push(message.to_string());
    }
    let mut args: Vec<String> = match terminal {
        "foot" => vec![
            "--working-directory".into(),
            dir,
            "--title".into(),
            title.into(),
            "--".into(),
        ],
        "kitty" => vec![
            "--directory".into(),
            dir,
            "--title".into(),
            title.into(),
            "--".into(),
        ],
        "alacritty" => vec![
            "--working-directory".into(),
            dir,
            "--title".into(),
            title.into(),
            "-e".into(),
        ],
        "wezterm" => vec!["start".into(), "--cwd".into(), dir, "--".into()],
        _ => vec!["-T".into(), title.into(), "-e".into()],
    };
    args.extend(run);
    (terminal.to_string(), args)
}

/// A PowerShell single-quoted literal: everything inside is literal, `'` is doubled.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn ps_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Command for Windows: a PowerShell console that changes into the session folder, sets the
/// window title, reads the first message from a file and runs the coding agent with it.
///
/// The message is deliberately NOT part of any command line: cmd.exe expands `%`, and a `"`
/// in a dictated message would end the quoting. A PowerShell single-quoted string is literal
/// but still cannot carry a `"` safely through the process command line, so the title loses
/// its `"`s too.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn windows_launch_command(
    dir: &Path,
    title: &str,
    agent: &[String],
    message_file: Option<&Path>,
) -> (String, Vec<String>) {
    let clean_title: String = title
        .chars()
        .map(|c| {
            if c == '"' {
                '\''
            } else if c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut script = format!(
        "Set-Location -LiteralPath {}; $Host.UI.RawUI.WindowTitle = {}",
        ps_quote(&dir.display().to_string()),
        ps_quote(&clean_title)
    );
    if let Some(file) = message_file {
        script.push_str(&format!(
            "; $m = (Get-Content -Raw -Encoding UTF8 -LiteralPath {}).TrimEnd()",
            ps_quote(&file.display().to_string())
        ));
    }
    let mut call = format!(
        "& {}",
        ps_quote(agent.first().map(String::as_str).unwrap_or("hermes"))
    );
    for arg in &agent[1..] {
        call.push(' ');
        call.push_str(&ps_quote(arg));
    }
    if message_file.is_some() {
        call.push_str(" $m");
    }
    script.push_str("; ");
    script.push_str(&call);
    (
        "powershell.exe".into(),
        vec![
            "-NoProfile".into(),
            "-NoExit".into(),
            "-Command".into(),
            script,
        ],
    )
}

/// Where a worktree for a session should live.
pub fn worktree_dir(base: &Path, slug: &str) -> PathBuf {
    base.join("sessions").join(slug)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_a_request_to_list_sessions() {
        for phrase in [
            "which sessions are open?",
            "what sessions are running",
            "list my sessions",
            "List sessions.",
            "show me the sessions",
        ] {
            assert_eq!(match_intent(phrase), Some(SessionIntent::List), "{phrase}");
        }
    }

    #[test]
    fn recognises_a_request_to_open_a_named_session() {
        assert_eq!(
            match_intent("open the paste password session"),
            Some(SessionIntent::Focus("paste password".into()))
        );
        assert_eq!(
            match_intent("switch to the login bug session."),
            Some(SessionIntent::Focus("login bug".into()))
        );
        assert_eq!(
            match_intent("focus the billing session"),
            Some(SessionIntent::Focus("billing".into()))
        );
    }

    #[test]
    fn other_speech_is_left_for_hermes() {
        assert_eq!(match_intent("send Jordan the launch deck"), None);
        assert_eq!(
            match_intent("tell me about session handling in rails"),
            None
        );
        assert_eq!(match_intent("what is the session timeout?"), None);
        assert_eq!(match_intent("open the calendar"), None);
    }

    #[test]
    fn slugs_are_safe_folder_names() {
        assert_eq!(slugify("Fix login bug"), "fix-login-bug");
        assert_eq!(slugify("  Login / Signup  loop!! "), "login-signup-loop");
        assert_eq!(slugify("???"), "");
    }

    #[test]
    fn linux_terminal_arguments_put_the_message_last() {
        let agent = vec!["hermes".to_string()];
        let (program, args) = linux_terminal_command(
            "foot",
            Path::new("/code/app"),
            "BackgroundBuddy: fix login",
            &agent,
            "fix the login loop",
        );
        assert_eq!(program, "foot");
        assert_eq!(
            args,
            vec![
                "--working-directory",
                "/code/app",
                "--title",
                "BackgroundBuddy: fix login",
                "--",
                "hermes",
                "fix the login loop"
            ]
        );
    }

    #[test]
    fn windows_launch_keeps_the_message_out_of_the_command_line() {
        let file = Path::new(r"C:\Users\Sam\BackgroundBuddy\messages\fix-login.txt");
        let (program, args) = windows_launch_command(
            Path::new(r"C:\code\my app"),
            "BackgroundBuddy: O'Brien's \"fix\"",
            &["hermes".to_string(), "--profile".to_string()],
            Some(file),
        );
        assert_eq!(program, "powershell.exe");
        assert_eq!(&args[..3], ["-NoProfile", "-NoExit", "-Command"]);
        let script = &args[3];
        assert!(
            !script.contains('"'),
            "no double quotes may reach the PowerShell command line"
        );
        assert!(script.starts_with(r"Set-Location -LiteralPath 'C:\code\my app'"));
        // a double quote in the title becomes a single quote; every single quote is doubled
        assert!(
            script.contains("$Host.UI.RawUI.WindowTitle = 'BackgroundBuddy: O''Brien''s ''fix'''")
        );
        assert!(script.contains(
            r"Get-Content -Raw -Encoding UTF8 -LiteralPath 'C:\Users\Sam\BackgroundBuddy\messages\fix-login.txt'"
        ));
        assert!(script.ends_with("& 'hermes' '--profile' $m"));
    }

    #[test]
    fn windows_launch_without_a_message_has_no_file_read() {
        let (_, args) = windows_launch_command(
            Path::new(r"C:\repo"),
            "BackgroundBuddy: x",
            &["hermes".to_string()],
            None,
        );
        let script = &args[3];
        assert!(!script.contains("Get-Content"));
        assert!(script.ends_with("& 'hermes'"));
    }

    #[test]
    fn terminal_choice_prefers_foot_then_others() {
        assert_eq!(
            pick_linux_terminal("", &|t| t == "kitty"),
            Some("kitty".to_string())
        );
        assert_eq!(
            pick_linux_terminal("alacritty", &|_| false),
            Some("alacritty".to_string())
        );
        assert!(pick_linux_terminal("", &|_| false).is_none());
    }
}
