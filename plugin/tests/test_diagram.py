"""Diagrams: nothing overlaps, nothing from the model becomes code."""
import json
import random
import re

import backgroundbuddy
import pytest
from backgroundbuddy import diagram, policy

BOXES = [{"id": "a", "text": "One"}, {"id": "b", "text": "Two"}, {"id": "c", "text": "Three"}]


def boxes_of(page):
    return [tuple(map(float, m)) for m in re.findall(r'<rect x="([\d.-]+)" y="([\d.-]+)" width="([\d.]+)" height="([\d.]+)" rx="1[13]"', page)]


def test_boxes_and_labels_never_cover_each_other():
    rng = random.Random(2026)
    for _ in range(300):  # one in 300 had two labels on top of each other once
        n = rng.randint(1, 16)
        boxes = [{"id": str(i), "text": "word " * rng.randint(1, 12)} for i in range(n)]
        arrows = [{"from": str(rng.randrange(n)), "to": str(rng.randrange(n)), "text": "sends it"} for _ in range(n + 3)]
        found = boxes_of(diagram.draw({"title": "t", "boxes": boxes, "arrows": arrows})[1])
        for i, a in enumerate(found):
            for b in found[i + 1 :]:
                assert not (a[0] < b[0] + b[2] and b[0] < a[0] + a[2] and a[1] < b[1] + b[3] and b[1] < a[1] + a[3])


def test_nothing_in_it_becomes_code():
    evil = "</text><script>alert(1)</script>\"'"
    page = diagram.draw({"title": evil, "boxes": [{"id": "a", "text": evil, "group": evil}, {"id": "b", "text": "x"}], "arrows": [{"from": "a", "to": "b", "text": evil}]})[1]
    assert "<script" not in page and "default-src 'none'" in page
    assert re.fullmatch(r"[a-z0-9-]{1,50}", diagram.file_name("../../" + evil))


@pytest.mark.parametrize("arrows", [[("a", "b"), ("b", "c"), ("c", "a")], [("a", "a")], [("a", "b"), ("a", "b"), ("b", "a")], []])
def test_circles_and_odd_arrows_are_drawn(arrows):
    page = diagram.draw({"title": "t", "boxes": BOXES, "arrows": [{"from": a, "to": b} for a, b in arrows]})[1]
    assert page.count('rx="13"') == 3


def test_the_app_gets_it_once_and_it_needs_no_yes(monkeypatch):
    shown = []

    class Pretend:
        def show(self, *page):
            shown.append(page)

    good = {"title": "How it works", "boxes": BOXES, "arrows": [{"from": "a", "to": "b"}]}
    monkeypatch.setitem(backgroundbuddy._state, "bridge", None)
    assert "error" in json.loads(backgroundbuddy.show_diagram(good))
    monkeypatch.setitem(backgroundbuddy._state, "bridge", Pretend())
    assert json.loads(backgroundbuddy.show_diagram(good)) == {"shown": "How it works"}
    assert shown[0][:2] == ("How it works", "how-it-works")
    wrong = {"title": "x", "boxes": BOXES, "arrows": [{"from": "a", "to": "nowhere"}]}
    assert "nowhere" in json.loads(backgroundbuddy.show_diagram(wrong))["error"]
    hook = policy.make_pre_tool_call()
    assert hook(tool_name=diagram.TOOL, args=good, session_id="backgroundbuddy-1") is None
