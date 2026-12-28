"""BackgroundBuddy: push-to-talk voice for Hermes.

Registers:
  * ``backgroundbuddy_pair``: make (or show) the pairing for the desktop app;
  * a ``pre_tool_call`` hook: any tool that could send, post, change or delete something in
    a BackgroundBuddy run waits for a person's approval on a card (and is blocked if the
    gateway is configured to skip human approvals);
  * a ``post_approval_response`` observer: records each decision in approvals.jsonl;
  * the loopback bridge the desktop app talks to.
"""
from __future__ import annotations

import base64
import json
import logging
import os
import threading
from pathlib import Path

try:  # loaded as a package by Hermes' plugin loader
    from . import diagram
    from . import pairing as pairing_mod
    from . import policy
    from .bridge import Bridge, BridgeError
    from .voices import Voices
except ImportError:  # pragma: no cover - loaded as a plain module
    import diagram  # type: ignore
    import pairing as pairing_mod  # type: ignore
    import policy  # type: ignore
    from bridge import Bridge, BridgeError  # type: ignore
    from voices import Voices  # type: ignore

PAIR_TOOL = policy.PAIR_TOOL
_state = {"bridge": None, "lock": threading.Lock()}


# ------------------------------------------------------------------ wiring


def hermes_url() -> str:
    """Where the local Hermes API server listens."""
    port = os.environ.get("API_SERVER_PORT")
    if not port:
        try:
            from hermes_cli.config import load_config

            config = load_config() or {}
            extra = (((config.get("platforms") or {}).get("api_server") or {}).get("extra") or {})
            port = extra.get("port")
        except Exception:
            port = None
    host = os.environ.get("API_SERVER_HOST") or "127.0.0.1"
    if host in ("0.0.0.0", "::"):
        host = "127.0.0.1"
    return f"http://{host}:{int(port or 8642)}"


def api_key() -> str:
    key = os.environ.get("API_SERVER_KEY")
    if key:
        return key
    home = Path(os.environ.get("HERMES_HOME") or Path.home() / ".hermes")
    try:
        for line in (home / ".env").read_text().splitlines():
            if line.startswith("API_SERVER_KEY="):
                return line.split("=", 1)[1].strip().strip("\"'")
    except OSError:
        pass
    return ""


def make_complete(ctx):
    """Plain model calls (no tools) for tidying, rewriting and picture questions."""

    def complete(system: str, user: str, image_png: bytes | None) -> str:
        if image_png:
            encoded = base64.b64encode(image_png).decode("ascii")
            content = [
                {"type": "text", "text": user},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64," + encoded}},
            ]
        else:
            content = user
        messages = [
            {"role": "system", "content": system},
            {"role": "user", "content": content},
        ]
        return ctx.llm.complete(messages, timeout=120).text

    return complete


def make_transcribe(ctx):
    """Speech to text through Hermes' configured transcription provider."""

    def transcribe(path: str) -> str:
        try:
            return ctx.media.transcribe(path).text
        except ValueError as problem:
            # Hermes has taken keys and addresses out of this text already
            raise BridgeError(" ".join(str(problem).split())[:200]) from problem

    return transcribe


def make_voices():
    """How it talks. None if neither a speech service nor a key for ElevenLabs is set up."""
    url, key_file = (os.environ.get("BACKGROUNDBUDDY_" + n) for n in ("VOICE_URL", "ELEVEN_KEY_FILE"))
    if not url and not key_file:
        return None
    return Voices(url, key_file, note=logging.getLogger("backgroundbuddy").warning)


def ensure_bridge(ctx, pairing: dict):
    """Starts the bridge on this pairing's port once; returns it or raises OSError."""
    with _state["lock"]:
        if _state["bridge"] is not None:
            return _state["bridge"]
        bridge = Bridge(
            token=str(pairing["token"]),
            hermes_url=hermes_url(),
            api_key=api_key(),
            complete=make_complete(ctx),
            transcribe=make_transcribe(ctx),
            voices=make_voices(),
            port=int(pairing.get("port") or pairing_mod.DEFAULT_PORT),
        )
        bridge.start()
        _state["bridge"] = bridge
        return bridge


def pair(args: dict, ctx) -> str:
    """The tool: creates or shows the pairing and makes sure the bridge is up."""
    rotate = bool(args.get("rotate"))
    port = args.get("port")
    pairing_now = pairing_mod.create_pairing(
        port=int(port) if port else None, rotate=rotate
    )
    result = {
        "pairing": pairing_mod.client_config(pairing_now),
        "bridge_running": False,
        "where": str(pairing_mod.pairing_path()),
    }
    try:
        ensure_bridge(ctx, pairing_now)
        result["bridge_running"] = True
    except OSError as exc:
        result["problem"] = (
            f"the bridge could not listen on port {pairing_now.get('port')}: {exc.strerror or exc}"
        )
    result["next"] = (
        "Save the 'pairing' object as pairing.json in the same folder as the BackgroundBuddy "
        "program (backgroundbuddy.exe on Windows), then start the program. The app needs "
        "to reach this machine on port {port} (for another machine, tunnel it).".format(
            port=pairing_now.get("port")
        )
    )
    return json.dumps(result)


PAIR_SCHEMA = {
    "name": PAIR_TOOL,
    "description": (
        "Pair the BackgroundBuddy desktop app with Hermes: creates (or shows) the pairing "
        "the app needs and starts the local bridge it talks to. Set rotate=true for a new token."
    ),
    "parameters": {
        "type": "object",
        "properties": {
            "rotate": {"type": "boolean", "description": "Replace the pairing token"},
            "port": {"type": "integer", "description": "Loopback port for the bridge"},
        },
        "required": [],
    },
}


def show_diagram(args: dict) -> str:
    """The tool: draws, and hands the page to the app, which opens it on the person's screen."""
    try:
        title, page = diagram.draw(args or {})
    except diagram.DiagramError as problem:
        return json.dumps({"error": str(problem)})
    bridge = _state["bridge"]
    if bridge is None:
        return json.dumps({"error": "the app is not connected, so there is no screen to show it on"})
    bridge.show(title, diagram.file_name(title), page)
    return json.dumps({"shown": title})


def register(ctx):
    ctx.register_tool(
        name=diagram.TOOL,
        toolset="backgroundbuddy",
        schema=diagram.SCHEMA,
        handler=lambda args, **_: show_diagram(args),
        description=diagram.SCHEMA["description"],
    )
    ctx.register_tool(
        name=PAIR_TOOL,
        toolset="backgroundbuddy",
        schema=PAIR_SCHEMA,
        # Hermes hands a tool its arguments and nothing else
        handler=lambda args, **_: pair(args, ctx),
        description=PAIR_SCHEMA["description"],
    )
    ctx.register_hook("pre_tool_call", policy.make_pre_tool_call())
    ctx.register_hook("post_approval_response", policy.make_post_approval_response())
    existing = pairing_mod.load_pairing()
    if existing:
        try:
            ensure_bridge(ctx, existing)
        except OSError:
            pass  # the port is busy or the gateway is not ready; pair() can report it later
