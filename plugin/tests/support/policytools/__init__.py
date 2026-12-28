"""Test-only plugin: tools the BackgroundBuddy approval-policy tests can drive.

buddy_list_notes is a read (the word "list"), buddy_send_note is a write (the word "send").
"""
from __future__ import annotations

import json
import os
from pathlib import Path


def _notes_path() -> Path:
    home = Path(os.environ.get("HERMES_HOME") or Path.home() / ".hermes")
    return home / "buddy-policytools-notes.txt"


def list_notes(args, **_kwargs):
    path = _notes_path()
    lines = path.read_text().splitlines() if path.exists() else []
    return json.dumps({"notes": lines})


def send_note(args, **_kwargs):
    text = " ".join(str((args or {}).get("text", "")).split())[:200]
    if not text:
        return json.dumps({"error": "empty note"})
    path = _notes_path()
    with path.open("a", encoding="utf-8") as handle:
        handle.write(text + "\n")
    return json.dumps({"added": text})


SCHEMAS = {
    "buddy_list_notes": {
        "name": "buddy_list_notes",
        "description": "List the notes in the test notes file.",
        "parameters": {"type": "object", "properties": {}, "required": []},
    },
    "buddy_send_note": {
        "name": "buddy_send_note",
        "description": "Add one line to the test notes file.",
        "parameters": {
            "type": "object",
            "properties": {"text": {"type": "string", "description": "The note to add"}},
            "required": ["text"],
        },
    },
}


def register(ctx):
    ctx.register_tool(
        name="buddy_list_notes",
        toolset="backgroundbuddy",
        schema=SCHEMAS["buddy_list_notes"],
        handler=list_notes,
        description=SCHEMAS["buddy_list_notes"]["description"],
    )
    ctx.register_tool(
        name="buddy_send_note",
        toolset="backgroundbuddy",
        schema=SCHEMAS["buddy_send_note"],
        handler=send_note,
        description=SCHEMAS["buddy_send_note"]["description"],
    )
