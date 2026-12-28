import base64
import io
import json
import threading
import time
import urllib.error
import urllib.request
import wave
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import pytest

from backgroundbuddy import policy
from backgroundbuddy.bridge import AFTER_A_NO, SILENCE, VERSION, Bridge, BridgeError


class FakeHermes:
    """A tiny stand-in for the Hermes API server."""

    def __init__(self):
        self.runs = {}
        self.answers = []
        self.next = 1
        outer = self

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
                return json.loads(self.rfile.read(length) or b"{}")

            def do_GET(self):
                if self.path == "/health":  # Hermes' health probe needs no key
                    return self._reply(200, {"status": "ok"})
                if self.headers.get("Authorization") != "Bearer hermes-key":
                    return self._reply(401, {"error": "auth"})
                if self.path.startswith("/v1/runs/"):
                    run = outer.runs.get(self.path.rsplit("/", 1)[-1])
                    if run is None:
                        return self._reply(404, {"error": "no such run"})
                    return self._reply(200, run)

            def do_POST(self):
                if self.headers.get("Authorization") != "Bearer hermes-key":
                    return self._reply(401, {"error": "auth"})
                body = self._body()
                if self.path == "/v1/runs":
                    run_id = f"run_{outer.next}"
                    outer.next += 1
                    outer.runs[run_id] = {"status": "running", "output": "", "session_id": body.get("session_id")}
                    outer.last_run_request = body
                    return self._reply(200, {"run_id": run_id})
                if self.path.endswith("/approval"):
                    run_id = self.path.split("/")[3]
                    outer.answers.append((run_id, body))
                    return self._reply(200, {"ok": True})
                if self.path.endswith("/stop"):
                    return self._reply(200, {"ok": True})
                return self._reply(404, {"error": "no such path"})

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.url = f"http://127.0.0.1:{self.server.server_address[1]}"
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()

    def close(self):
        self.server.shutdown()
        self.server.server_close()


@pytest.fixture
def hermes():
    fake = FakeHermes()
    yield fake
    fake.close()


@pytest.fixture
def calls():
    return {"complete": [], "transcribe": []}


@pytest.fixture
def bridge(hermes, calls):
    def complete(system, user, image):
        calls["complete"].append((system, user, image))
        return "  the answer  "

    def transcribe(path):
        with open(path, "rb") as handle:
            calls["transcribe"].append(handle.read()[:4])
        return " the words "

    started = Bridge(
        token="pair-token",
        hermes_url=hermes.url,
        api_key="hermes-key",
        complete=complete,
        transcribe=transcribe,
        port=0,
    ).start()
    yield started
    started.stop()


def call(bridge, path, *, method="GET", body=None, token="pair-token", raw=None):
    data = raw if raw is not None else (None if body is None else json.dumps(body).encode())
    request = urllib.request.Request(
        f"http://127.0.0.1:{bridge.port}{path}",
        data=data,
        method=method,
        headers={"Authorization": f"Bearer {token}", "Content-Type": "application/json"},
    )
    try:
        with urllib.request.urlopen(request, timeout=5) as reply:
            return reply.status, json.loads(reply.read() or b"{}")
    except urllib.error.HTTPError as exc:
        return exc.code, json.loads(exc.read() or b"{}")


def test_health_reports_the_hermes_state(bridge):
    status, body = call(bridge, "/buddy/health")
    assert status == 200
    assert body == {"ok": True, "hermes": True, "version": VERSION}


def test_every_call_needs_the_pairing_token(bridge):
    assert call(bridge, "/buddy/health", token="wrong")[0] == 401
    status, _ = call(bridge, "/buddy/runs", method="POST", body={"input": "hi"}, token="")
    assert status == 401


def test_transcribe_roundtrip(bridge, calls):
    status, body = call(bridge, "/buddy/transcribe", method="POST", raw=b"RIFF....WAVEfmt")
    assert status == 200
    assert body == {"text": "the words"}
    assert calls["transcribe"] == [b"RIFF"]  # a temp .wav file that is cleaned up after


def test_transcribe_refuses_non_wav(bridge):
    status, body = call(bridge, "/buddy/transcribe", method="POST", raw=b"not audio")
    assert status == 400
    assert "WAV" in body["error"]


def test_chat_passes_text_and_picture(bridge, calls):
    import base64

    status, body = call(
        bridge,
        "/buddy/chat",
        method="POST",
        body={"system": "be brief", "user": "what is this?", "image_png": base64.b64encode(b"\x89PNG").decode()},
    )
    assert status == 200
    assert body == {"text": "the answer"}
    system, user, image = calls["complete"][0]
    assert (system, user, image) == ("be brief", "what is this?", b"\x89PNG")


def test_chat_rejects_bad_pictures(bridge):
    status, body = call(
        bridge, "/buddy/chat", method="POST", body={"system": "", "user": "hi", "image_png": "!!!"}
    )
    assert status == 400
    assert "base64" in body["error"]


def test_start_run_uses_the_buddy_session(bridge, hermes):
    status, body = call(bridge, "/buddy/runs", method="POST", body={"input": "send the deck"})
    assert status == 200
    assert body["run_id"] == "run_1"
    sent = dict(hermes.last_run_request)
    # a "no" yesterday must not make the model refuse today: see BUDDY_INSTRUCTIONS
    assert "new request" in sent.pop("instructions")
    session = sent.pop("session_id")
    assert policy.is_buddy_session(session_id=session), "only then its actions need a card"
    assert sent == {"input": "send the deck"}


def test_a_follow_up_stays_in_the_conversation_and_a_later_request_begins_a_new_one(bridge, hermes):
    def session(after):
        bridge.last_request -= after
        call(bridge, "/buddy/runs", method="POST", body={"input": "and tomorrow?"})
        return hermes.last_run_request["session_id"]

    first = session(0)
    assert session(60) == first
    assert session(290) == first, "each request keeps it going"
    later = session(301)
    assert later != first
    assert policy.is_buddy_session(session_id=later)


def test_a_no_does_not_stand_for_the_next_request(bridge, hermes):
    def ask(text):
        run = call(bridge, "/buddy/runs", method="POST", body={"input": text})[1]["run_id"]
        return run, hermes.last_run_request["input"]

    def answer(run, choice):
        path = f"/buddy/runs/{run}/approval"
        return call(bridge, path, method="POST", body={"request_id": "p1", "choice": choice})[0]

    run, said = ask("add a note")
    assert said == "add a note"
    assert answer(run, "once") == 200
    run, said = ask("add another")
    assert said == "add another"  # nothing was declined, so nothing is added
    assert answer(run, "deny") == 200
    assert ask("add a note")[1] == "add a note" + AFTER_A_NO


def test_empty_requests_are_refused(bridge):
    assert call(bridge, "/buddy/runs", method="POST", body={"input": "  "})[0] == 400
    assert call(bridge, "/buddy/chat", method="POST", body={"system": "s", "user": ""})[0] == 400


def _pending_control():
    return {
        "kind": "approval",
        "prompt_id": "p1",
        "execution_generation": 2,
        "description": "Send email\nto jordan",
        "command": "<send_email> (plugin approval rule)",
        "choices": ["once", "deny"],
    }


def test_run_state_maps_a_pending_control(bridge, hermes):
    # current Hermes lists the waiting card in pending_controls
    hermes.runs["run_9"] = {
        "status": "waiting_for_approval",
        "output": "",
        "pending_controls": [{"kind": "steer", "text": "x"}, _pending_control()],
    }
    status, body = call(bridge, "/buddy/runs/run_9")
    assert status == 200
    assert body["status"] == "waiting_for_approval"
    assert body["approval"] == {
        "request_id": "p1",
        "execution_generation": 2,
        "description": "Send email\nto jordan",
        "tool": "<send_email> (plugin approval rule)",
    }


def test_run_state_also_reads_the_older_approval_shape(bridge, hermes):
    hermes.runs["run_8"] = {
        "status": "waiting_for_approval",
        "output": "",
        "approval": _pending_control(),
    }
    _, body = call(bridge, "/buddy/runs/run_8")
    assert body["approval"]["request_id"] == "p1"


def test_finished_run_reports_output(bridge, hermes):
    hermes.runs["run_3"] = {"status": "completed", "output": "Done."}
    done = {"status": "completed", "output": "Done.", "approval": None}
    bridge.show("How it works", "how-it-works", "<html>")
    page = {"title": "How it works", "name": "how-it-works", "html": "<html>"}
    assert call(bridge, "/buddy/runs/run_3")[1] == {**done, "page": page}
    assert call(bridge, "/buddy/runs/run_3")[1] == {**done, "page": None}, "shown once"


def test_approval_passes_the_generation_back(bridge, hermes):
    status, body = call(
        bridge,
        "/buddy/runs/run_1/approval",
        method="POST",
        body={"request_id": "p1", "execution_generation": 2, "choice": "once"},
    )
    assert status == 200 and body == {"ok": True}
    assert hermes.answers == [("run_1", {"request_id": "p1", "execution_generation": 2, "choice": "once"})]


def test_approval_only_takes_once_or_deny(bridge):
    for choice in ["always", "session", "yes", ""]:
        status, body = call(
            bridge,
            "/buddy/runs/run_1/approval",
            method="POST",
            body={"request_id": "p1", "choice": choice},
        )
        assert status == 400, choice
    assert call(bridge, "/buddy/runs/run_1/approval", method="POST", body={"choice": "once"})[0] == 400


def test_unknown_calls_are_refused(bridge):
    status, body = call(bridge, "/buddy/nonsense", method="POST", body={})
    assert status == 400
    assert "no such call" in body["error"]


def test_hermes_refusals_become_readable_errors(hermes):
    started = Bridge(token="t", hermes_url=hermes.url, api_key="wrong-key", port=0).start()
    try:
        status, body = call(started, "/buddy/runs", method="POST", body={"input": "hi"}, token="t")
        assert status == 400
        assert "Hermes refused it (401)" in body["error"]
    finally:
        started.stop()


def test_a_transcription_problem_reaches_the_person_in_words():
    from types import SimpleNamespace

    import backgroundbuddy

    def failing(_path):
        raise ValueError("the speech service\n did not answer")

    ctx = SimpleNamespace(media=SimpleNamespace(transcribe=failing))
    with pytest.raises(BridgeError, match="^the speech service did not answer$"):
        backgroundbuddy.make_transcribe(ctx)("a.wav")


def test_speech_is_woken_once_and_nobody_has_to_wait_for_it(bridge, calls):
    assert call(bridge, "/buddy/wake", method="POST", body={}) == (200, {"ok": True})
    for _ in range(100):
        if calls["transcribe"]:
            break
        time.sleep(0.02)
    assert len(calls["transcribe"]) == 1
    # it is awake now, so talking again at once wakes nothing
    call(bridge, "/buddy/wake", method="POST", body={})
    time.sleep(0.1)
    assert len(calls["transcribe"]) == 1


def test_it_speaks_only_in_a_real_voice(bridge):
    said = []

    class Pretend:
        def speak(self, text, voice):
            said.append((text, voice))
            return b"RIFFsound"

        def list(self):
            return [{"id": "bf_emma", "name": "Emma"}]

    assert call(bridge, "/buddy/voices") == (200, {"voices": []})
    assert call(bridge, "/buddy/speak", method="POST", body={"text": "x"})[0] == 400
    bridge.voices = Pretend()
    assert call(bridge, "/buddy/voices")[1]["voices"][0]["name"] == "Emma"
    for voice in ("bf_emma", "el:21m00Tcm4TlvDq8ikWAM"):
        status, reply = call(bridge, "/buddy/speak", method="POST", body={"text": " Done. ", "voice": voice})
        assert (status, base64.b64decode(reply["wav"])) == (200, b"RIFFsound")
    assert said == [("Done.", "bf_emma"), ("Done.", "el:21m00Tcm4TlvDq8ikWAM")]
    for body in ({"text": ""}, {"text": "x" * 2000}, {"text": "x", "voice": "../../etc"}, {"text": "x", "voice": "el:../v1/x"}):
        assert call(bridge, "/buddy/speak", method="POST", body=body)[0] == 400


def test_what_wakes_it_is_a_real_recording_without_a_sound():
    with wave.open(io.BytesIO(SILENCE)) as sound:
        assert (sound.getnchannels(), sound.getsampwidth(), sound.getframerate()) == (1, 2, 16_000)
        assert not any(sound.readframes(sound.getnframes()))


def test_hermes_is_told_that_it_cannot_reach_their_screen(bridge, hermes):
    # it once wrote a note saying "Chrome opened successfully" instead of saying it could not
    call(bridge, "/buddy/runs", method="POST", body={"input": "open Chrome"})
    told = hermes.last_run_request["instructions"]
    assert "different computer" in told
    assert "never say or write that something was done when no tool did it" in told
