#!/usr/bin/env python3
"""Speech to text on this machine: hands a recording to the rig's own speech service.

Hermes runs this as a command provider (``stt.providers.<name>: type: command``), so the
recording never leaves the machine:

    rig-stt.py INPUT.wav OUTPUT.txt [http://127.0.0.1:8765]

The service answers 503 while its graphics card is busy with something else; that is
waited out for a few seconds.
"""
from __future__ import annotations

import json
import sys
import time
import uuid
from pathlib import Path
from urllib import error, request

WAIT_SECONDS = 12


def ask(url: str, wav: bytes) -> str:
    mark = uuid.uuid4().hex
    body = (
        f'--{mark}\r\nContent-Disposition: form-data; name="file"; filename="a.wav"\r\n'
        "Content-Type: audio/wav\r\n\r\n"
    ).encode() + wav + f"\r\n--{mark}--\r\n".encode()
    call = request.Request(
        url.rstrip("/") + "/transcribe?language=en",
        data=body,
        headers={"Content-Type": f"multipart/form-data; boundary={mark}"},
    )
    until = time.monotonic() + WAIT_SECONDS
    while True:
        try:
            with request.urlopen(call, timeout=60) as reply:
                return str(json.load(reply).get("text") or "").strip()
        except error.HTTPError as problem:
            if problem.code != 503 or time.monotonic() > until:
                raise
            time.sleep(0.4)


def main() -> int:
    if len(sys.argv) not in (3, 4):
        print(__doc__, file=sys.stderr)
        return 2
    url = sys.argv[3] if len(sys.argv) == 4 else "http://127.0.0.1:8765"
    try:
        text = ask(url, Path(sys.argv[1]).read_bytes())
    except (OSError, ValueError) as problem:
        print(f"the speech service at {url} did not answer: {problem}", file=sys.stderr)
        return 1
    Path(sys.argv[2]).write_text(text, encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
