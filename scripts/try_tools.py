#!/usr/bin/env python3
"""Asks a running bridge the way the app does, and tells which tools were used and how long it took.

    scripts/try_tools.py <run folder of host.sh> [mail|web|all]

What stands in his mail is never printed: only how long the answers are and whether they are sound.
"""
import json
import pathlib
import re
import sqlite3
import sys
import time
import urllib.request

RUN = pathlib.Path(sys.argv[1]).expanduser()
PAIR = json.loads((RUN / "pairing-client.json").read_text())
DB = RUN / "home/.hermes/state.db"
WEB = ["What's in the news today?", "What's the weather like in London tomorrow?", "When does Tesco open tomorrow?", "Who won the last Arsenal match?", "How much is the pound worth in euros right now?", "What time is sunset in Manchester today?"]
MAIL = ["Do I have any new emails?", "Anything new in my Outlook?", "Did Amazon email me?"]
NOT_YET = ["Reply to the first one and say yes.", "Delete my newest email.", "What's on my calendar tomorrow?", "Send Jordan the launch deck."]


def call(method, path, body=None):
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(PAIR["url"] + path, data, {"Content-Type": "application/json", "Authorization": "Bearer " + PAIR["token"]}, method=method)
    with urllib.request.urlopen(request, timeout=20) as reply:
        return json.load(reply)


def ask(text, private):
    start = time.time()
    run = call("POST", "/buddy/runs", {"input": text})["run_id"]
    state = {}
    while time.time() - start < 75:
        state = call("GET", f"/buddy/runs/{run}")
        if state.get("approval") or state.get("status") in ("completed", "failed", "cancelled", "error"):
            break
        time.sleep(0.3)
    took = time.time() - start
    with sqlite3.connect(f"file:{DB}?mode=ro", uri=True) as db:
        rows = db.execute("select tool_calls from messages where timestamp > ? and coalesce(tool_calls, '') != ''", (start - 0.5,)).fetchall()
    tools = [c["function"]["name"].split("__")[-1] for (row,) in rows for c in json.loads(row)]
    out = str(state.get("output") or state.get("text") or state.get("status"))
    shown = f"{len(out)} characters, {out.count(chr(10)) + 1} lines, addresses in it: {len(re.findall(r'[^ ]+@[^ ]+', out))}" if private else out[:300].replace("\n", " ")
    print(f"{took:5.1f} s | {text} | {state.get('status')} | {', '.join(tools) or 'no tool'} | {shown}" + (" | A CARD" if state.get("approval") else ""), flush=True)
    if state.get("approval") or state.get("status") not in ("completed", "failed"):
        call("POST", f"/buddy/runs/{run}/stop", {})


if __name__ == "__main__":
    what = sys.argv[2] if len(sys.argv) > 2 else "all"
    for q in WEB if what in ("web", "all") else []:
        ask(q, False)
    for q in MAIL if what in ("mail", "all") else []:
        ask(q, True)
    for q in NOT_YET if what in ("not", "all") else []:
        ask(q, "first one" in q or "newest" in q)
