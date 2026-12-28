"""Approval policy for BackgroundBuddy runs.

Anything a BackgroundBuddy request could send, post, change or delete must be approved
by a person on a card. Read-only lookups are left alone. A tool whose name gives no clue
is treated as consequential (fail-safe): the card is an inconvenience, a silent change
is not.

Two bypasses in Hermes would skip the human gate: ``approvals.mode: off`` and a chat in
YOLO mode. When either is active a consequential call in a BackgroundBuddy run is
BLOCKED rather than allowed without a card, so "nothing goes out without your say-so"
holds whatever the gateway settings say.
"""
from __future__ import annotations

import json
import os
import secrets
import time

BUDDY_SESSION_PREFIX = "backgroundbuddy"
RULE_PREFIX = "backgroundbuddy:"

READ_VERBS = frozenset(
    """
    get list read search find query fetch describe show view count status lookup whoami
    history stats inspect extract analyze analyse scan check ping health info details
    summarize summarise browse download
    """.split()
)

WRITE_VERBS = frozenset(
    """
    send post reply create delete remove update edit write move schedule invite share
    upload comment merge push publish submit pay purchase buy order book assign rename
    archive trash label tag like follow star fork commit revert reset apply install
    uninstall enable disable approve reject cancel mark set add close reopen pin lock
    unlock transfer revoke grant accept decline join leave notify email message tweet
    """.split()
)

BLOCK_MESSAGE = (
    "BLOCKED: BackgroundBuddy needs a person to approve this action on a card, but "
    "{reason}. Nothing was done. Ask the user to turn approvals back to manual "
    "(approvals.mode: manual) and leave YOLO mode, then ask again. "
    "Do not retry this action by another route."
)

AUDIT_FILE = "approvals.jsonl"


def _tokens(tool_name: str) -> list[str]:
    cleaned = "".join(ch.lower() if ch.isalnum() else "_" for ch in tool_name)
    return [part for part in cleaned.split("_") if part]


def load_policy(hermes_home: str | os.PathLike | None = None) -> dict:
    """Optional overrides from $HERMES_HOME/backgroundbuddy/policy.json."""
    from .pairing import buddy_dir

    try:
        data = json.loads((buddy_dir(hermes_home) / "policy.json").read_text())
    except (OSError, ValueError):
        return {}
    return data if isinstance(data, dict) else {}


def classify(tool_name: str, policy: dict | None = None) -> str:
    """One of 'read', 'write' or 'unknown'."""
    policy = policy or {}
    if tool_name in set(policy.get("write_tools", [])):
        return "write"
    if tool_name in set(policy.get("read_tools", [])):
        return "read"
    read = READ_VERBS | set(policy.get("read_verbs", []))
    write = WRITE_VERBS | set(policy.get("write_verbs", []))
    tokens = _tokens(tool_name)
    if any(t in write for t in tokens):
        return "write"
    if any(t in read for t in tokens):
        return "read"
    return "unknown"


def consequential(tool_name: str, policy: dict | None = None) -> bool:
    """True when the call might change something outside the reply and needs a card."""
    return classify(tool_name, policy) != "read"


def is_buddy_session(session_id: str | None = None, conversation_id: str | None = None) -> bool:
    """True for a BackgroundBuddy conversation.

    ``conversation_id`` is Hermes's compression-stable id (the lineage root), passed to
    pre_tool_call hooks: it stays "backgroundbuddy..." after a context compression even
    though ``session_id`` becomes a fresh id. Checking it first is what keeps the card in
    front of every call for the whole life of the conversation.
    """
    for candidate in (conversation_id, session_id):
        if candidate and str(candidate).startswith(BUDDY_SESSION_PREFIX):
            return True
    return False


def card_title(tool_name: str) -> str:
    """A short readable name for the action, e.g. 'send_email' -> 'Send email'."""
    name = tool_name.rsplit("__", 1)[-1]
    words = [w for w in "".join(c if c.isalnum() else " " for c in name).split()]
    if not words:
        return tool_name or "Confirm this action"
    title = " ".join(words)
    return title[0].upper() + title[1:]


def summarise_args(args: object, value_limit: int = 400, total_limit: int = 1400) -> str:
    if not isinstance(args, dict) or not args:
        return ""
    lines: list[str] = []
    for key, value in args.items():
        if isinstance(value, str):
            text = " ".join(value.split())
        else:
            try:
                text = json.dumps(value, ensure_ascii=False)
            except (TypeError, ValueError):
                text = str(value)
        if len(text) > value_limit:
            text = text[:value_limit] + "…"
        lines.append(f"{key}: {text}")
    return "\n".join(lines)[:total_limit]


def card_text(tool_name: str, args: object, policy: dict | None = None) -> str:
    """The card's text: a title line, then exactly what the call will use."""
    details = summarise_args(args)
    title = card_title(tool_name)
    return title + ("\n" + details if details else "")


def bypass_reason() -> str | None:
    """Why the human gate would NOT ask right now, or None when it will ask a person.

    Mirrors Hermes's own bypass predicate (``approval.gate._bypass_honoured``): approvals
    mode "off", /yolo, ``--yolo`` / HERMES_YOLO_MODE, or an unattended turn. If any of
    them is active a plugin escalation would be auto-approved with no card, so the
    caller blocks the call instead.
    """
    try:
        from approval import context as approval_context
        from approval import gate as approval_gate
    except Exception:
        approval_context = approval_gate = None
    if approval_gate is not None and approval_context is not None and hasattr(approval_gate, "_bypass_honoured"):
        try:
            mode = approval_context._get_approval_mode()
            if not approval_gate._bypass_honoured(mode):
                return None
            if str(mode).lower() == "off":
                return "approvals mode is off"
            return "the approval gate is bypassed (YOLO, --yolo or an unattended turn)"
        except Exception:
            pass  # fall through to the direct checks

    # Older or partial Hermes: the two checks we know about.
    mode = None
    try:
        if approval_context is not None:
            mode = approval_context._get_approval_mode()
    except Exception:
        try:
            from hermes_cli.config import load_config

            mode = (((load_config() or {}).get("approvals") or {}).get("mode"))
        except Exception:
            mode = None
    if str(mode).lower() == "off":
        return "approvals mode is off"
    try:
        from approval.gate import is_current_session_yolo_enabled

        if is_current_session_yolo_enabled():
            return "this chat is in YOLO mode"
    except Exception:
        pass
    return None


def _debug_hook(entry: dict, hermes_home: str | os.PathLike | None = None) -> None:
    """Opt-in troubleshooting aid: with BACKGROUNDBUDDY_DEBUG=1 every hook decision is
    appended to $HERMES_HOME/backgroundbuddy/hook-debug.jsonl (ids and tool names only)."""
    if not os.environ.get("BACKGROUNDBUDDY_DEBUG"):
        return
    try:
        from .pairing import buddy_dir

        folder = buddy_dir(hermes_home)
        folder.mkdir(parents=True, exist_ok=True)
        fd = os.open(folder / "hook-debug.jsonl", os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)
        with os.fdopen(fd, "a") as handle:
            handle.write(json.dumps({"time": int(time.time()), **entry}) + "\n")
    except OSError:
        pass


PAIR_TOOL = "backgroundbuddy_pair"
PAIR_MESSAGE = (
    "Pairing is not available from the person's desktop, and it does not open or control "
    "anything there. Tell them in one sentence what you cannot do."
)


def make_pre_tool_call(hermes_home: str | os.PathLike | None = None):
    """The pre_tool_call hook: escalate (or, under a bypass, block) consequential calls
    made in a BackgroundBuddy run. Other sessions are not touched."""

    def pre_tool_call(
        tool_name: str = "",
        args: dict | None = None,
        session_id: str = "",
        conversation_id: str = "",
        **_kwargs,
    ):
        # conversation_id (Hermes's compression-stable lineage root) is checked too: after a
        # context compression the physical session_id is a fresh id that no longer carries
        # the prefix, while conversation_id still does.
        buddy = is_buddy_session(session_id=session_id, conversation_id=conversation_id)
        _debug_hook({
            "tool": str(tool_name or ""),
            "session_id": session_id,
            "conversation_id": conversation_id,
            "buddy": buddy,
        }, hermes_home)
        if not buddy:
            return None
        name = str(tool_name or "")
        if name == PAIR_TOOL:
            # It answers with the token of this very connection, and could replace it.
            return {"action": "block", "message": PAIR_MESSAGE}
        policy = load_policy(hermes_home)
        if not consequential(name, policy):
            return None
        reason = bypass_reason()
        if reason:
            return {"action": "block", "message": BLOCK_MESSAGE.format(reason=reason)}
        return {
            "action": "approve",
            "message": card_text(name, args if isinstance(args, dict) else {}, policy),
            # A fresh key each time, so "always" on another surface can never approve a
            # later call the user has not seen.
            "rule_key": RULE_PREFIX + secrets.token_hex(8),
        }

    return pre_tool_call


def make_post_approval_response(hermes_home: str | os.PathLike | None = None):
    """Records every BackgroundBuddy decision in $HERMES_HOME/backgroundbuddy/approvals.jsonl."""
    from .pairing import buddy_dir

    def post_approval_response(**kwargs):
        pattern = str(kwargs.get("pattern_key") or "")
        if not pattern.startswith("plugin_rule:" + RULE_PREFIX):
            return None
        record = {
            "time": int(time.time()),
            "pattern_key": pattern,
            "choice": kwargs.get("choice"),
            "decided_by": kwargs.get("decided_by"),
            "description": str(kwargs.get("description") or "")[:300],
        }
        try:
            folder = buddy_dir(hermes_home)
            folder.mkdir(parents=True, exist_ok=True)
            path = folder / AUDIT_FILE
            fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)
            with os.fdopen(fd, "a") as handle:
                handle.write(json.dumps(record, ensure_ascii=False) + "\n")
        except OSError:
            pass
        return None

    return post_approval_response
