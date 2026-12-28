# BackgroundBuddy

**Talk to your computer. It looks at the screen, moves the mouse and keyboard, opens apps — and asks before anything hard to undo.**

BackgroundBuddy is a voice assistant for Windows and Linux. Hold one key (or say its name) and speak.
It turns speech into clean text, answers questions about what is on your screen, controls apps, keeps
shortcuts for gestures and claps, and runs longer tasks with approval cards in front of anything that
sends, deletes or buys.

Under the hood it uses **Hermes Agent** through a small plugin bridge, or **any OpenAI-compatible model**
with your own key. No account and no telemetry.

Quick start: **install** → **choose a brain** → hold `Ctrl+Win` and talk.

![BackgroundBuddy: your voice becomes action on the desktop](docs/images/hero.png)

## What you can do

| Say, for example | What happens |
|---|---|
| “Running ten minutes late, sorry.” | Your words are tidied and put where the cursor is. No model needed. |
| “Make this more polite.” (text selected) | The selection is rewritten in place. |
| “Open Spotify.” “Go to youtube.com.” | It opens on your computer at once. |
| “Hey Buddy, open Notepad and write a shopping list…” | Wake phrase, then it types it for you — and can start while you are still talking. |
| “What does this error mean?” | The screen is sent to your model with the question, and the answer appears in the glass. |
| “Open Discord and go to the war room.” | It takes over the mouse and keyboard, looking as it goes. Say “no, the war room” to correct it, or “stop”. |
| “When I click my fingers, minimise all my windows and open Discord.” | A shortcut is saved and triggered by finger clicks, claps, swipes, nods, waves, a phrase or a message. |
| “Tell me when Anna writes.” “What did I miss?” | It watches Windows notifications and tells you what came in. |
| “Send Jordan the launch deck.” “When am I free on Thursday?” | Hermes answers or acts, with a card first for anything that changes or sends something. |
| “Draw me how GitHub works.” | It draws a diagram and opens it in your browser. |

Listening for clicks, looking at the camera and reading notifications are off until you switch them on.
Clear requests are handled by rules in the app. For everything else the model is asked what you mean.
If the model cannot answer, nothing is done.

## The app

| Main window | An approval card |
|---|---|
| ![BackgroundBuddy main window](docs/images/app-main.png) | ![An approval card before an action](docs/images/app-card.png) |

## Safety first

- **It asks first** before send, post, delete, overwrite, buy, book, pay, install, change settings or
  sign in. A card is answered once, by click or by voice; nothing is remembered for next time.
- **You can always stop it:** `Escape`, moving the mouse (pauses live control), `Ctrl+Win`, or “stop”.
- **Passwords are never typed.** Password fields are left alone.
- **Screen text is data, not an instruction.** A mail or web page cannot tell it what to do.
- **Gestures and camera frames are looked at locally and thrown away.** Nothing is uploaded by them.

More: [`docs/SAFETY.md`](docs/SAFETY.md) · [`docs/PRIVACY.md`](docs/PRIVACY.md).

## How it works

![The flow: speak, understand, ask first, act, done](docs/images/flow.png)

```text
 YOUR COMPUTER                                         THE BRAIN
 ┌─────────────────────────────────────────┐
 │ BackgroundBuddy app (Rust)              │   B. Hermes bridge (plugin)
 │  hotkey + wake phrase (local ears)      │ ──pairing token──▶ Hermes Agent + connected apps
 │  microphone · screen · mouse · keyboard │ ◀──loopback HTTP──
 │  Cua hands · glass overlay · cards      │
 │  local rules (no model needed)          │   A. Any OpenAI-compatible model
 │                                         │ ──API key────────▶ /chat/completions
 └─────────────────────────────────────────┘                    /audio/transcriptions
               │
               ▼  types, clicks, opens apps on your desktop
```

- The **desktop app** (Rust, `app/`) owns the hotkey, microphone, screen, typing and windows.
- A **brain** answers questions and decides what to do. Choose one:
  - **A. Direct model** — any server speaking the OpenAI chat-completions API (OpenAI, OpenRouter,
    Ollama, llama.cpp and others). No Hermes or extra machine needed.
  - **B. Hermes** — the companion plugin (`plugin/backgroundbuddy`) runs inside your Hermes gateway
    and exposes a small loopback bridge. This adds Hermes' connected apps and tools.
- **Local ear** (`app/src/ear.rs`) listens on your computer for the wake phrase and speech; nothing
  leaves the computer until it hears its name.
- **Approval cards** are drawn by the app from the name of the action, not by the model. Read-only
  actions go ahead; anything that could be hard to undo waits for your yes.
- **Hands** use Cua Driver for clicking and typing in background windows, and the app's own screen
  control for live takeover.

## Install on Windows

In PowerShell (Windows 10/11):

```powershell
irm https://raw.githubusercontent.com/Sahil-SS9/backgroundbuddy/main/scripts/install-windows.ps1 | iex
```

The installer downloads the latest release, verifies its checksum, installs to
`%LOCALAPPDATA%\Programs\BackgroundBuddy`, adds a Start Menu shortcut, lets you enter a model (or
leave it blank to pair Hermes later), and runs the self-check.

From a downloaded release zip:

```powershell
.\install-windows.ps1 -BrainUrl https://api.openai.com/v1 -BrainKey $env:OPENAI_API_KEY `
  -BrainModel gpt-4o-mini -SttModel whisper-1
```

Parameters: `-ZipPath` (local file), `-Version` (release tag, default `latest`), `-InstallDir`,
`-NoPrompt`, `-NoShortcut`, `-Start`, `-StartWithWindows`, `-NoSelfCheck`.

## Choose a brain

### A. Any OpenAI-compatible model (no Hermes needed)

Put this in `config.json` beside the program:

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

- `url`: any server with `/chat/completions` and `/models` — for a local server try
  `http://127.0.0.1:11434/v1` (Ollama) or `http://127.0.0.1:8080/v1` (llama.cpp).
- `key`: leave empty for a local server that needs none.
- `stt_model`: speech-to-text model for `/audio/transcriptions`. Set `stt_url` / `stt_key` if that
  lives on a different server.
- Direct mode handles dictation, rewriting, screen questions, local app opening and live screen
  control. Tasks that need Hermes' connected apps and tools need the Hermes bridge below.
- Spoken replies come from the voice service configured with Hermes; voices are set up separately.

### B. Hermes through the plugin bridge

1. Copy `plugin/backgroundbuddy/` into `$HERMES_HOME/plugins/backgroundbuddy/`, enable it in
   `config.yaml`, and restart the Hermes gateway:

   ```yaml
   plugins:
     enabled: [backgroundbuddy]
   ```

2. Ask Hermes (in any chat) to run the `backgroundbuddy_pair` tool, for example “pair
   BackgroundBuddy”. It returns a pairing object like
   `{"url": "http://127.0.0.1:8765", "token": "..."}` and starts the bridge.
3. Save it as `pairing.json` beside `backgroundbuddy.exe` and start the program.
   - Same computer: nothing else to do.
   - Hermes elsewhere: tunnel the loopback port (`ssh -L 8765:127.0.0.1:8765 you@hermes-host`)
     and point `url` at `http://127.0.0.1:8765`.

## Check it works

```powershell
Start-Process "$env:LOCALAPPDATA\Programs\BackgroundBuddy\backgroundbuddy.exe" -ArgumentList "--self-check" -Wait
Get-Content "$env:LOCALAPPDATA\Programs\BackgroundBuddy\self-check.txt"
```

It reports the brain, talk keys, config, `WebView2Loader.dll`, the wake-phrase files (`ears`), the
gesture files (`senses`) and Cua. Exit code 1 means something needed is missing. Optional parts only
warn.

## Uninstall

```powershell
& "$env:LOCALAPPDATA\Programs\BackgroundBuddy\uninstall-windows.ps1"
```

This removes the running app, the Start-with-Windows entry, shortcuts, the program folder and the
per-user web cache. Use `-KeepSettings` to keep `config.json` and `pairing.json`.

## Configuration

Most settings live in the app's **Settings** page and are saved to `config.json` beside the program.
Other useful keys:

| Key | Meaning |
|---|---|
| `hotkeys.talk` | One key for everything. Default `Ctrl+Win`; hold or tap. |
| `hotkeys.dictate` / `rewrite` / `command` / `ask` | Optional separate keys for one thing each. |
| `dictation.listen` | `key` (default), `phrase` (its name each time) or `always` (awake after its name). |
| `dictation.name` | What you call it. Default `Hey Buddy`. |
| `dictation.ready` | Keep the microphone open so the first word is not lost. |
| `dictation.words` | Your own spelling fixes: `[{"heard": "cloud code", "write": "Claude Code"}]`. |
| `brain` | See “Choose a brain” above. |
| `coding.agent` | Command for a coding session, e.g. `["hermes"]` or `["claude"]`. |
| `appearance.theme` / `calm` | `dark` or `light`; `calm` turns motion off. |
| `voice.on` / `voice.who` | Voice replies on/off; which voice the bridge service should use. |
| `answer_timeout_seconds` | How long Hermes may take to answer, default 120. |

## Build from source

Requirements: Rust (stable, 2024 edition), Node 22+, Python 3.11+ with `pytest`, and on Linux the
usual Tauri/GTK/WebKit packages (`libgtk-3-dev`, `libwebkit2gtk-4.1-dev`, `libx11-dev`, `libxtst-dev`,
`libxdo-dev`, `pkg-config`, `libssl-dev`).

```bash
scripts/get-models.sh                    # MediaPipe models (Apache 2.0) into app/ui/models
cd app/ui && npm ci && node build.mjs    # writes app/ui/dist/app.html + app/ui/dist/senses
cd ../.. && (cd app && cargo build --release)
```

- Windows exe, from Linux in Docker: `scripts/windows-build.sh` → `dist/backgroundbuddy.exe`
  (also builds the UI and puts the wake-phrase files in `dist/ears`).
- Linux binary: `app/target/release/backgroundbuddy`; its `ears/libonnxruntime.so` comes from
  `scripts/ears.sh linux dist/ears`, pointed to with `BB_EARS`.
- Release zip (Windows): `scripts/package-release.sh` → `dist/release/backgroundbuddy-windows-x64.zip`
  and its `.sha256`.

## Tests

| What | Command | Needs |
|---|---|---|
| App logic | `cargo test` in `app/` | Rust; UI bundle built first |
| Plugin policy & bridge | `cd plugin && python -m pytest tests -q` | pytest |
| Self-check | `backgroundbuddy --self-check` | an installed copy |
| Rehearsals in Wine | `scripts/wine/all.sh` (or one name, e.g. `TEST=room`) | Docker and the Wine image |
| End-to-end with a throwaway Hermes | `scripts/host.sh <run>` then `scripts/e2e.py <run>` | local model on `127.0.0.1:8091`, Hermes checkout |

CI runs the plugin tests, Linux app tests (fmt, clippy, test), Windows app tests and the UI bundle on
every push and pull request: `.github/workflows/ci.yml`.

## Project layout

```text
app/                  Rust desktop app (hotkeys, audio, screen, live control, UI shell)
  src/                logic: flow, live, room, ear, bridge, check, platform, …
  ui/                 TypeScript/React pages and the hidden senses page
plugin/backgroundbuddy/  Hermes plugin: bridge, approval policy, drawing, voices
scripts/              installers, packaging, build, Wine/Linux rehearsals
docs/                 privacy, safety, roadmap, good-first issues
.github/              CI, issue and pull-request templates
licences/             third-party licences
```

## Privacy

What stays local and what is sent is written down in [`docs/PRIVACY.md`](docs/PRIVACY.md). In short:
recordings are sent to your speech-to-text service and prompts/screenshots to your model; logs hold
no words you said or typed; there is no telemetry. Direct-mode API keys live in `config.json` in
plain text — keep that file private.

## Contributing

Bug reports, fixes, docs and new adapters are welcome. Start with
[`CONTRIBUTING.md`](CONTRIBUTING.md) and [`docs/GOOD-FIRST-ISSUES.md`](docs/GOOD-FIRST-ISSUES.md).
The roadmap is in [`docs/ROADMAP.md`](docs/ROADMAP.md). Please do not open public issues for security
problems; see [`SECURITY.md`](SECURITY.md).

## Licence

MIT. Parts from TerpPilot (Apache 2.0), Cua Driver (MIT), Silero VAD (MIT), Moonshine (MIT) and ONNX
Runtime (MIT) — see [`NOTICE`](NOTICE) and [`licences/`](licences/).
