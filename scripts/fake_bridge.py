#!/usr/bin/env python3
"""A stand-in BackgroundBuddy bridge for rehearsing the desktop app.

Records every call to a JSONL file and answers with canned replies.

Usage: fake_bridge.py <port> <log.jsonl>

BB_FAKE_WORDS: what every recording is heard as; with | in it, one after the other.
BB_FAKE_MEANT: the model's word for what is meant. BB_FAKE_SLOW: while this file exists,
hearing takes three seconds.
"""
import json
import os
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(sys.argv[1])
LOG = sys.argv[2]
lock = threading.Lock()
state = {"run": None, "transcribe": 0}

TRANSCRIPTS = ["um hello there this is a test", "make it shorter", "what is this thing"]


def record(entry):
    entry["time"] = round(time.time(), 3)
    with lock:
        with open(LOG, "a", encoding="utf-8") as handle:
            handle.write(json.dumps(entry, ensure_ascii=False) + "\n")


def really_hear(wav):
    """The rig's own speech service, for recordings with real words in them."""
    from urllib import request
    line = "bbrehearsal"
    head = f'--{line}\r\nContent-Disposition: form-data; name="file"; filename="a.wav"\r\nContent-Type: audio/wav\r\n\r\n'
    call = request.Request(os.environ["BB_REAL_STT"], head.encode() + wav + f"\r\n--{line}--\r\n".encode(), {"Content-Type": f"multipart/form-data; boundary={line}"})
    with request.urlopen(call, timeout=60) as reply:
        return str(json.load(reply).get("text", "")).strip()


def operate(body):
    """What to do on the screen: a small script, or the real model if BB_LIVE_MODEL is its address."""
    user = str(body.get("user", ""))
    model = os.environ.get("BB_LIVE_MODEL")
    if model:
        from urllib import request
        content = [{"type": "text", "text": user}]
        if body.get("image_png"):
            content.append({"type": "image_url", "image_url": {"url": "data:image/png;base64," + body["image_png"]}})
        ask = {"model": os.environ.get("BB_LIVE_NAME", "GLM-5.3-Flash"), "max_tokens": 500, "chat_template_kwargs": {"enable_thinking": False},
               "messages": [{"role": "system", "content": body["system"]}, {"role": "user", "content": content}]}
        call = request.Request(model + "/chat/completions", json.dumps(ask).encode(), {"Content-Type": "application/json"})
        with request.urlopen(call, timeout=60) as reply:
            answer = json.load(reply)["choices"][0]["message"]["content"]
        record({"path": "model", "answer": answer})
        return answer
    goal, done = user.split("What they want: ")[-1], user.split("Done so far: ")[-1]
    listed = user.split("On the screen:")[-1].split("Done so far:")[0]
    if "around" in goal:
        # never twice the same, or it is taken for something that does not work
        state["around"] = state.get("around", 0) + 1
        return json.dumps([{"do": "scroll", "way": "down"}, {"do": "scroll", "way": "up"}] + [{"do": "wait"}] * (1 + state["around"] % 3))
    if "enter" in goal:
        if "said yes" in done:
            return '[{"do":"done","say":"It is pressed"}]'
        return '[{"do":"keys","keys":"enter"}]'
    words = "hello from the screen"
    if words in done.split("What they want: ")[0]:
        return '[{"do":"done","say":"It is written"}]'
    field = [line for line in listed.splitlines() if "] edit" in line or "] document" in line]
    if field:
        return json.dumps([{"do": "type", "n": int(field[0][1:].split("]")[0]), "text": words}])
    if not body.get("image_png"):
        return '[{"do":"picture"}]'
    return json.dumps([{"do": "point", "x": 200, "y": 150, "on": "text", "kind": "field"}, {"do": "type", "text": words}])


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_args):
        pass

    def _reply(self, status, payload):
        data = json.dumps(payload).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def _body(self):
        length = int(self.headers.get("Content-Length") or 0)
        return self.rfile.read(length) if length else b""

    def do_GET(self):
        if self.headers.get("Authorization") != "Bearer t":
            return self._reply(401, {"error": "bad token"})
        if self.path == "/buddy/health":
            return self._reply(200, {"ok": True, "hermes": True, "version": "fake"})
        if self.path.startswith("/buddy/runs/"):
            run = state.get("run")
            if run:
                return self._reply(200, run)
        return self._reply(404, {"error": "no such path"})

    def do_POST(self):
        if self.headers.get("Authorization") != "Bearer t":
            return self._reply(401, {"error": "bad token"})
        raw = self._body()
        if self.path == "/buddy/transcribe" and os.environ.get("BB_REAL_STT"):
            text = really_hear(raw)
            record({"path": self.path, "bytes": len(raw), "text": text})
            return self._reply(200, {"text": text})
        if self.path == "/buddy/transcribe":
            with lock:
                index = state["transcribe"]
                state["transcribe"] += 1
            words = os.environ.get("BB_FAKE_WORDS")
            lines = words.split("|") if words else TRANSCRIPTS
            text = lines[min(index, len(lines) - 1)]
            slow = os.environ.get("BB_FAKE_SLOW")
            if slow and os.path.exists(slow):
                time.sleep(3)
            record({"path": self.path, "bytes": len(raw), "text": text})
            return self._reply(200, {"text": text})
        body = json.loads(raw or b"{}")
        if body.get("image_png"):
            import base64
            from pathlib import Path
            with lock:
                state["images"] = state.get("images", 0) + 1
                number = state["images"]
            Path(LOG).with_name(f"image-{number}.png").write_bytes(base64.b64decode(body["image_png"]))
        record({"path": self.path, "system": str(body.get("system", ""))[:60], "user": body.get("user", ""),
                "image_b64_len": len(body.get("image_png", "") or ""), "input": body.get("input", ""),
                "choice": body.get("choice"), "request_id": body.get("request_id")})
        if self.path == "/buddy/speak":
            import base64
            import io
            import wave
            sound = io.BytesIO()
            with wave.open(sound, "wb") as w:
                w.setnchannels(1), w.setsampwidth(2), w.setframerate(24000)
                w.writeframes(b"\0\0" * 24000)
            return self._reply(200, {"wav": base64.b64encode(sound.getvalue()).decode()})
        if self.path == "/buddy/chat" and "you operate a person's windows computer" in str(body.get("system", "")).lower():
            return self._reply(200, {"text": operate(body)})
        if self.path == "/buddy/chat" and os.environ.get("BB_REAL_STT"):
            return self._reply(200, {"text": operate(body)})
        if self.path == "/buddy/chat":
            if body.get("image_png"):
                return self._reply(200, {"text": "That is a marked area of the screen."})
            system = str(body.get("system", "")).lower()
            if "look after a person's computer" in system:
                said = str(body.get("user", "")).split("They say: ")[-1].lower()
                steps = '["minimise_all",{"open":"Notepad"},"scroll_down"]'
                answer = '[{"op":"pass"}]'
                if "when i say work mode" in said:
                    answer = '[{"op":"set","when":{"said":"work mode"},"do":' + steps + "}]"
                elif "when i click my fingers" in said:
                    answer = '[{"op":"set","when":"snap","do":' + steps + "}]"
                elif "in the name field" in said:
                    answer = '[{"op":"do","do":[{"use":"put Anna in the name field"}]}]'
                elif "which shortcuts" in said:
                    answer = '[{"op":"list"}]'
                return self._reply(200, {"text": answer})
            if "asks what they missed" in system:
                return self._reply(200, {"text": "Anna asks whether you are coming."})
            if "decide what the words are for" in system:
                return self._reply(200, {"text": os.environ.get("BB_FAKE_MEANT", "WRITE")})
            if "tidy" in system:
                return self._reply(200, {"text": "Hello there, this is a test."})
            if "rewrite" in system:
                return self._reply(200, {"text": "Short."})
            return self._reply(200, {"text": "An answer."})
        if self.path == "/buddy/runs":
            state["run"] = {
                "status": "waiting_for_approval",
                "output": "",
                "approval": {
                    "request_id": "p1",
                    "execution_generation": 1,
                    "description": "Send note\ntext: hello from rehearsal",
                    "tool": "send_note",
                },
            }
            return self._reply(200, {"run_id": "run_fake"})
        if self.path.endswith("/approval"):
            choice = body.get("choice")
            state["run"] = {
                "status": "completed",
                "output": "Done: nothing was sent." if choice == "deny" else "Done: the note was sent.",
                "approval": None,
            }
            return self._reply(200, {"ok": True})
        if self.path.endswith("/stop"):
            return self._reply(200, {"ok": True})
        return self._reply(404, {"error": "no such path"})


class Server(ThreadingHTTPServer):
    daemon_threads = True


print("fake bridge on", PORT, flush=True)
Server(("127.0.0.1", PORT), Handler).serve_forever()
