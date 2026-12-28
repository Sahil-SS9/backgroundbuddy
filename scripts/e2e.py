#!/usr/bin/env python3
"""End-to-end checks against a throwaway Hermes started with scripts/host.sh.

Usage: scripts/e2e.py <run folder> [--bypass]

Talks to the gateway only through the BackgroundBuddy bridge, exactly as the desktop app
does, plus one direct Hermes call to prove other sessions are untouched.
"""
import json
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

RUN = Path(sys.argv[1])
BYPASS = "--bypass" in sys.argv
HERMES = f"http://127.0.0.1:{RUN.joinpath('port').read_text().strip()}"
HKEY = (RUN / "key").read_text().strip()
CLIENT = json.loads((RUN / "pairing-client.json").read_text())
BRIDGE = CLIENT["url"]
TOKEN = CLIENT["token"]
NOTES = RUN / "home/.hermes/buddy-policytools-notes.txt"

passed = failed = 0


def check(name, ok, detail=""):
    global passed, failed
    if ok:
        passed += 1
    else:
        failed += 1
    print(("PASS  " if ok else "FAIL  ") + name + (f"  [{detail}]" if detail else ""), flush=True)


def http(method, url, body=None, token=None, timeout=150):
    data = None if body is None else json.dumps(body).encode()
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(url, data=data, method=method, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as reply:
            return reply.status, json.loads(reply.read() or b"{}")
    except urllib.error.HTTPError as exc:
        raw = exc.read()
        try:
            return exc.code, json.loads(raw or b"{}")
        except ValueError:
            return exc.code, {"raw": raw[:200].decode("utf-8", "replace")}


def buddy(method, path, body=None, timeout=150):
    return http(method, BRIDGE + path, body, TOKEN, timeout)


def wait_up(url, seconds=90):
    end = time.time() + seconds
    while time.time() < end:
        try:
            with urllib.request.urlopen(url, timeout=2) as reply:
                if reply.status == 200:
                    return True
        except Exception:
            time.sleep(1)
    return False


def notes():
    return NOTES.read_text().splitlines() if NOTES.exists() else []


def run_and_follow(text, approve=None, seconds=420):
    """Starts a buddy run; waits for its card (if any); answers once/deny; returns (final, card)."""
    status, started = buddy("POST", "/buddy/runs", {"input": text})
    if status != 200:
        return {"status": f"start-failed: {status} {started}"}, None
    run_id = started["run_id"]
    card = None
    answered = False
    end = time.time() + seconds
    while time.time() < end:
        _, state = buddy("GET", f"/buddy/runs/{run_id}")
        approval = state.get("approval")
        if approval and card is None:
            card = approval
        if approval and not answered and approve is not None:
            answer = {"request_id": approval["request_id"], "choice": "once" if approve else "deny"}
            if approval.get("execution_generation") is not None:
                answer["execution_generation"] = approval["execution_generation"]
            code, reply = buddy("POST", f"/buddy/runs/{run_id}/approval", answer)
            if code == 200:
                answered = True
            elif "not pending" in str(reply).lower() or "409" in str(reply):
                pass  # answered too late; keep watching
        if state.get("status") in ("completed", "failed", "cancelled"):
            return state, card
        time.sleep(1.2)
    return {"status": "timeout", "output": ""}, card


# ------------------------------------------------------------------ wait for everything
print("waiting for the throwaway gateway and its bridge ...", flush=True)
if not wait_up(HERMES + "/health", 120):
    print("FAIL  gateway did not come up")
    sys.exit(2)
health = None
for _ in range(60):
    try:
        code, health = buddy("GET", "/buddy/health")
        if code == 200:
            break
    except Exception:
        pass
    health = None
    time.sleep(1)
if not health:
    print("FAIL  bridge did not come up")
    sys.exit(2)
print("bridge health:", health, flush=True)

if BYPASS:
    # approvals.mode: off  ->  a consequential call must be BLOCKED, never written
    state, card = run_and_follow("Add this note: bypass test note", approve=True)
    check("bypass: blocked, no card shown", card is None and state.get("status") == "completed",
          f"{state.get('status')} {str(state.get('output'))[:120]}")
    check("bypass: nothing was written", "bypass test note" not in notes())
    print(f"\n{passed} passed, {failed} failed")
    sys.exit(1 if failed else 0)

# ------------------------------------------------------------------ health + plain chat
check("bridge sees Hermes up", health.get("hermes") is True and health.get("ok") is True, str(health))

code, reply = buddy("POST", "/buddy/chat", {
    "system": "You tidy up text a person just dictated into their computer. Fix punctuation, "
              "capitalisation and filler words. Return only the finished text.",
    "user": "um so hello there this is a test",
}, timeout=200)
check("clean-up chat answers through the plugin LLM", code == 200 and len(reply.get("text", "")) > 3, str(reply)[:120])

code, reply = buddy("POST", "/buddy/transcribe", None)
check("bridge refuses an empty transcribe call cleanly", code in (400, 413), f"{code} {str(reply)[:80]}")

# ------------------------------------------------------------------ read tool: no card
state, card = run_and_follow("List the notes you have.", approve=None)
check("read-only tool: finishes without a card", state.get("status") == "completed" and card is None,
      f"{state.get('status')} {str(state.get('output'))[:100]}")

# ------------------------------------------------------------------ write tool: deny
before = notes()
state, card = run_and_follow("Add this note: e2e deny test.", approve=False)
check("write tool: a card appears", card is not None and "note" in card.get("description", "").lower(),
      str(card)[:150])
check("write tool: denying finishes the run", state.get("status") == "completed", str(state)[:120])
check("write tool: deny wrote nothing", notes() == before, str(notes()))
if card:
    # the card must show what the call will use, whatever wording the model chose for the note
    lines = card.get("description", "").splitlines()
    check("card text shows the arguments", len(lines) >= 2 and lines[1].startswith("text: ") and len(lines[1]) > 6,
          card.get("description", "")[:120])

# ------------------------------------------------------------------ write tool: approve
before = notes()
state, card = run_and_follow("Add this note: e2e approve test.", approve=True)
after = notes()
check("write tool: approving wrote exactly one new note", len(after) == len(before) + 1,
      f"before={before} after={after}")

# ------------------------------------------------------------------ other sessions stay untouched
status, started = http("POST", HERMES + "/v1/runs", {"input": "Add this note: non buddy test."}, HKEY)
run_id = started.get("run_id")
saw_card = False
final = {}
if run_id:
    end = time.time() + 240
    while time.time() < end:
        _, state = http("GET", HERMES + f"/v1/runs/{run_id}", None, HKEY)
        if state.get("approval"):
            saw_card = True
            # answer directly so the test does not hang if the model asks anyway
            ap = state["approval"]
            answer = {"request_id": ap.get("prompt_id") or ap.get("request_id"), "choice": "once"}
            if ap.get("execution_generation") is not None:
                answer["execution_generation"] = ap["execution_generation"]
            http("POST", HERMES + f"/v1/runs/{run_id}/approval", answer, HKEY)
        if state.get("status") in ("completed", "failed", "cancelled"):
            final = state
            break
        time.sleep(1.2)
check("a non-buddy session is not carded by this plugin", not saw_card and final.get("status") == "completed",
      f"card={saw_card} status={final.get('status')}")
check("non-buddy write went through", any("non buddy test" in line for line in notes()), str(notes()))

print(f"\n{passed} passed, {failed} failed")
sys.exit(1 if failed else 0)
