import json

from backgroundbuddy import policy


def test_read_only_tools_are_left_alone():
    for name in [
        "read_file",
        "search_files",
        "list_notes",
        "get_calendar",
        "search_gmail_messages",
        "mcp__google_workspace__list_events",
        "web_search",
        "web_fetch",
        "get_settings",
    ]:
        assert policy.classify(name) == "read", name
        assert not policy.consequential(name), name


def test_tools_that_change_things_are_consequential():
    for name in [
        "send_email",
        "post_message",
        "delete_file",
        "write_file",
        "create_event",
        "update_doc",
        "mcp__slack__send_message",
        "reply_to_thread",
        "schedule_event",
        "add_comment",
    ]:
        assert policy.classify(name) == "write", name
        assert policy.consequential(name), name


def test_unknown_tools_are_treated_as_consequential():
    # a tool whose name says nothing could do anything: fail safe, show a card
    for name in ["terminal", "execute_code", "browser_exec", "patch", "backgroundbuddy_pair"]:
        assert policy.classify(name) == "unknown", name
        assert policy.consequential(name), name


def test_policy_file_can_say_more(tmp_path):
    folder = tmp_path / "backgroundbuddy"
    folder.mkdir(parents=True)
    (folder / "policy.json").write_text(
        json.dumps({"read_verbs": ["sync"], "write_tools": ["list_notes"]})
    )
    loaded = policy.load_policy(tmp_path)
    assert policy.classify("sync_files", loaded) == "read"
    assert policy.classify("list_notes", loaded) == "write"


def test_card_names_the_action_and_what_it_will_use():
    text = policy.card_text(
        "mcp__slack__send_message", {"channel": "#ops", "text": "deploy now"}
    )
    lines = text.splitlines()
    assert lines[0] == "Send message"
    assert "channel: #ops" in text
    assert "text: deploy now" in text


def test_card_long_values_are_cut_but_marked():
    text = policy.card_text("send_email", {"body": "x" * 1000})
    line = next(row for row in text.splitlines() if row.startswith("body:"))
    assert line.endswith("…")
    assert len(line) < 450


def test_hook_only_acts_on_buddy_sessions(monkeypatch, tmp_path):
    monkeypatch.setattr(policy, "bypass_reason", lambda: None)
    hook = policy.make_pre_tool_call(hermes_home=tmp_path)
    assert hook(tool_name="send_email", args={}, session_id="other-chat") is None
    assert hook(tool_name="read_file", args={}, session_id="backgroundbuddy") is None
    out = hook(tool_name="send_email", args={"to": "jordan"}, session_id="backgroundbuddy")
    assert out["action"] == "approve"
    assert out["message"].startswith("Send email")
    assert out["rule_key"].startswith("backgroundbuddy:")


def test_each_card_gets_a_fresh_rule_key(monkeypatch, tmp_path):
    # so an "always" on another surface can never approve a later, unseen call
    monkeypatch.setattr(policy, "bypass_reason", lambda: None)
    hook = policy.make_pre_tool_call(hermes_home=tmp_path)
    first = hook(tool_name="send_email", args={}, session_id="backgroundbuddy")
    second = hook(tool_name="send_email", args={}, session_id="backgroundbuddy")
    assert first["rule_key"] != second["rule_key"]


def test_without_a_human_gate_the_call_is_blocked_not_allowed(monkeypatch, tmp_path):
    monkeypatch.setattr(policy, "bypass_reason", lambda: "approvals mode is off")
    hook = policy.make_pre_tool_call(hermes_home=tmp_path)
    out = hook(tool_name="send_email", args={"to": "jordan"}, session_id="backgroundbuddy")
    assert out["action"] == "block"
    assert "approvals mode is off" in out["message"]
    assert "BLOCKED" in out["message"]


def test_approval_decisions_are_recorded(tmp_path):
    record = policy.make_post_approval_response(tmp_path)
    assert record(pattern_key="plugin_rule:other:1", choice="once") is None  # not ours
    record(
        pattern_key="plugin_rule:backgroundbuddy:abcd",
        choice="once",
        decided_by="human",
        description="Send email\nto jordan",
    )
    lines = (tmp_path / "backgroundbuddy" / "approvals.jsonl").read_text().splitlines()
    assert len(lines) == 1
    saved = json.loads(lines[0])
    assert saved["choice"] == "once"
    assert saved["description"] == "Send email\nto jordan"


def _fake_approval(monkeypatch):
    import sys
    import types

    approval = types.ModuleType("approval")
    approval.__path__ = []
    context = types.ModuleType("approval.context")
    gate = types.ModuleType("approval.gate")
    approval.context = context
    approval.gate = gate
    monkeypatch.setitem(sys.modules, "approval", approval)
    monkeypatch.setitem(sys.modules, "approval.context", context)
    monkeypatch.setitem(sys.modules, "approval.gate", gate)
    return context, gate


def test_bypass_reason_mirrors_the_gate_predicate(monkeypatch):
    context, gate = _fake_approval(monkeypatch)
    # same predicate shape as Hermes: off, /yolo, --yolo, unattended turn
    gate._bypass_honoured = lambda mode: mode == "off" or gate.is_current_session_yolo_enabled()
    gate.is_current_session_yolo_enabled = lambda: False

    context._get_approval_mode = lambda: "manual"
    assert policy.bypass_reason() is None

    context._get_approval_mode = lambda: "off"
    assert policy.bypass_reason() == "approvals mode is off"

    context._get_approval_mode = lambda: "manual"
    gate.is_current_session_yolo_enabled = lambda: True
    assert "bypassed" in policy.bypass_reason()


def test_bypass_reason_handles_a_gate_without_the_predicate(monkeypatch):
    context, gate = _fake_approval(monkeypatch)
    context._get_approval_mode = lambda: "off"
    gate.is_current_session_yolo_enabled = lambda: False
    assert policy.bypass_reason() == "approvals mode is off"
    context._get_approval_mode = lambda: "manual"
    gate.is_current_session_yolo_enabled = lambda: True
    assert policy.bypass_reason() == "this chat is in YOLO mode"


def test_a_compressed_session_is_still_a_buddy_session(monkeypatch, tmp_path):
    # after a context compression Hermes gives the run a fresh session id (no prefix) but the
    # compression-stable conversation_id (the lineage root) stays "backgroundbuddy"
    monkeypatch.setattr(policy, "bypass_reason", lambda: None)
    hook = policy.make_pre_tool_call(hermes_home=tmp_path)
    out = hook(
        tool_name="buddy_send_note",
        args={"text": "x"},
        session_id="20261224_101500_ab12cd",
        conversation_id="backgroundbuddy",
    )
    assert out is not None and out["action"] == "approve"
    # a compressed child of some other conversation is left alone
    assert hook(tool_name="buddy_send_note", args={}, session_id="20261224_101500_ab12cd") is None
    assert hook(tool_name="buddy_send_note", args={}, session_id="x", conversation_id="other") is None


def test_pairing_is_never_done_from_the_desktop():
    # its answer holds the token of the connection that asks
    hook = policy.make_pre_tool_call()
    verdict = hook(tool_name=policy.PAIR_TOOL, args={"port": 9876}, session_id="backgroundbuddy")
    assert verdict["action"] == "block"
    assert hook(tool_name=policy.PAIR_TOOL, args={}, session_id="telegram-1") is None


def test_every_tool_works_the_way_hermes_calls_it(tmp_path, monkeypatch):
    """Hermes calls a handler with the arguments and some keywords, never with its context."""
    import backgroundbuddy

    monkeypatch.setenv("HERMES_HOME", str(tmp_path))
    monkeypatch.setattr(backgroundbuddy, "ensure_bridge", lambda *_: None)
    tools = {}

    class Context:
        def register_tool(self, *, name, handler, **_):
            tools[name] = handler

        def register_hook(self, *_):
            pass

    backgroundbuddy.register(Context())
    answer = json.loads(tools[policy.PAIR_TOOL]({"port": 9876}, session_id="s", task_id="t"))
    assert answer["bridge_running"] is True
