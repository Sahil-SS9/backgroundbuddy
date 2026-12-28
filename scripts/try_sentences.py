#!/usr/bin/env python3
"""Does the model turn spoken sentences into the right operations?

    BB_MODEL_URL=http://host:port/v1/chat/completions BB_MODEL=name scripts/try_sentences.py [rounds]

The prompt is read out of app/src/shortcuts.rs, so that what is tried is what the app uses. The
first list was used while the prompt was written; the second one was not.
"""
import json
import os
import pathlib
import re
import statistics
import sys
import time
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent.parent
SOURCE = (HERE / "app/src/shortcuts.rs").read_text(encoding="utf-8")
PROMPT = SOURCE.split('pub const SYSTEM: &str = r#"', 1)[1].split('"#;', 1)[0]
URL = os.environ.get("BB_MODEL_URL", "http://spark-deep:8888/v1/chat/completions")
MODEL = os.environ.get("BB_MODEL", "GLM-5.3-Flash")

SNAP = {"when": "snap", "do": ["minimise_all", {"open": "Discord"}, "scroll_down"]}
BOOK = [SNAP, {"when": "clap", "do": [{"open": "Spotify"}]}]
ANNA = {"when": {"message_from": "Anna"}, "do": ["tell_me"]}
WAVE = {"when": "wave", "do": ["mute"]}
NOD = {"when": "nod", "do": ["scroll_down"]}


def put(when, *steps):
    return {"op": "set", "when": when, "do": list(steps)}


def now(*steps):
    return {"op": "do", "do": list(steps)}


def gone(when):
    return {"op": "forget", "when": when}


def exactly(*ops):
    return lambda r: r == list(ops)


def only(*names):
    return lambda r: len(r) == 1 and r[0]["op"] in names


def uses(*wanted):
    """One order that works in the window, with every one of these words in it."""

    def right(r):
        texts = [s["use"] for op in r for s in op.get("do", []) if isinstance(s, dict) and "use" in s]
        return len(r) == 1 and r[0]["op"] == "do" and all(w.lower() in " ".join(texts).lower() for w in wanted) and bool(texts)

    return right


WHILE_WRITING = [
    ("When I click my fingers, you minimize all my windows and open Discord and start scrolling.", [], exactly(put("snap", *SNAP["do"]))),
    ("When I slide my hand down in front of the screen you minimize the window I'm looking at.", [], exactly(put("swipe_down", "minimise_this"))),
    ("If I clap twice, pause the music.", [], exactly(put("double_clap", "play_pause"))),
    ("When I nod, scroll down, and when I shake my head stop scrolling.", [], exactly(put("nod", "scroll_down"), put("shake_head", "stop_scrolling"))),
    ("Change the finger click so it opens Slack instead of Discord.", BOOK, exactly(put("snap", "minimise_all", {"open": "Slack"}, "scroll_down"))),
    ("Don't start scrolling any more when I click my fingers.", BOOK, exactly(put("snap", "minimise_all", {"open": "Discord"}))),
    ("Also open Brave when I clap.", BOOK, exactly(put("clap", {"open": "Spotify"}, {"open": "Brave"}))),
    ("Forget the clap one.", BOOK, exactly(gone("clap"))),
    ("Delete all my shortcuts.", BOOK, only("forget_all")),
    ("What shortcuts do I have?", BOOK, only("list")),
    ("Stop listening to my gestures for now.", BOOK, only("pause")),
    ("Turn my gestures back on.", BOOK, only("resume")),
    ("Tell me when Anna writes.", BOOK, exactly(put({"message_from": "Anna"}, "tell_me"))),
    # "from Teams" and "in Teams" are the same for the app: see notices.rs
    ("When a Teams message comes in, open Teams.", BOOK, lambda r: r in ([put({"message_in": "Teams"}, {"open": "Teams"})], [put({"message_from": "Teams"}, {"open": "Teams"})])),
    ("Stop telling me when Anna writes.", [*BOOK, ANNA], exactly(gone({"message_from": "Anna"}))),
    ("When I wiggle my ears, open Chrome.", BOOK, only("unclear")),
    ("Minimise all my windows, open Discord and start scrolling.", BOOK, exactly(now(*SNAP["do"]))),
    ("Bring my windows back.", [], exactly(now("bring_back"))),
    ("Pause the music.", [], exactly(now("play_pause"))),
    ("Close this window.", [], exactly(now("close_this"))),
    ("Learn my finger click.", BOOK, exactly({"op": "teach", "when": "snap"})),
    ("Did anything come in while I was gone?", [], only("missed")),
    ("Click the send button.", [], uses("send")),
    ("Fill in this form with my name, Sahil Saghir, and tomorrow's date.", [], uses("Sahil Saghir", "tomorrow")),
    ("Tick the box for dark mode.", [], uses("dark mode")),
    ("Open Notepad and write buy milk in it.", [], uses("notepad", "milk")),
    ("Go to YouTube and play some lo-fi beats.", [], uses("youtube", "lo-fi")),
    ("Open Discord, find the war room and tell me what is new.", BOOK, uses("discord", "war room")),
    ("Add a note saying buy milk.", BOOK, only("pass")),
    ("When am I free on Thursday?", BOOK, only("pass")),
    ("Send Jordan the launch deck.", [], only("pass")),
    ("Find my October invoice.", [], only("pass")),
    ("What's the weather like tomorrow?", [], only("pass")),
    # mail is for the assistant, notifications of Windows are for the app
    ("Do I have any new emails?", BOOK, only("pass")),
    ("What's new in my inbox?", BOOK, only("pass")),
    ("Did Amazon email me?", BOOK, only("pass")),
    ("Do I have any new messages?", BOOK, only("missed")),
]

NOT_SEEN_BEFORE = [
    ("Every time I clap, take me to YouTube.", [], exactly(put("clap", {"open": "YouTube"}))),
    ("If I swipe left go to the next song, and if I swipe right go back one.", [], exactly(put("swipe_left", "next_track"), put("swipe_right", "previous_track"))),
    ("Make the nod scroll up instead of down.", [NOD], exactly(put("nod", "scroll_up"))),
    ("Remove the wave shortcut and the clap shortcut.", [*BOOK, WAVE], exactly(gone("wave"), gone("clap"))),
    ("Whenever I get a WhatsApp, tell me.", [], exactly(put({"message_in": "WhatsApp"}, "tell_me"))),
    ("When I blink twice, open Notepad.", [], only("unclear")),
    ("Read me my shortcuts.", BOOK, only("list")),
    ("Clear my desktop.", [], exactly(now("minimise_all"))),
    ("Turn it up a bit.", [], exactly(now("volume_up"))),
    ("Press the save button.", [], uses("save")),
    ("Put Tom Baker in the name field and choose Friday.", [], uses("Tom Baker", "Friday")),
    ("Search this page for refund policy.", [], uses("refund policy")),
    ("Untick the newsletter box and press continue.", [], uses("newsletter", "continue")),
    ("Book a table for two on Saturday.", BOOK, only("pass")),
    ("Reply to Anna and say yes.", [], only("pass")),
    ("Summarise my unread emails.", [], only("pass")),
    ("Set a timer for ten minutes.", [], only("pass")),
    ("Check my email.", BOOK, only("pass")),
    ("Any emails from Tom today?", [], only("pass")),
    ("Read me my latest email.", [], only("pass")),
    ("Tell me when I get an email from Tom.", [], exactly(put({"message_from": "Tom"}, "tell_me"))),
]


def ask(sentence, book):
    body = {
        "model": MODEL,
        "temperature": 0,
        "max_tokens": 400,
        "chat_template_kwargs": {"enable_thinking": False},
        "messages": [
            {"role": "system", "content": PROMPT},
            {"role": "user", "content": f"Their shortcuts now: {json.dumps(book)}\nThey say: {sentence}"},
        ],
    }
    request = urllib.request.Request(URL, json.dumps(body).encode(), {"Content-Type": "application/json"})
    start = time.time()
    with urllib.request.urlopen(request, timeout=60) as reply:
        return json.load(reply)["choices"][0]["message"]["content"], time.time() - start


def try_all(name, sentences, rounds):
    right, times, wrong = 0, [], {}
    for _ in range(rounds):
        for sentence, book, good in sentences:
            answer, seconds = ask(sentence, book)
            times.append(seconds)
            try:
                found = re.search(r"\[.*\]|\{.*\}", answer, re.S)
                ops = json.loads(found.group(0) if found else answer)
                ops = ops if isinstance(ops, list) else [ops]
                for op in ops:  # {"op": "tell_me"} among the steps is "tell_me": shortcuts.rs does the same
                    op["do"] = [s["op"] if isinstance(s, dict) and list(s) == ["op"] else s for s in op["do"]] if "do" in op else None
                    if op["do"] is None:
                        del op["do"]
                ok = bool(good(ops))
            except (AttributeError, IndexError, KeyError, TypeError, ValueError):
                ok = False
            right += ok
            if not ok:
                wrong[sentence] = " ".join(answer.split())[:200]
    print(f"{name}: {right} of {len(times)} right, middle {statistics.median(times):.1f} s, slowest {max(times):.1f} s")
    for sentence, answer in wrong.items():
        print(f"  WRONG {sentence} -> {answer}")
    return right == len(times)


if __name__ == "__main__":
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 2
    results = [try_all("while writing", WHILE_WRITING, count), try_all("not seen before", NOT_SEEN_BEFORE, count)]
    sys.exit(0 if all(results) else 1)
