"""The voices: his own at ElevenLabs first, and the local one when that does not answer."""
import base64
import io
import json
import threading
import wave
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import pytest
from backgroundbuddy.voices import Voices

KEY = "sk_very_secret"
LOCAL_WAV = b"RIFFlocal"


@pytest.fixture
def world(tmp_path):
    state = {"calls": [], "fail": 0}

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def _send(self, status, data):
            self.send_response(status)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def do_GET(self):
            state["calls"].append((self.path, self.headers.get("xi-api-key")))
            if state["fail"]:
                return self._send(state["fail"], b"{}")
            two = "next_page_token=abc" in self.path
            voices = [{"voice_id": "MyOwnVoice0000000002", "name": "Vex", "category": "cloned"}] if two else [
                {"voice_id": "MyOwnVoice0000000001", "name": "Ripley", "category": "professional"},
                {"voice_id": "Everybody00000000001", "name": "Rachel", "category": "premade"},
                {"voice_id": "../../odd", "name": "Odd", "category": "cloned"},
            ]
            self._send(200, json.dumps({"voices": voices, "has_more": not two, "next_page_token": "abc"}).encode())

        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            state["calls"].append((self.path, body))
            if self.path == "/synthesize":
                return self._send(200, json.dumps({"audio_b64": base64.b64encode(LOCAL_WAV).decode()}).encode())
            self._send(state["fail"] or 200, b"\1\0" * 2400)

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{server.server_address[1]}"
    notes = []
    key = tmp_path / "key"
    yield Voices(url, str(key), eleven=url, note=notes.append), key, state, notes
    server.shutdown()


def test_his_own_voices_come_first_as_soon_as_there_is_a_key(world):
    voices, key, state, _ = world
    assert [v["name"] for v in voices.list()] == ["Emma", "Alice", "George"]
    assert not state["calls"], "without a key nobody is asked"
    key.write_text(KEY + "\n")
    assert [v["name"] for v in voices.list()] == ["Ripley", "Vex", "Emma", "Alice", "George"]
    assert {k for _, k in state["calls"]} == {KEY}


def test_a_line_is_paid_for_once(world):
    voices, key, state, _ = world
    key.write_text(KEY)
    first = voices.speak("Right away.", "el:MyOwnVoice0000000001")
    with wave.open(io.BytesIO(first)) as w:
        assert (w.getframerate(), w.getnframes()) == (24000, 2400)
    assert voices.speak("Right away.", "el:MyOwnVoice0000000001") == first
    assert len(state["calls"]) == 1
    path, body = state["calls"][0]
    assert path == "/v1/text-to-speech/MyOwnVoice0000000001?output_format=pcm_24000"
    assert body == {"text": "Right away.", "model_id": "eleven_flash_v2_5"}


@pytest.mark.parametrize("status", [401, 429, 500])
def test_when_elevenlabs_says_no_the_local_voice_speaks(world, status):
    voices, key, state, notes = world
    key.write_text(KEY)
    state["fail"] = status
    assert voices.speak("The deploy is at six.", "el:MyOwnVoice0000000001") == LOCAL_WAV
    assert [v["name"] for v in voices.list()] == ["Emma", "Alice", "George"]
    told = " ".join(notes)
    assert str(status) in told and KEY not in told and "deploy" not in told


def test_a_local_voice_never_leaves_this_machine(world):
    voices, key, state, _ = world
    key.write_text(KEY)
    assert voices.speak("private", "bf_alice") == LOCAL_WAV
    assert [path for path, _ in state["calls"]] == ["/synthesize"]
