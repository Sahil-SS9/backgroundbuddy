//! `backgroundbuddy --self-check`: says what is ready and what is missing.
//!
//! It writes the same lines to standard output and to `self-check.txt` next to the program,
//! and exits with 1 if something needed for the core experience (a brain, a valid config)
//! is missing. Optional parts (wake phrase, gestures, Cua) only warn.

use crate::bridge::Bridge;
use crate::config::{Config, Pairing};
use std::path::Path;

fn line(out: &mut Vec<String>, level: &str, text: String) {
    let text = text.replace(['\n', '\r'], " ");
    out.push(format!("{level:<4} {text}"));
}

fn missing(dir: &Path, files: &[&str]) -> Vec<String> {
    files
        .iter()
        .filter(|f| !dir.join(f).is_file())
        .map(|f| (*f).to_string())
        .collect()
}

/// The report, line by line, and whether something needed is missing.
pub fn inspect(dir: &Path) -> (Vec<String>, bool) {
    let mut out = Vec::new();
    let mut failed = false;

    line(
        &mut out,
        "OK",
        format!(
            "BackgroundBuddy {} on {} ({})",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            dir.display()
        ),
    );

    // Settings: a broken config must not be mistaken for defaults.
    let cfg_text = std::fs::read_to_string(dir.join("config.json"));
    let cfg = match &cfg_text {
        Ok(text) => match Config::from_text(text) {
            Ok(cfg) => {
                line(&mut out, "OK", "config.json is readable".into());
                cfg
            }
            Err(e) => {
                failed = true;
                line(&mut out, "FAIL", format!("config.json is not valid: {e}"));
                Config::default()
            }
        },
        Err(_) => {
            line(
                &mut out,
                "OK",
                "no config.json yet; defaults are used".into(),
            );
            Config::default()
        }
    };

    // Talk keys.
    match crate::hotkeys::check(&cfg.hotkeys) {
        Ok(()) => line(&mut out, "OK", format!("talk key: {}", cfg.hotkeys.talk)),
        Err(e) => {
            failed = true;
            line(&mut out, "FAIL", format!("talk keys: {e}"));
        }
    }

    // The brain: a direct model or Hermes through the bridge.
    if cfg.brain.direct() {
        line(
            &mut out,
            "OK",
            format!(
                "brain: OpenAI-compatible model “{}” at {}",
                cfg.brain.model, cfg.brain.url
            ),
        );
        let bridge = Bridge::direct(&cfg.brain);
        match bridge.health() {
            Ok(h) if h.ok => line(
                &mut out,
                "OK",
                format!("brain answers at {}", cfg.brain.url),
            ),
            Ok(_) => {
                failed = true;
                line(
                    &mut out,
                    "FAIL",
                    format!("the model at {} did not answer as healthy", cfg.brain.url),
                );
            }
            Err(e) => {
                failed = true;
                line(&mut out, "FAIL", format!("cannot reach the model: {e}"));
            }
        }
    } else {
        match Pairing::load(dir) {
            Ok(pairing) => {
                let bridge = Bridge::new(&pairing.url, &pairing.token);
                match bridge.health() {
                    Ok(h) if h.ok && h.hermes => line(
                        &mut out,
                        "OK",
                        format!(
                            "brain: Hermes through the bridge at {} ({})",
                            pairing.url, h.version
                        ),
                    ),
                    Ok(h) if h.ok => {
                        failed = true;
                        line(
                            &mut out,
                            "FAIL",
                            format!(
                                "the bridge at {} is up, but Hermes is not answering",
                                pairing.url
                            ),
                        );
                    }
                    Ok(_) => {
                        failed = true;
                        line(
                            &mut out,
                            "FAIL",
                            format!("the bridge at {} refused the request", pairing.url),
                        );
                    }
                    Err(e) => {
                        failed = true;
                        line(&mut out, "FAIL", format!("cannot reach the bridge: {e}"));
                    }
                }
            }
            Err(e) => {
                failed = true;
                line(&mut out, "FAIL", format!("brain: {e}"));
                line(
                    &mut out,
                    "NOTE",
                    "Pair with Hermes (put pairing.json next to the program) or set \"brain\" in config.json to an OpenAI-compatible model.".into(),
                );
            }
        }
    }

    // The window needs WebView2Loader.dll on Windows.
    #[cfg(windows)]
    if !dir.join("WebView2Loader.dll").is_file() {
        failed = true;
        line(
            &mut out,
            "FAIL",
            "WebView2Loader.dll is missing next to the program (needed for the window)".into(),
        );
    }

    // The ear: wake phrase and listening without a key.
    let ear_files = {
        #[cfg(windows)]
        {
            vec![
                "ears/vad.onnx",
                "ears/encoder.onnx",
                "ears/decoder.onnx",
                "ears/words.json",
                "ears/onnxruntime.dll",
            ]
        }
        #[cfg(not(windows))]
        {
            vec![
                "ears/vad.onnx",
                "ears/encoder.onnx",
                "ears/decoder.onnx",
                "ears/words.json",
                "ears/libonnxruntime.so",
            ]
        }
    };
    let ear_missing = missing(dir, &ear_files);
    if ear_missing.is_empty() {
        line(
            &mut out,
            "OK",
            "ears: its own ear is installed (wake phrase and always-on)".into(),
        );
    } else {
        line(
            &mut out,
            "WARN",
            format!(
                "ears: missing {} (wake phrase and listening without a key need the folder ears; the key still works)",
                ear_missing.join(", ")
            ),
        );
    }

    // Senses: click sounds, camera gestures and message notices.
    let sense_files = [
        "senses/index.html",
        "senses/hand.task",
        "senses/face.task",
        "senses/audio_wasm_internal.js",
        "senses/audio_wasm_internal.wasm",
        "senses/vision_wasm_internal.js",
        "senses/vision_wasm_internal.wasm",
        "senses/yamnet.tflite",
    ];
    let sense_missing = missing(dir, &sense_files);
    if sense_missing.is_empty() {
        line(
            &mut out,
            "OK",
            "senses: click and clap, camera gestures and message notices are installed".into(),
        );
    } else {
        line(
            &mut out,
            "WARN",
            format!(
                "senses: missing {} (click and clap, camera gestures and message notices need the folder senses; optional)",
                sense_missing.join(", ")
            ),
        );
    }

    // Cua: clicking and typing in apps that stay in the background.
    #[cfg(windows)]
    if dir.join("cua").join("cua-driver.exe").is_file() {
        line(
            &mut out,
            "OK",
            "hands: Cua is installed (clicking and typing in apps)".into(),
        );
    } else {
        line(
            &mut out,
            "WARN",
            "hands: Cua is not installed; clicking and typing in apps need it (optional)".into(),
        )
    }

    (out, failed)
}

/// Runs the self-check, prints it, writes `self-check.txt`, and returns the exit code.
pub fn run(dir: &Path) -> i32 {
    let (lines, failed) = inspect(dir);
    let report = format!("{}\n", lines.join("\n"));
    println!("{report}");
    let _ = std::fs::write(dir.join("self-check.txt"), &report);
    i32::from(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("bb-check-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_fresh_folder_says_what_is_missing() {
        let dir = temp("fresh");
        let (lines, failed) = inspect(&dir);
        assert!(failed, "no brain is a failure");
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("FAIL") && l.contains("brain"))
        );
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("WARN") && l.contains("ears"))
        );
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("WARN") && l.contains("senses"))
        );
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("OK") && l.contains("config.json"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_direct_model_is_checked_without_a_pairing() {
        let dir = temp("direct");
        std::fs::write(
            dir.join("config.json"),
            r#"{"brain":{"kind":"openai","url":"http://127.0.0.1:9/v1","key":"","model":"test-model","stt_model":""}}"#,
        )
        .unwrap();
        let (lines, _failed) = inspect(&dir);
        assert!(lines.iter().any(|l| l.contains("OpenAI-compatible model")));
        assert!(!lines.iter().any(|l| l.contains("pairing.json")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_config_is_a_failure_not_defaults() {
        let dir = temp("broken");
        std::fs::write(dir.join("config.json"), "{not json").unwrap();
        let (lines, failed) = inspect(&dir);
        assert!(failed);
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("FAIL") && l.contains("config.json"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
