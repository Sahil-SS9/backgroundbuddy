# Privacy

BackgroundBuddy runs on your computer. This page says what stays there and what is sent out.

## What stays on your computer

- **Microphone audio** is recorded only while you are talking to it: while the talk key is held or
  after it was tapped, or — when wake phrase / always-on is switched on — after it hears its name.
  The recording is sent to the speech-to-text service you configured (the Hermes plugin's
  transcription provider, or the `brain.stt_*` endpoint in direct mode). The app itself does not
  keep recordings.
- **Screen pictures** are taken when the talk key goes down, and during live takeover while it
  works on your screen. They are sent to your model only when the request needs the screen. They
  are not written to disk by BackgroundBuddy.
- **Click sounds and camera gestures** are looked at in a hidden page on your computer. Frames and
  sounds are thrown away and are never uploaded. The camera is off until you switch it on.
- **Notifications** shown by Windows are read on your computer. Their text goes to your model only
  when you ask something that needs it, for example “what did I miss?”.
- **Keystrokes** are never logged or sent. Text is typed only from what you dictated or asked for.
- **Passwords** are never typed; password fields are left alone.
- **Logs** (`backgroundbuddy.log`) hold timings, counts and technical messages — never what you
  said or typed.
- **Local files** the app keeps next to the program: `config.json` (settings; in direct mode also
  the model API key), `pairing.json` (pairing token for the Hermes bridge), `today.json` (counts),
  `sessions.json` (coding session names and folders), `shortcuts.json` (your shortcut phrases),
  `self-check.txt` and the log. Delete them or run the uninstaller to remove them.

## What leaves your computer

- **To your model provider** (your Hermes gateway, or the OpenAI-compatible server in `brain`):
  the text of what you asked, and a screen picture when the request is about the screen or it is
  driving the screen. That provider's own privacy policy applies.
- **To your speech-to-text provider**: the audio of your request.
- **To your voice service**, if one is set up: the text it reads aloud.
- **To the Hermes bridge** (if used): requests over loopback `127.0.0.1` with the pairing token. The
  app never sees your Hermes API key.
- **No telemetry, analytics or accounts.**

## Your choices

- Run everything locally: a local OpenAI-compatible model for thinking and speech-to-text, and a
  local voice. Nothing then leaves the computer.
- In direct mode the API key sits in `config.json` in plain text. Keep that file to yourself.
- Turn off the always-ready microphone, wake phrase, gestures or camera in Settings.
- Uninstall with `scripts/uninstall-windows.ps1` (removes the program and per-user data), or delete
  the program folder.
