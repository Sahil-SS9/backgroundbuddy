"""Pairing between Hermes and a BackgroundBuddy desktop app.

A pairing is a random token plus the loopback port the bridge listens on. The token is
what the desktop app sends as ``Authorization: Bearer <token>``; it is never the Hermes
API key.
"""
from __future__ import annotations

import json
import os
import secrets
import time
from pathlib import Path

DEFAULT_PORT = 8765
DIR_NAME = "backgroundbuddy"


def buddy_dir(hermes_home: str | os.PathLike | None = None) -> Path:
    if hermes_home:
        home = Path(hermes_home)
    else:
        home = Path(os.environ.get("HERMES_HOME") or Path.home() / ".hermes")
    return home / DIR_NAME


def pairing_path(hermes_home: str | os.PathLike | None = None) -> Path:
    return buddy_dir(hermes_home) / "pairing.json"


def load_pairing(hermes_home: str | os.PathLike | None = None) -> dict | None:
    try:
        data = json.loads(pairing_path(hermes_home).read_text())
    except (OSError, ValueError):
        return None
    return data if isinstance(data, dict) and data.get("token") else None


def _write_private(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w") as handle:
        handle.write(text)


def create_pairing(
    hermes_home: str | os.PathLike | None = None,
    port: int | None = None,
    rotate: bool = False,
) -> dict:
    """Returns the existing pairing, or makes a new one (a new token when ``rotate``)."""
    current = load_pairing(hermes_home)
    wanted_port = int(port) if port else None
    if (
        current
        and not rotate
        and (wanted_port is None or int(current.get("port", DEFAULT_PORT)) == wanted_port)
    ):
        return current
    pairing = {
        "token": secrets.token_urlsafe(32),
        "port": wanted_port or int((current or {}).get("port") or DEFAULT_PORT),
        "created": int(time.time()),
    }
    _write_private(pairing_path(hermes_home), json.dumps(pairing, indent=2))
    return pairing


def client_config(pairing: dict) -> dict:
    """What goes next to the desktop program as ``pairing.json``."""
    return {
        "url": f"http://127.0.0.1:{int(pairing['port'])}",
        "token": pairing["token"],
    }
