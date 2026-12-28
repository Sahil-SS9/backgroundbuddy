"""The loopback HTTP bridge between the BackgroundBuddy desktop app and Hermes.

The desktop app talks only to this bridge, with its pairing token (never the Hermes API
key). The bridge offers a small fixed set of calls:

    GET  /buddy/health                  -> {"ok", "hermes", "version"}
    POST /buddy/wake                    -> {"ok": true}   (wakes the speech service)
    POST /buddy/transcribe   (raw WAV)  -> {"text"}
    POST /buddy/chat                    -> {"text"}
          body: {"system": str, "user": str, "image_png": base64 (optional)}
    POST /buddy/runs                    -> {"run_id"}
          body: {"input": str}
    GET  /buddy/runs/<id>               -> {"status", "output", "approval"}
    POST /buddy/runs/<id>/approval      -> {"ok": true}
          body: {"request_id": str, "choice": "once"|"deny", "execution_generation": int?}
    POST /buddy/runs/<id>/stop          -> {"ok": true}

``complete`` does clean-up, rewrites and picture questions with the user's model through
the plugin LLM facade (no tools). ``transcribe`` turns speech into text through the
plugin media facade. Runs go to Hermes's own ``/v1/runs`` API.
"""
from __future__ import annotations

import base64
import hmac
import json
import os
import re
import struct
import tempfile
import threading
import time
from urllib import error as urlerror
from urllib import parse as urlparse
from urllib import request as urlrequest

try:  # part of the plugin
    from .voices import VOICE, VoiceError
except ImportError:  # pragma: no cover - loaded as a plain module
    from voices import VOICE, VoiceError  # type: ignore

VERSION = "0.1.0"
# Speech services on a graphics card give the card back after a while and are slow to return.
SLEEPS_AFTER = 40
# A third of a second without a sound, 16 kHz mono.
SILENCE = (
    struct.pack("<4sI8sIHHIIHH4sI", b"RIFF", 36 + 10_240, b"WAVEfmt ", 16, 1, 1, 16_000, 32_000,
                2, 16, b"data", 10_240)
    + bytes(10_240)
)
BUDDY_SESSION = "backgroundbuddy"
# Goes with every spoken request. It only shapes how the model behaves: what needs a yes is
# decided in policy.py, whatever is written here.
BUDDY_INSTRUCTIONS = (
    "The person is talking to you from their desktop, so answer in one or two short sentences. "
    "When something they ask for changes, sends or deletes anything, just call the tool: their "
    "computer then shows them a card, and they decide there. Never ask for permission in text. "
    "A no on a card is only about that one call: do not repeat it in the same turn, but when "
    "they ask again in a new message, that is a new request, so call the tool again. "
    "You run on a different computer from theirs: unless one of your tools says so, you cannot "
    "open, see or click anything on their screen. When they ask for something that none of your "
    "tools does, say in one sentence that you cannot do that yet. Never write a note about it "
    "instead, and never say or write that something was done when no tool did it."
)
# After this long without a request the next one begins a new conversation. A follow-up ("and the
# day after?") still knows what it is about, but what he read in his mail this morning does not
# lie beside every search of the afternoon, and short conversations are answered quicker.
TALK_IS_OVER = 5 * 60
MAX_AUDIO = 30 * 1024 * 1024
MAX_JSON = 2 * 1024 * 1024
MAX_IMAGE = 15 * 1024 * 1024
# Smaller models take one "no" for a standing refusal and stop asking. Said right beside the
# next request, this is what they go by.
AFTER_A_NO = (
    "\n\n[From their computer: this is a new request. The earlier no on a card was only about "
    "that earlier call. If one of your tools does exactly this, call it; the card asks them. "
    "If none does, say so and call nothing.]"
)


class BridgeError(Exception):
    """A refusal the desktop app sees as a readable message."""


class Bridge:
    def __init__(
        self,
        *,
        token: str,
        hermes_url: str,
        api_key: str,
        complete=None,
        transcribe=None,
        voices=None,
        host: str = "127.0.0.1",
        port: int = 8765,
        session_id: str = BUDDY_SESSION,
    ) -> None:
        self.token = token
        self.hermes_url = hermes_url.rstrip("/")
        self.api_key = api_key
        self.complete = complete
        self.transcribe = transcribe
        self.voices = voices
        self.voice = ""  # the last one that was asked for
        self.host = host
        self.port = int(port)
        self.session_name = session_id
        self.session_id = session_id
        self.last_request = float("-inf")
        self.page = None  # something that was drawn and is still to be shown
        self.said_no = False  # has a card been declined in this conversation?
        self.last_heard = float("-inf")
        self._httpd = None
        self._thread: threading.Thread | None = None

    # ------------------------------------------------------------ lifecycle

    def start(self) -> "Bridge":
        """Starts the loopback server on a daemon thread and returns self."""
        bridge = self
        from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

        class Handler(BaseHTTPRequestHandler):
            server_version = "BackgroundBuddyBridge/" + VERSION
            def log_message(self, *_args):
                pass

            def do_GET(self):
                bridge._serve(self, "GET")

            def do_POST(self):
                bridge._serve(self, "POST")

        class Server(ThreadingHTTPServer):
            daemon_threads = True

        self._httpd = Server((self.host, self.port), Handler)
        self.port = self._httpd.server_address[1]
        self._thread = threading.Thread(
            target=self._httpd.serve_forever, name="backgroundbuddy-bridge", daemon=True
        )
        self._thread.start()
        return self

    def stop(self) -> None:
        if self._httpd is not None:
            self._httpd.shutdown()
            self._httpd.server_close()
            self._httpd = None

    # ------------------------------------------------------------ HTTP plumbing

    def _serve(self, handler, method: str) -> None:
        path = urlparse.urlsplit(handler.path).path
        try:
            length = int(handler.headers.get("Content-Length") or 0)
        except ValueError:
            return self._reply(handler, 400, {"error": "bad Content-Length"})
        if length < 0 or length > MAX_AUDIO + MAX_JSON:
            return self._reply(handler, 413, {"error": "request too large"})
        body = handler.rfile.read(length) if length else b""
        auth = handler.headers.get("Authorization", "")
        expected = "Bearer " + self.token
        if not hmac.compare_digest(auth.encode(), expected.encode()):
            return self._reply(handler, 401, {"error": "bad or missing pairing token"})
        try:
            status, payload = self._route(method, path, body)
        except BridgeError as exc:
            status, payload = 400, {"error": str(exc)}
        except Exception as exc:  # never leak the API key or a traceback to the app
            status, payload = 500, {"error": f"the bridge failed ({type(exc).__name__})"}
        self._reply(handler, status, payload)

    @staticmethod
    def _reply(handler, status: int, payload: dict) -> None:
        data = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        handler.send_response(status)
        handler.send_header("Content-Type", "application/json; charset=utf-8")
        handler.send_header("Content-Length", str(len(data)))
        handler.end_headers()
        try:
            handler.wfile.write(data)
        except OSError:
            pass

    # ------------------------------------------------------------ routes

    def _route(self, method: str, path: str, body: bytes):
        if method == "GET" and path == "/buddy/health":
            return 200, {"ok": True, "hermes": self.hermes_up(), "version": VERSION}
        if method == "POST" and path == "/buddy/transcribe":
            return 200, self.handle_transcribe(body)
        if method == "GET" and path == "/buddy/voices":
            return 200, {"voices": self.voices.list() if self.voices else []}
        if method == "POST" and path == "/buddy/speak":
            return 200, self.handle_speak(self._json(body))
        if method == "POST" and path == "/buddy/wake":
            return 200, self.handle_wake()
        if method == "POST" and path == "/buddy/chat":
            return 200, self.handle_chat(self._json(body))
        if method == "POST" and path == "/buddy/runs":
            return 200, self.handle_start_run(self._json(body))
        match = re.fullmatch(r"/buddy/runs/([A-Za-z0-9_\-]+)", path)
        if method == "GET" and match:
            return 200, self.handle_run_state(match.group(1))
        match = re.fullmatch(r"/buddy/runs/([A-Za-z0-9_\-]+)/approval", path)
        if method == "POST" and match:
            return 200, self.handle_approval(match.group(1), self._json(body))
        match = re.fullmatch(r"/buddy/runs/([A-Za-z0-9_\-]+)/stop", path)
        if method == "POST" and match:
            return 200, self.handle_stop(match.group(1))
        raise BridgeError(f"no such call: {method} {path}")

    @staticmethod
    def _json(body: bytes) -> dict:
        try:
            data = json.loads(body.decode("utf-8") or "{}")
        except (ValueError, UnicodeDecodeError):
            raise BridgeError("the request was not valid JSON")
        if not isinstance(data, dict):
            raise BridgeError("the request must be a JSON object")
        return data

    # ------------------------------------------------------------ handlers

    def handle_wake(self) -> dict:
        """The person has just started to talk. A speech service that went to sleep needs a
        few seconds, so it gets a moment of silence now and is awake when they stop."""
        now = time.monotonic()
        if self.transcribe is not None and now - self.last_heard > SLEEPS_AFTER:
            self.last_heard = now
            threading.Thread(target=self._wake, daemon=True).start()
        return {"ok": True}

    def _wake(self) -> None:
        try:
            self.handle_transcribe(SILENCE)
        except Exception:  # noqa: BLE001, S110 - the real recording will say what is wrong
            pass
        try:
            if self.voices is not None and not self.voice.startswith("el:"):
                self.voices.speak("Yes.", self.voice)  # its first words are slow as well
        except Exception:  # noqa: BLE001, S110
            pass

    def handle_transcribe(self, wav: bytes) -> dict:
        self.last_heard = time.monotonic()
        if self.transcribe is None:
            raise BridgeError("this bridge has no transcriber configured")
        if len(wav) > MAX_AUDIO:
            raise BridgeError("the recording is too large")
        if not wav.startswith(b"RIFF"):
            raise BridgeError("expected a WAV file")
        handle = tempfile.NamedTemporaryFile(suffix=".wav", delete=False)
        try:
            handle.write(wav)
            handle.close()
            text = self.transcribe(handle.name)
        finally:
            try:
                os.unlink(handle.name)
            except OSError:
                pass
        return {"text": (text or "").strip()}

    def handle_speak(self, body: dict) -> dict:
        """Words as a WAV file, for the app to play."""
        text = str(body.get("text") or "").strip()
        voice = str(body.get("voice") or "")
        if not text:
            raise BridgeError("nothing to say")
        if len(text) > 1500:
            raise BridgeError("that is too long to say")
        if not VOICE.fullmatch(voice):
            raise BridgeError("there is no such voice")
        if self.voices is None:
            raise BridgeError("this bridge has no voice configured")
        self.voice = voice
        try:
            wav = self.voices.speak(text, voice)
        except VoiceError as problem:
            raise BridgeError(str(problem)) from problem
        return {"wav": base64.b64encode(wav).decode("ascii")}

    def handle_chat(self, body: dict) -> dict:
        user = str(body.get("user") or "").strip()
        system = str(body.get("system") or "")
        if not user:
            raise BridgeError("nothing to ask")
        if len(user) + len(system) > 100_000:
            raise BridgeError("that text is too long")
        image = None
        if body.get("image_png"):
            try:
                image = base64.b64decode(str(body["image_png"]), validate=True)
            except ValueError:
                raise BridgeError("image_png is not valid base64")
            if len(image) > MAX_IMAGE:
                raise BridgeError("the picture is too large")
        if self.complete is None:
            raise BridgeError("this bridge has no language model configured")
        text = self.complete(system, user, image)
        return {"text": (text or "").strip()}

    def handle_start_run(self, body: dict) -> dict:
        text = str(body.get("input") or "").strip()
        if not text:
            raise BridgeError("nothing to send")
        if len(text) > 8000:
            raise BridgeError("that request is too long")
        now = time.monotonic()
        if now - self.last_request > TALK_IS_OVER:
            # the beginning of the name is what puts a card in front of its actions (policy.py)
            self.session_id = f"{self.session_name}-{time.time_ns() // 1_000_000}"
            self.said_no = False
        self.last_request = now
        result = self._hermes(
            "POST",
            "/v1/runs",
            {
                "input": text + (AFTER_A_NO if self.said_no else ""),
                "session_id": self.session_id,
                "instructions": BUDDY_INSTRUCTIONS,
            },
        )
        run_id = result.get("run_id")
        if not run_id:
            raise BridgeError("Hermes did not return a run id")
        return {"run_id": str(run_id)}

    def show(self, title: str, name: str, page: str) -> None:
        """The app gets it with the next answer about the run, and only once."""
        self.page = {"title": title, "name": name, "html": page}

    def handle_run_state(self, run_id: str) -> dict:
        result = self._hermes("GET", f"/v1/runs/{run_id}")
        page, self.page = self.page, None
        approval = None
        pending = result.get("approval")
        if not pending:
            # current Hermes lists pending prompts in ``pending_controls``
            for control in result.get("pending_controls") or []:
                if isinstance(control, dict) and control.get("kind") == "approval":
                    pending = control
                    break
        if isinstance(pending, dict) and pending:
            approval = {
                "request_id": str(pending.get("request_id") or pending.get("prompt_id") or ""),
                "execution_generation": pending.get("execution_generation"),
                "description": str(pending.get("description") or ""),
                "tool": str(pending.get("tool") or pending.get("command") or ""),
            }
        return {
            "status": str(result.get("status") or ""),
            "output": str(result.get("output") or ""),
            "approval": approval,
            "page": page,
        }

    def handle_approval(self, run_id: str, body: dict) -> dict:
        choice = body.get("choice")
        if choice not in ("once", "deny"):
            raise BridgeError("choice must be 'once' or 'deny'")
        request_id = str(body.get("request_id") or "")
        if not request_id:
            raise BridgeError("request_id is missing")
        answer = {"request_id": request_id, "choice": choice}
        if body.get("execution_generation") is not None:
            answer["execution_generation"] = body["execution_generation"]
        self._hermes("POST", f"/v1/runs/{run_id}/approval", answer)
        self.said_no = self.said_no or choice == "deny"
        return {"ok": True}

    def handle_stop(self, run_id: str) -> dict:
        self._hermes("POST", f"/v1/runs/{run_id}/stop", {})
        return {"ok": True}

    # ------------------------------------------------------------ Hermes API

    def hermes_up(self) -> bool:
        try:
            with urlrequest.urlopen(self.hermes_url + "/health", timeout=2) as reply:
                return 200 <= reply.status < 300
        except Exception:
            return False

    def _hermes(self, method: str, path: str, body: dict | None = None, timeout: float = 60.0) -> dict:
        data = None if body is None else json.dumps(body).encode("utf-8")
        request = urlrequest.Request(
            self.hermes_url + path,
            data=data,
            method=method,
            headers={
                "Authorization": "Bearer " + self.api_key,
                "Content-Type": "application/json",
            },
        )
        try:
            with urlrequest.urlopen(request, timeout=timeout) as reply:
                return json.loads(reply.read().decode("utf-8") or "{}")
        except urlerror.HTTPError as exc:
            raw = exc.read().decode("utf-8", "replace")
            raise BridgeError(f"Hermes refused it ({exc.code}): {raw[:200]}")
        except Exception as exc:
            raise BridgeError(f"Hermes is not reachable ({type(exc).__name__})")
