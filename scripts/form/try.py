#!/usr/bin/env python3
"""The app's own hands, the real Cua Driver and the real model on the practice form (Linux).

    BB_PAIRING=pairing.json scripts/form/try.py [rounds]

Needs the image cua-timing (Xvfb, openbox, GTK 3 for Python, at-spi) and Cua in ~/bb-shared/cua/linux-0.86.0.
Each case gets a fresh container: a restarted one keeps the lock of its screen, and nothing opens.
"""
import json
import os
import pathlib
import subprocess
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
APP = HERE.parent.parent / "app"
CUA = pathlib.Path(os.environ.get("BB_CUA_LINUX", pathlib.Path.home() / "bb-shared/cua/linux-0.86.0"))
NAME = "bb-form"
INSIDE = ["docker", "exec", "-i", "-e", "DISPLAY=:9", "-e", "HOME=/tmp", "-e", "XDG_RUNTIME_DIR=/tmp/rt", "-e", "DBUS_SESSION_BUS_ADDRESS=unix:path=/tmp/rt/bus", "-e", "CUA_DRIVER_TELEMETRY=0", NAME]
FULL = {"Name": "Anna Smith", "Day": "Friday", "Message": "parcel arrives at three", "Phone": "", "Urgent": True}
ANNA = "New delivery for Anna Smith on Friday, urgent, the message is parcel arrives at three. Save it."
CASES = [
    ("Fill this in for Anna Smith on Friday, the message is parcel arrives at three, and it is urgent.", False, "DONE", None),
    (ANNA, False, "WAITS", None),
    (ANNA, True, "DONE", FULL),
    ("Put in Tom Baker, phone 07700 900123, for Monday, and save.", True, "DONE", {"Name": "Tom Baker", "Phone": "07700 900123", "Day": "Monday", "Urgent": False}),
    ("Fill in Tom's phone number.", True, "STUCK", None),
    ("Book a train to London.", True, "STUCK", None),
    ("Tick the urgent box.", False, "DONE", None),
    ("Clear the form.", False, "WAITS", None),
]


def run(*command, **more):
    return subprocess.run(command, capture_output=True, text=True, **more).stdout


def fresh():
    run("docker", "rm", "-f", NAME)
    run("docker", "run", "-d", "--name", NAME, "--init", "--network", "none", "--memory", "4g", "--cpus", "4", "-v", f"{HERE}:/form:ro", "-v", f"{CUA}:/cua:ro", "cua-timing", "bash", "/form/up.sh")
    time.sleep(6)


def case(ask, yes, want, saved):
    fresh()
    env = os.environ | {"BB_CUA": " ".join([*INSIDE, "/cua/cua-driver", "mcp"]), "BB_ASK": ask, "BB_YES": "1" if yes else ""}
    out = run("cargo", "test", "--quiet", "a_real_form", "--", "--ignored", "--nocapture", cwd=APP, env=env, timeout=120)
    said = [line for line in out.splitlines() if line.startswith(("ASKS", "DONE", "WAITS", "STUCK"))]
    text = run(*INSIDE, "cat", "/tmp/saved.json").strip()
    real = json.loads(text) if text else None
    good = bool(said) and said[-1].startswith(want) and (real is None if saved is None else real is not None and all(real.get(k) == v for k, v in saved.items()))
    print("ok  " if good else "BAD ", ask[:60], "| yes |" if yes else "| no yes |", said[-1][:130] if said else out[-300:], "" if good else f"| {said} | saved {real}", flush=True)
    return good


if __name__ == "__main__":
    rounds = int(sys.argv[1]) if len(sys.argv) > 1 else 1
    try:
        right = [case(*c) for _ in range(rounds) for c in CASES]
    finally:
        run("docker", "rm", "-f", NAME)
    print(sum(right), "right of", len(right))
    sys.exit(0 if all(right) else 1)
