# BackgroundBuddy

Run your computer by voice, with one key. The brain behind it is
[Hermes Agent](https://github.com/NousResearch/hermes-agent) today; other AI harnesses are planned
(see `docs/ROADMAP.md`, R2).

Hold the key, speak, let go. BackgroundBuddy works out what you want: it puts the cleaned-up words
where your cursor is, rewrites selected text, answers questions about your screen, opens apps, or
asks Hermes to act in your connected apps — with an approval card in front of anything that sends,
posts, changes or deletes something.

Windows and Linux. MIT licensed, with parts from TerpPilot under Apache 2.0 (see `NOTICE`).
Privacy: [`docs/PRIVACY.md`](docs/PRIVACY.md) · Safety: [`docs/SAFETY.md`](docs/SAFETY.md) ·
Contributing: [`CONTRIBUTING.md`](CONTRIBUTING.md)

## What you can do

Hold `Ctrl`+`Win` and talk, or tap it once and talk: then it stops by itself when you do.

| You say, for example | What happens |
|---|---|
| "Running ten minutes late, sorry." | Your words are tidied (fillers, false starts, "no, make that Thursday", "new line") and put into the window you said them in. No language model is needed. |
| "Make this more polite." with text selected | The selection is rewritten in place. |
| "Open Spotify." "Go to youtube.com." | It opens on your computer at once. No model is needed. |
| "When I click my fingers, minimise all my windows and open Discord." | A shortcut is kept. Finger clicks, claps, swipes, nods, waves, a phrase of your own or a message can set one off. Say "forget the click" or "what shortcuts do I have?" to change them. |
| "Tell me when Anna writes." "What did I miss?" | It watches the notifications that Windows shows. |
| "Fill in this form for Tom Baker on Monday." | It types into the window in front, and asks once before it presses anything like Send or Save. Needs Cua Driver (`scripts/laptop-cua.sh`). |
| "What does this error mean?" | A picture of the window in front is sent with your question, and the answer appears in the glass. |
| "Send Jordan the launch deck." "When am I free on Thursday?" | Hermes answers, or shows a card first if the request would change something. |

Clear sentences are settled by rules in the app. For the others a model is asked what is meant,
which takes about half a second. If that fails, the words are written down and nothing is done.
In a text box you can put "Hermes," in front to make sure that it is a request.

Listening for clicks, looking at the camera and reading notifications are off until you switch them on.
Sounds and pictures are looked at on your computer and thrown away. The text of a message goes to your
model only when you ask what you missed.

A picture of the screen is taken when the key goes down. It leaves the computer only if the words
turn out to be about the screen.

Also: coding sessions ("which sessions are open?", "open the paste password session") and a
small panel to start one in a git worktree.

Keys are set in `config.json` next to the program (see below).

## How it fits together

```
 ┌──────────────────────┐    pairing token     ┌──────────────────────────────┐
 │ BackgroundBuddy app  │ ───────────────────▶ │ Hermes plugin "backgroundbuddy" │
 │ (Rust, on your PC)   │ ◀─────────────────── │  bridge on 127.0.0.1:8765      │
 └──────────────────────┘   JSON over HTTP     └──────────────┬───────────────┘
                                                              │  plugin SDK + /v1/runs
                                                     ┌────────▼────────┐
                                                     │  Hermes Agent   │
                                                     └─────────────────┘
```

- The **desktop app** owns the hotkey, microphone, screen, typing and windows. It never sees
  your Hermes API key.
- The **plugin** runs in your Hermes gateway. It opens a loopback bridge the app talks to
  (with its own pairing token), does clean-up/rewrite/picture questions through the plugin
  LLM facade (no tools), speech-to-text through the configured transcription provider, and
  sends requests as Hermes runs.
- **Approval cards**: in a BackgroundBuddy run every tool whose name suggests it sends,
  posts, creates, edits, deletes — or whose name gives no clue — is escalated to a human
  approval card. Read-only lookups are not. If Hermes is configured to skip human approvals
  (`approvals.mode: off`) or the chat is in YOLO mode, such a call is blocked instead.
  Answers are `once` or `deny` only; every card gets a fresh key, so no "always" can cover a
  later action.

## Install on Windows (one command)

In PowerShell (Windows 10/11):

```powershell
irm https://raw.githubusercontent.com/Sahil-SS9/backgroundbuddy/main/scripts/install-windows.ps1 | iex
```

It downloads the latest release, installs it to `%LOCALAPPDATA%\Programs\BackgroundBuddy`, adds
a Start Menu shortcut, lets you enter an OpenAI-compatible model (or leave it blank to pair
Hermes later), and runs the self-check. From a downloaded copy:

```powershell
.\install-windows.ps1 -BrainUrl https://api.openai.com/v1 -BrainKey $env:OPENAI_API_KEY -BrainModel gpt-4o-mini -SttModel whisper-1
```

Remove it again (program, shortcut, Start-with-Windows entry and settings):

```powershell
.\uninstall-windows.ps1
```

### Check what works

```powershell
%LOCALAPPDATA%\Programs\BackgroundBuddy\backgroundbuddy.exe --self-check
```

It writes `self-check.txt` next to the program and says what is ready and what is missing: the
brain, talk keys, the window, the wake-phrase files (`ears`), gestures (`senses`) and Cua.

## A brain: Hermes or any OpenAI-compatible model

BackgroundBuddy needs something to think. Pick one:

### A. Any OpenAI-compatible model with a key (no Hermes needed)

In `config.json` next to the program:

```json
{
  "brain": {
    "kind": "openai",
    "url": "https://api.openai.com/v1",
    "key": "sk-...",
    "model": "gpt-4o-mini",
    "stt_model": "whisper-1"
  }
}
```

`url` is any server that speaks `/chat/completions` and `/models` — OpenAI, OpenRouter, Ollama
(`http://127.0.0.1:11434/v1`), llama.cpp (`http://127.0.0.1:8080/v1`) and others. `stt_model`
turns speech into text through `/audio/transcriptions`; set `stt_url` / `stt_key` if that lives on
a different server. Leave `key` empty for a local server that needs none. Voices are configured
separately.

In direct mode the app opens apps, dictates, answers about the screen and drives the screen by
itself; tasks that need Hermes' connected apps and tools need the Hermes bridge below.

### B. Hermes through the plugin bridge

1. **Install the plugin** into Hermes: copy `plugin/backgroundbuddy/` into
   `$HERMES_HOME/plugins/backgroundbuddy/` and enable it in `config.yaml`:

   ```yaml
   plugins:
     enabled: [backgroundbuddy]
   ```

   Restart the Hermes gateway.

2. **Pair the app.** Ask Hermes (any chat) to run the `backgroundbuddy_pair` tool, e.g.
   "pair BackgroundBuddy". It answers with a `pairing` object like
   `{"url": "http://127.0.0.1:8765", "token": "..."}` and starts the bridge.

3. **Put `pairing.json`** with that object next to the BackgroundBuddy program
   (`backgroundbuddy.exe` on Windows) and start the program.
   - Same machine: nothing else to do.
   - Hermes on another machine: reach the bridge through a tunnel, e.g.
     `ssh -L 8765:127.0.0.1:8765 you@hermes-host` and point `url` at `http://127.0.0.1:8765`.
     The bridge listens on loopback only.

Other optional settings in `config.json`:

```json
{
  "hotkeys": {"talk": "Ctrl+Win"},
  "coding": {"agent": ["hermes"], "terminal": "", "worktree": true},
  "answer_timeout_seconds": 120
}
```

`hotkeys` can also hold a separate key for one thing: `dictate`, `rewrite`, `command` (ask or act)
and `ask` (mark a part of the screen).

`coding.agent` is the command a session runs in its terminal (for example `["hermes"]` or
`["claude"]`).

## Build

The web UI and the gesture models are built first:

```bash
scripts/get-models.sh                      # MediaPipe models (Apache 2.0) into app/ui/models
cd app/ui && npm ci && node build.mjs      # app/ui/dist/app.html + app/ui/dist/senses
```

- Windows exe (from Linux, in Docker): `scripts/windows-build.sh` → `dist/backgroundbuddy.exe`
  (it also runs the UI build and puts the wake-phrase files in `dist/ears`)
- Linux: `cd app && cargo build --release` → `app/target/release/backgroundbuddy`
  (its `ears/libonnxruntime.so` comes from `scripts/ears.sh linux dist/ears`, pointed to with `BB_EARS`)

## Tests

| What | Command | Needs |
|---|---|---|
| App logic | `cargo test` in `app/` | Rust toolchain |
| Plugin policy & bridge | `cd plugin && python -m pytest tests -q` | pytest |
| End-to-end with a throwaway Hermes | `scripts/host.sh <run>` then `scripts/e2e.py <run>` | local model on `127.0.0.1:8091`, Hermes checkout, ports 8670/8770 |
| Self-check | `backgroundbuddy --self-check` | an installed copy |

Release zip (Windows): `scripts/package-release.sh` → `dist/release/backgroundbuddy-windows-x64.zip`
(+ `.sha256`). CI runs on GitHub Actions (`.github/workflows/ci.yml`).
See [`CONTRIBUTING.md`](CONTRIBUTING.md) and [`docs/GOOD-FIRST-ISSUES.md`](docs/GOOD-FIRST-ISSUES.md).

The end-to-end test starts its own gateway (own home, key and ports) and proves: read tools
need no card; a write tool shows a card; deny writes nothing; approve writes the note on the
server; a non-BackgroundBuddy session is not touched; with `approvals.mode: off` the call is
blocked instead of allowed.
