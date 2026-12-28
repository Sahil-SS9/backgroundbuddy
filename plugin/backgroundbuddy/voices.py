"""How BackgroundBuddy talks: the speech service on this machine, and voices from ElevenLabs.

An ElevenLabs voice is called ``el:<voice id>``. Its key stands in a file of its own and is read
when it is needed, so a new key works at once. What is said in such a voice goes to ElevenLabs;
everything else stays on this machine. When ElevenLabs does not answer, the local voice says it.
"""
from __future__ import annotations

import base64
import io
import json
import re
import threading
import wave
from collections import OrderedDict
from pathlib import Path
from urllib import error
from urllib import request as urlrequest

ELEVEN = "https://api.elevenlabs.io"
MODEL = "eleven_flash_v2_5"  # the quick one, about 100 ms
RATE = 24000
VOICE = re.compile(r"(?:[a-z]{2}_[a-z]{2,20}|el:[A-Za-z0-9]{8,40})?")
LOCAL = [("bf_emma", "Emma"), ("bf_alice", "Alice"), ("bm_george", "George")]
KEPT = 60


class VoiceError(Exception):
    pass


class Voices:
    def __init__(self, url: str | None, key_file: str | None, *, eleven: str = ELEVEN, note=None) -> None:
        self.url = (url or "").rstrip("/")
        self.key_file = Path(key_file).expanduser() if key_file else None
        self.eleven = eleven.rstrip("/")
        self.note = note or (lambda _line: None)
        self._kept: OrderedDict[tuple[str, str], bytes] = OrderedDict()
        self._lock = threading.Lock()

    def key(self) -> str:
        try:
            return self.key_file.read_text(encoding="utf-8").strip() if self.key_file else ""
        except OSError:
            return ""

    def list(self) -> list[dict]:
        """The voices to choose from, his own first."""
        mine = []
        if self.key():
            try:
                mine = self._eleven_voices()
            except (OSError, ValueError, KeyError) as problem:
                self.note(f"the ElevenLabs voices could not be listed: {_why(problem)}")
        return mine + [{"id": i, "name": n, "from": "local"} for i, n in LOCAL if self.url]

    def _eleven_voices(self) -> list[dict]:
        found, token = [], ""
        for _ in range(5):
            more = f"&next_page_token={token}" if token else ""
            page = json.loads(self._ask(f"/v2/voices?page_size=100{more}", None, 15))
            found += page.get("voices") or []
            token = page.get("next_page_token") or ""
            if not page.get("has_more") or not re.fullmatch(r"[A-Za-z0-9_=\-]+", token):
                break
        # the ones that come with every account are not what somebody has saved
        own = [v for v in found if v.get("category") != "premade"] or found
        return [
            {"id": "el:" + v["voice_id"], "name": str(v.get("name") or "Voice")[:40], "from": "elevenlabs"}
            for v in own
            if VOICE.fullmatch("el:" + str(v.get("voice_id")))
        ]

    def _ask(self, path: str, body: dict | None, timeout: float) -> bytes:
        call = urlrequest.Request(
            self.eleven + path,
            data=None if body is None else json.dumps(body).encode("utf-8"),
            headers={"xi-api-key": self.key(), "Content-Type": "application/json"},
        )
        with urlrequest.urlopen(call, timeout=timeout) as reply:  # noqa: S310 - a fixed address
            return reply.read()

    def speak(self, text: str, voice: str) -> bytes:
        """A WAV file. Short lines are kept, because the same ones come again and again."""
        if voice.startswith("el:"):
            mark = (voice, text)
            with self._lock:
                if mark in self._kept:
                    self._kept.move_to_end(mark)
                    return self._kept[mark]
            try:
                sound = self._ask(
                    f"/v1/text-to-speech/{voice[3:]}?output_format=pcm_{RATE}",
                    {"text": text, "model_id": MODEL},
                    12,
                )
                if len(sound) < 200:
                    raise ValueError("no sound")
                wav = _wav(sound)
            except (OSError, ValueError) as problem:
                self.note(f"ElevenLabs did not speak, so the local voice does: {_why(problem)}")
            else:
                if len(text) < 80:
                    with self._lock:
                        self._kept[mark] = wav
                        while len(self._kept) > KEPT:
                            self._kept.popitem(last=False)
                return wav
            voice = ""
        return self._local(text, voice)

    def _local(self, text: str, voice: str) -> bytes:
        if not self.url:
            raise VoiceError("this bridge has no voice configured")
        body = json.dumps({"text": text, "voice": voice or LOCAL[0][0]}).encode("utf-8")
        call = urlrequest.Request(self.url + "/synthesize", data=body, headers={"Content-Type": "application/json"})
        try:
            with urlrequest.urlopen(call, timeout=20) as reply:  # noqa: S310 - our own address
                return base64.b64decode(json.load(reply)["audio_b64"])
        except (OSError, ValueError, KeyError) as problem:
            raise VoiceError("the voice did not answer") from problem


def _why(problem: Exception) -> str:
    """What went wrong, for the log: never the key and never the words."""
    if isinstance(problem, error.HTTPError):
        meaning = {401: "the key is not accepted or may not do this", 402: "no credit left", 404: "no such voice", 429: "too much at once or no credit left"}
        return f"{problem.code}, {meaning.get(problem.code, 'refused')}"
    return type(problem).__name__


def _wav(sound: bytes) -> bytes:
    out = io.BytesIO()
    with wave.open(out, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(sound[: len(sound) // 2 * 2])
    return out.getvalue()
