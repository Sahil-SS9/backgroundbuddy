# Good first issues

These are real, needed pieces that fit in a pull request of a day or two. Mention the issue in
your PR so we know you are on it. The roadmap in `docs/ROADMAP.md` has the details (R-numbers).

- **Linux desktop (R6.1).** Make the talk key, typing and screen reading work on a Wayland
  desktop (Omarchy/Hyprland). Start with `app/src/platform/linux.rs`; the Linux build already
  compiles and has a hidden-desktop rehearsal (`scripts/linux/rehearse-host.sh`).
- **Multiple monitors (R6.2).** The overlay and screen pictures assume the primary screen. Pick
  the monitor the active window is on.
- **MCP server for the laptop tools (R2.5).** Expose open-app, type, shortcut book and screen
  capture as MCP tools so other agents can use them. The approval card must still come first.
- **Claude Code / Codex adapters (R2.3).** The bridge is Hermes today. Add an adapter that speaks
  the same `/buddy/*` API and keeps the same approval rules.
- **Own browser window (R3.5).** A browser the agent drives while you use your own.
- **Watch a page or a download (R5.5).** “Tell me when this page changes”, “tell me when it
  finishes downloading”.
- **Custom gesture (R8.6).** Record one gesture of your own a few times and tell it apart.
- **Faster pictures (R3.9).** A picture-based decision takes about 3 seconds today; make it
  under 1 second without losing clicks.
- **More languages.** Dictation tidying and the prompts are English-first; add a language pack.
- **Docs and translations.** Install guides, troubleshooting from real logs, a demo GIF.

Not in scope right now: voice options are being supplied separately, and the big multi-agent jobs
(R4) are deferred for v1.1.
