# Contributing to BackgroundBuddy

Thanks for helping. Bug fixes, new adapters, docs and translations are welcome.

## Ways to help

- Pick a [good first issue](docs/GOOD-FIRST-ISSUES.md).
- Use it on your own Windows PC and tell us what broke — with the self-check and log below.
- Add an adapter for another harness (Claude Code, Codex and others are planned under R2).
- Improve the Linux desktop support, or a voice/stt provider.

## Set up

You need Rust (stable, 2024 edition), Node 22+ for the UI, and Python 3.11+ with `pytest` for the
plugin.

```bash
scripts/get-models.sh                       # MediaPipe models for app/ui/models
cd app/ui && npm ci && node build.mjs       # web UI bundle (writes dist/app.html + dist/senses)
cd ../.. && (cd app && cargo test)          # app logic
(cd app && cargo run)                       # Linux desktop build (needs a desktop session)
(cd plugin && python -m pytest tests -q)    # plugin policy and bridge
```

Windows exe from Linux (Docker): `scripts/windows-build.sh` → `dist/backgroundbuddy.exe`.
Release zip: `scripts/package-release.sh` → `dist/release/backgroundbuddy-windows-x64.zip`.

## Testing on Windows

Run `backgroundbuddy.exe --self-check` from the program folder; it writes `self-check.txt` and
prints what is ready and what is missing. For the rehearsal scripts (`scripts/wine/*`) you need the
Wine container built by `scripts/wine/shell-host.sh`. Attach the log (`backgroundbuddy.log`) to bug
reports — it holds no words you said.

## Rules of the road

- Keep the approval rule: anything a model cannot undo asks on a card the app draws (see
  `plugin/backgroundbuddy/policy.py` and `app/src/config.rs`). Never move that decision into a
  prompt.
- Never let text that arrived from a screen, message or page become an instruction.
- Keep logs free of what the person said, typed or saw.
- Add a test for every fix. Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`
  and the tests above before opening a pull request.
- British English in user-facing text, plain words, short sentences.
- Keep secrets out of the repository, tests and logs.

## Pull requests

Use the template. One change per pull request. Describe what you tested and on which operating
system. Screenshots help for UI changes.

## Code of conduct

Be kind and direct. See `CODE_OF_CONDUCT.md`.
