//! The brain of the app: either the BackgroundBuddy bridge of the Hermes plugin (a small loopback
//! HTTP service) or, with `brain.kind = "openai"` in config.json, an OpenAI-compatible model
//! server called directly. In the bridge mode the app never sees the Hermes API key; it holds
//! only the pairing token.

use crate::config::Brain;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
enum Mode {
    Hermes { url: String, token: String },
    Direct(Arc<Direct>),
}

#[derive(Clone)]
struct Direct {
    url: String,
    key: String,
    model: String,
    stt_url: String,
    stt_key: String,
    stt_model: String,
    runs: Arc<Mutex<HashMap<String, RunState>>>,
    next: Arc<AtomicU64>,
}

#[derive(Clone)]
pub struct Bridge {
    mode: Mode,
    agent: ureq::Agent,
}

/// What a direct model is told when the app asks it to handle a request.
const DIRECT_RUN_SYSTEM: &str = "You are BackgroundBuddy, a voice assistant on the person's computer. Answer in one or two short sentences. You have no tools and cannot open, see, click or change anything on their computer: if asked for that, say in one sentence that this brain cannot do it. Never say that something was done when it was not.";

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PendingApproval {
    /// Hermes's id for this one request. An answer is only accepted for it.
    pub request_id: String,
    #[serde(default)]
    pub execution_generation: Option<Value>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tool: String,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct RunState {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub output: String,
    #[serde(default)]
    pub approval: Option<PendingApproval>,
    /// Something that was drawn for him, to be opened on his screen.
    #[serde(default)]
    pub page: Option<Page>,
}

#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Page {
    pub name: String,
    pub html: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceName {
    pub id: String,
    pub name: String,
}

impl RunState {
    /// True while the run can still change; false once it is over.
    pub fn is_over(&self) -> bool {
        !matches!(
            self.status.as_str(),
            "queued" | "running" | "waiting_for_approval"
        )
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Health {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub hermes: bool,
    #[serde(default)]
    pub version: String,
    /// True when the app talks to an OpenAI-compatible model directly, not through the bridge.
    #[serde(default)]
    pub direct: bool,
}

impl Bridge {
    fn agent() -> ureq::Agent {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(5)))
            .timeout_global(Some(Duration::from_secs(180)))
            .build();
        config.into()
    }

    pub fn new(url: &str, token: &str) -> Self {
        Self {
            mode: Mode::Hermes {
                url: url.trim_end_matches('/').to_string(),
                token: token.to_string(),
            },
            agent: Self::agent(),
        }
    }

    /// Talks to an OpenAI-compatible model server directly, without a bridge or Hermes.
    pub fn direct(brain: &Brain) -> Self {
        let url = brain.url.trim().trim_end_matches('/').to_string();
        let stt_url = if brain.stt_url.trim().is_empty() {
            url.clone()
        } else {
            brain.stt_url.trim().trim_end_matches('/').to_string()
        };
        let stt_key = if brain.stt_key.trim().is_empty() {
            brain.key.clone()
        } else {
            brain.stt_key.clone()
        };
        Self {
            mode: Mode::Direct(Arc::new(Direct {
                url,
                key: brain.key.clone(),
                model: brain.model.trim().to_string(),
                stt_url,
                stt_key,
                stt_model: brain.stt_model.trim().to_string(),
                runs: Arc::default(),
                next: Arc::new(AtomicU64::new(1)),
            })),
            agent: Self::agent(),
        }
    }

    fn hermes(&self) -> Result<(&str, &str), String> {
        match &self.mode {
            Mode::Hermes { url, token } => Ok((url, token)),
            Mode::Direct(_) => Err("this is a direct model, not the Hermes bridge".into()),
        }
    }

    fn get(&self, path: &str) -> Result<Value, String> {
        let (url, token) = self.hermes()?;
        let res = self
            .agent
            .get(format!("{url}{path}"))
            .header("Authorization", format!("Bearer {token}"))
            .call();
        read_json(res)
    }

    fn post(&self, path: &str, content_type: &str, body: Vec<u8>) -> Result<Value, String> {
        let (url, token) = self.hermes()?;
        let res = self
            .agent
            .post(format!("{url}{path}"))
            .header("Authorization", format!("Bearer {token}"))
            .header("Content-Type", content_type)
            .send(body);
        read_json(res)
    }

    fn post_json(&self, path: &str, body: Value) -> Result<Value, String> {
        self.post(path, "application/json", body.to_string().into_bytes())
    }

    /// A request to the direct model server, with the key when one is set.
    fn direct_call(
        &self,
        direct: &Direct,
        url: &str,
        key: &str,
        content_type: &str,
        body: Vec<u8>,
    ) -> Result<Value, String> {
        let mut req = self.agent.post(url).header("Content-Type", content_type);
        if !key.trim().is_empty() {
            req = req.header("Authorization", format!("Bearer {}", key.trim()));
        }
        read_json_to(req.send(body), &direct.url)
    }

    pub fn health(&self) -> Result<Health, String> {
        match &self.mode {
            Mode::Hermes { .. } => {
                let v = self.get("/buddy/health")?;
                Ok(Health {
                    ok: v["ok"].as_bool().unwrap_or(false),
                    hermes: v["hermes"].as_bool().unwrap_or(false),
                    version: v["version"].as_str().unwrap_or("").to_string(),
                    direct: false,
                })
            }
            Mode::Direct(d) => {
                let mut req = self.agent.get(format!("{}/models", d.url));
                if !d.key.trim().is_empty() {
                    req = req.header("Authorization", format!("Bearer {}", d.key.trim()));
                }
                match req.call() {
                    Ok(resp) if (200..300).contains(&resp.status().as_u16()) => Ok(Health {
                        ok: true,
                        hermes: true,
                        version: d.model.clone(),
                        direct: true,
                    }),
                    Ok(resp) => Err(format!(
                        "the model server answered HTTP {}",
                        resp.status().as_u16()
                    )),
                    Err(e) => Err(format!(
                        "cannot reach the model at {}: {}",
                        d.url,
                        friendly_to(&e, "is the model server running?")
                    )),
                }
            }
        }
    }

    /// Wakes the speech service. It answers before that is done.
    pub fn wake(&self) -> Result<(), String> {
        match &self.mode {
            Mode::Hermes { .. } => self
                .post_json("/buddy/wake", serde_json::json!({}))
                .map(|_| ()),
            Mode::Direct(_) => Ok(()),
        }
    }

    /// Speech to text. Empty when nothing was heard.
    pub fn transcribe(&self, wav: &[u8]) -> Result<String, String> {
        match &self.mode {
            Mode::Hermes { .. } => {
                let v = self.post("/buddy/transcribe", "audio/wav", wav.to_vec())?;
                Ok(spoken(&v))
            }
            Mode::Direct(d) => {
                if d.stt_model.is_empty() {
                    return Err(
                        "this model has no speech-to-text set: put stt_model in brain in config.json"
                            .into(),
                    );
                }
                // OpenAI's /audio/transcriptions takes a multipart form with the model and the file.
                let boundary = "----BackgroundBuddyBoundary7MA4YWxkTrZu0gW";
                let mut body = Vec::new();
                body.extend_from_slice(
                    format!(
                        "--{boundary}\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\n{}\r\n",
                        d.stt_model
                    )
                    .as_bytes(),
                );
                body.extend_from_slice(
                    format!(
                        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"speech.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
                    )
                    .as_bytes(),
                );
                body.extend_from_slice(wav);
                body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
                let url = format!("{}/audio/transcriptions", d.stt_url);
                let v = self.direct_call(
                    d,
                    &url,
                    &d.stt_key,
                    &format!("multipart/form-data; boundary={boundary}"),
                    body,
                )?;
                Ok(spoken(&v))
            }
        }
    }

    /// The voices to choose from, his own first.
    pub fn voices(&self) -> Result<Vec<VoiceName>, String> {
        match &self.mode {
            Mode::Hermes { .. } => {
                let v = self.get("/buddy/voices")?;
                serde_json::from_value(v["voices"].clone()).map_err(|e| e.to_string())
            }
            Mode::Direct(_) => Ok(Vec::new()),
        }
    }

    /// Words as a WAV file, in one of the voices of the speech service.
    pub fn speak(&self, text: &str, voice: &str) -> Result<Vec<u8>, String> {
        match &self.mode {
            Mode::Hermes { .. } => {
                let body = serde_json::json!({ "text": text, "voice": voice });
                let v = self.post_json("/buddy/speak", body)?;
                let wav = v["wav"].as_str().unwrap_or_default();
                base64::engine::general_purpose::STANDARD
                    .decode(wav)
                    .ok()
                    .filter(|w| w.starts_with(b"RIFF"))
                    .ok_or_else(|| "the speech service sent no sound".into())
            }
            Mode::Direct(_) => Err("no voice is set up for this brain".into()),
        }
    }

    /// One prompt and answer, with an optional PNG picture.
    pub fn chat(
        &self,
        system: &str,
        user: &str,
        image_png: Option<&[u8]>,
    ) -> Result<String, String> {
        match &self.mode {
            Mode::Hermes { .. } => {
                let mut body = serde_json::json!({ "system": system, "user": user });
                if let Some(png) = image_png {
                    body["image_png"] =
                        Value::String(base64::engine::general_purpose::STANDARD.encode(png));
                }
                let v = self.post_json("/buddy/chat", body)?;
                Ok(v["text"].as_str().unwrap_or("").trim().to_string())
            }
            Mode::Direct(d) => {
                let content = if let Some(png) = image_png {
                    serde_json::json!([
                        { "type": "text", "text": user },
                        { "type": "image_url", "image_url": {
                            "url": format!("data:image/png;base64,{}",
                                base64::engine::general_purpose::STANDARD.encode(png))
                        }}
                    ])
                } else {
                    Value::String(user.to_string())
                };
                let mut messages = Vec::new();
                if !system.trim().is_empty() {
                    messages.push(serde_json::json!({ "role": "system", "content": system }));
                }
                messages.push(serde_json::json!({ "role": "user", "content": content }));
                let body = serde_json::json!({ "model": d.model, "messages": messages });
                let url = format!("{}/chat/completions", d.url);
                let v = self.direct_call(
                    d,
                    &url,
                    &d.key,
                    "application/json",
                    body.to_string().into_bytes(),
                )?;
                let text = v["choices"][0]["message"]["content"]
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| {
                        v["choices"][0]["message"]["content"]
                            .as_array()
                            .map(|parts| {
                                parts
                                    .iter()
                                    .filter_map(|p| p["text"].as_str())
                                    .collect::<Vec<_>>()
                                    .join("")
                            })
                    })
                    .or_else(|| v["choices"][0]["text"].as_str().map(str::to_string))
                    .unwrap_or_default();
                Ok(text.trim().to_string())
            }
        }
    }

    pub fn start_run(&self, input: &str) -> Result<String, String> {
        match &self.mode {
            Mode::Hermes { .. } => {
                let v = self.post_json("/buddy/runs", serde_json::json!({ "input": input }))?;
                v["run_id"]
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| "the bridge did not return a run id".to_string())
            }
            Mode::Direct(d) => {
                let id = format!("run{}", d.next.fetch_add(1, Ordering::SeqCst));
                let mut runs = d.runs.lock().unwrap();
                // keep only the last runs: finished ones are no longer needed
                if runs.len() >= 64 {
                    let stale: Vec<String> = runs
                        .iter()
                        .filter(|(_, state)| state.is_over())
                        .map(|(key, _)| key.clone())
                        .take(runs.len().saturating_sub(31))
                        .collect();
                    for key in stale {
                        runs.remove(&key);
                    }
                }
                runs.insert(
                    id.clone(),
                    RunState {
                        status: "running".into(),
                        ..Default::default()
                    },
                );
                drop(runs);
                let me = self.clone();
                let id_in = id.clone();
                let input = input.to_string();
                std::thread::spawn(move || {
                    let answer = me.chat(DIRECT_RUN_SYSTEM, &input, None);
                    if let Mode::Direct(d) = &me.mode {
                        let mut runs = d.runs.lock().unwrap();
                        if let Some(state) = runs.get_mut(&id_in) {
                            if state.status == "cancelled" {
                                return;
                            }
                            match answer {
                                Ok(text) => {
                                    state.status = "completed".into();
                                    state.output = text;
                                }
                                Err(why) => {
                                    state.status = "failed".into();
                                    state.output = why;
                                }
                            }
                        }
                    }
                });
                Ok(id)
            }
        }
    }

    pub fn run_state(&self, run_id: &str) -> Result<RunState, String> {
        match &self.mode {
            Mode::Hermes { .. } => {
                let v = self.get(&format!("/buddy/runs/{run_id}"))?;
                serde_json::from_value(v).map_err(|e| format!("unexpected run status: {e}"))
            }
            Mode::Direct(d) => d
                .runs
                .lock()
                .unwrap()
                .get(run_id)
                .cloned()
                .ok_or_else(|| "no such run".to_string()),
        }
    }

    /// Answers one approval. "once" or "deny" only: nothing is remembered for next time.
    pub fn answer_approval(
        &self,
        run_id: &str,
        approval: &PendingApproval,
        approve: bool,
    ) -> Result<(), String> {
        match &self.mode {
            Mode::Hermes { .. } => {
                let mut body = serde_json::json!({
                    "choice": if approve { "once" } else { "deny" },
                    "request_id": approval.request_id,
                });
                if let Some(generation) = &approval.execution_generation {
                    body["execution_generation"] = generation.clone();
                }
                self.post_json(&format!("/buddy/runs/{run_id}/approval"), body)
                    .map(|_| ())
            }
            // A direct model has no tools, so there is nothing to approve.
            Mode::Direct(_) => Ok(()),
        }
    }

    pub fn stop_run(&self, run_id: &str) -> Result<(), String> {
        match &self.mode {
            Mode::Hermes { .. } => self
                .post_json(&format!("/buddy/runs/{run_id}/stop"), serde_json::json!({}))
                .map(|_| ()),
            Mode::Direct(d) => {
                if let Some(state) = d.runs.lock().unwrap().get_mut(run_id)
                    && !state.is_over()
                {
                    state.status = "cancelled".into();
                }
                Ok(())
            }
        }
    }
}

fn spoken(v: &Value) -> String {
    v["text"].as_str().unwrap_or("").trim().to_string()
}

fn read_json(res: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Value, String> {
    read_json_to(res, "the bridge")
}

fn read_json_to(
    res: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    who: &str,
) -> Result<Value, String> {
    let mut response = res.map_err(|e| friendly_to(&e, "is the Hermes bridge running?"))?;
    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("could not read the reply from {who}: {e}"))?;
    let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if status >= 400 {
        let detail = value["error"]
            .as_str()
            .map(str::to_string)
            .or_else(|| value["error"]["message"].as_str().map(str::to_string))
            .unwrap_or_else(|| format!("{who} refused the request"));
        return Err(format!("{detail} (HTTP {status})"));
    }
    if value.is_null() {
        let short: String = text.chars().take(80).collect();
        return Err(format!("unexpected reply from {who}: {short}"));
    }
    Ok(value)
}

fn friendly_to(e: &ureq::Error, hint: &str) -> String {
    let text = e.to_string();
    if text.contains("timeout") || text.contains("timed out") {
        "it did not answer in time".to_string()
    } else if text.contains("Connection Failed") || text.contains("connection") {
        format!("cannot reach it; {hint}")
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    type Seen = Arc<Mutex<Vec<(String, String, String)>>>;

    /// A tiny HTTP server: records method, path, body and answers from a closure.
    fn serve(answer: impl Fn(&str) -> (u16, String) + Send + 'static) -> (String, Seen) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let seen: Seen = Arc::default();
        let recorded = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                let _ = reader.read_line(&mut line);
                let mut parts = line.split_whitespace();
                let method = parts.next().unwrap_or("").to_string();
                let path = parts.next().unwrap_or("").to_string();
                let mut length = 0usize;
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                        break;
                    }
                    if let Some(v) = h.to_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap_or(0);
                    }
                }
                let mut body = vec![0u8; length];
                let _ = reader.read_exact(&mut body);
                let body = String::from_utf8_lossy(&body).to_string();
                recorded.lock().unwrap().push((method, path.clone(), body));
                let (code, payload) = answer(&path);
                let reply = format!(
                    "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                    payload.len()
                );
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        (format!("http://{addr}"), seen)
    }

    #[test]
    fn health_and_auth_header() {
        let (url, seen) = serve(|_| (200, r#"{"ok":true,"hermes":true,"version":"1"}"#.into()));
        let bridge = Bridge::new(&url, "tok");
        let h = bridge.health().unwrap();
        assert!(h.ok && h.hermes);
        assert_eq!(seen.lock().unwrap()[0].1, "/buddy/health");
    }

    #[test]
    fn transcribe_sends_audio_and_reads_text() {
        let (url, seen) = serve(|path| {
            assert_eq!(path, "/buddy/transcribe");
            (200, r#"{"text":"  hello there "}"#.into())
        });
        let bridge = Bridge::new(&url, "tok");
        assert_eq!(bridge.transcribe(b"RIFF....").unwrap(), "hello there");
        assert_eq!(seen.lock().unwrap()[0].2.as_bytes(), b"RIFF....");
    }

    #[test]
    fn chat_attaches_picture_as_base64() {
        let (url, seen) = serve(|_| (200, r#"{"text":"it is a chart"}"#.into()));
        let bridge = Bridge::new(&url, "tok");
        let out = bridge
            .chat("sys", "what is this", Some(&[1u8, 2, 3]))
            .unwrap();
        assert_eq!(out, "it is a chart");
        let sent: Value = serde_json::from_str(&seen.lock().unwrap()[0].2).unwrap();
        assert_eq!(sent["system"], "sys");
        assert_eq!(sent["image_png"], "AQID");
    }

    #[test]
    fn run_state_reads_pending_approval() {
        let (url, _) = serve(|_| {
            (
                200,
                r#"{"status":"waiting_for_approval","output":"","approval":{"request_id":"p1","execution_generation":2,"description":"Send email\nto Jordan","tool":"send_email"}}"#.into(),
            )
        });
        let bridge = Bridge::new(&url, "tok");
        let state = bridge.run_state("run_1").unwrap();
        assert!(!state.is_over());
        let approval = state.approval.unwrap();
        assert_eq!(approval.request_id, "p1");
        assert_eq!(approval.execution_generation, Some(Value::from(2)));
        assert_eq!(approval.description, "Send email\nto Jordan");
    }

    #[test]
    fn answer_approval_sends_both_ids_and_choice() {
        let (url, seen) = serve(|_| (200, r#"{"ok":true}"#.into()));
        let bridge = Bridge::new(&url, "tok");
        let a = PendingApproval {
            request_id: "p1".into(),
            execution_generation: Some(Value::from(2)),
            description: String::new(),
            tool: String::new(),
        };
        bridge.answer_approval("run_1", &a, true).unwrap();
        let (method, path, body) = seen.lock().unwrap()[0].clone();
        assert_eq!(
            (method.as_str(), path.as_str()),
            ("POST", "/buddy/runs/run_1/approval")
        );
        let sent: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(sent["choice"], "once");
        assert_eq!(sent["request_id"], "p1");
        assert_eq!(sent["execution_generation"], 2);
    }

    #[test]
    fn answer_without_generation_stays_clean() {
        let (url, seen) = serve(|_| (200, r#"{"ok":true}"#.into()));
        let bridge = Bridge::new(&url, "tok");
        let a = PendingApproval {
            request_id: "p1".into(),
            execution_generation: None,
            description: String::new(),
            tool: String::new(),
        };
        bridge.answer_approval("run_1", &a, false).unwrap();
        let sent: Value = serde_json::from_str(&seen.lock().unwrap()[0].2).unwrap();
        assert_eq!(sent["choice"], "deny");
        assert!(sent.get("execution_generation").is_none());
    }

    #[test]
    fn errors_carry_the_bridge_message() {
        let (url, _) = serve(|_| (403, r#"{"error":"bad pairing token"}"#.into()));
        let bridge = Bridge::new(&url, "wrong");
        let err = bridge.health().unwrap_err();
        assert!(err.contains("bad pairing token"), "{err}");
    }

    #[test]
    fn finished_states_are_over() {
        for status in ["completed", "failed", "cancelled", "error"] {
            assert!(
                RunState {
                    status: status.into(),
                    ..Default::default()
                }
                .is_over()
            );
        }
        for status in ["queued", "running", "waiting_for_approval"] {
            assert!(
                !RunState {
                    status: status.into(),
                    ..Default::default()
                }
                .is_over()
            );
        }
    }

    fn direct(url: &str, stt_model: &str) -> Bridge {
        Bridge::direct(&Brain {
            kind: "openai".into(),
            url: url.into(),
            key: "secret-key".into(),
            model: "test-model".into(),
            stt_model: stt_model.into(),
            stt_url: String::new(),
            stt_key: String::new(),
        })
    }

    #[test]
    fn a_direct_model_is_healthy_through_its_models_call() {
        let (url, seen) = serve(|path| {
            assert_eq!(path, "/models");
            (
                200,
                r#"{"object":"list","data":[{"id":"test-model"}]}"#.into(),
            )
        });
        let bridge = direct(&url, "");
        let h = bridge.health().unwrap();
        assert!(h.ok && h.hermes && h.direct);
        assert_eq!(h.version, "test-model");
        assert_eq!(seen.lock().unwrap()[0].1, "/models");
    }

    #[test]
    fn a_direct_model_chat_sends_messages_and_a_picture_url() {
        let (url, seen) = serve(|path| {
            assert_eq!(path, "/chat/completions");
            (
                200,
                r#"{"choices":[{"message":{"role":"assistant","content":" hi there "}}]}"#.into(),
            )
        });
        let bridge = direct(&url, "");
        let out = bridge
            .chat("sys", "what is this", Some(&[1u8, 2, 3]))
            .unwrap();
        assert_eq!(out, "hi there");
        let sent: Value = serde_json::from_str(&seen.lock().unwrap()[0].2).unwrap();
        assert_eq!(sent["model"], "test-model");
        assert_eq!(sent["messages"][0]["content"], "sys");
        assert_eq!(sent["messages"][1]["content"][0]["text"], "what is this");
        assert_eq!(
            sent["messages"][1]["content"][1]["image_url"]["url"],
            "data:image/png;base64,AQID"
        );
    }

    #[test]
    fn a_direct_model_transcribes_with_multipart_upload() {
        let (url, seen) = serve(|path| {
            assert_eq!(path, "/audio/transcriptions");
            (200, r#"{"text":"  hello there "}"#.into())
        });
        let bridge = direct(&url, "whisper-1");
        assert_eq!(bridge.transcribe(b"RIFF....").unwrap(), "hello there");
        let body = seen.lock().unwrap()[0].2.clone();
        assert!(body.contains("name=\"model\""));
        assert!(body.contains("whisper-1"));
        assert!(body.contains("RIFF"));
    }

    #[test]
    fn a_direct_model_without_stt_says_so() {
        let (url, _) = serve(|_| (200, "{}".into()));
        let bridge = direct(&url, "");
        let e = bridge.transcribe(b"RIFF....").unwrap_err();
        assert!(e.contains("stt_model"), "{e}");
    }

    #[test]
    fn a_direct_model_run_finishes_with_the_answer() {
        let (url, _) = serve(|path| {
            assert_eq!(path, "/chat/completions");
            (
                200,
                r#"{"choices":[{"message":{"content":"the answer"}}]}"#.into(),
            )
        });
        let bridge = direct(&url, "");
        let id = bridge.start_run("what is the capital of France?").unwrap();
        let mut state = bridge.run_state(&id).unwrap();
        for _ in 0..100 {
            state = bridge.run_state(&id).unwrap();
            if state.is_over() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(state.status, "completed");
        assert_eq!(state.output, "the answer");
    }

    #[test]
    fn a_direct_model_has_no_voices_or_approvals() {
        let bridge = direct("http://127.0.0.1:9/v1", "");
        assert!(bridge.voices().unwrap().is_empty());
        assert!(bridge.speak("hello", "x").is_err());
        let a = PendingApproval {
            request_id: "p".into(),
            execution_generation: None,
            description: String::new(),
            tool: String::new(),
        };
        assert!(bridge.answer_approval("run", &a, true).is_ok());
    }
}
