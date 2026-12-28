"""A diagram of boxes and arrows, drawn here from a list, and shown on the person's screen.

The model only says what is connected with what. Where everything goes and what it looks like is
worked out here, so it always looks the same and nothing from the model becomes code: every word is
escaped, and the page may run no scripts and load nothing.
"""
from __future__ import annotations

import html
import re
import textwrap

TOOL = "show_diagram"
MOST_BOXES = 30
MOST_ARROWS = 60
WIDE, LANE, LINE, GAP_X, GAP_Y, PAD = 210, 26, 19, 40, 96, 40
COLOURS = [("#fff1e8", "#d9480f"), ("#e8f1fd", "#1f6fd1"), ("#e9f7ef", "#1d7f4a"), ("#f4ecfb", "#7b3fb5"), ("#fdf5dc", "#96700a"), ("#eceff3", "#4a5568")]

SCHEMA = {
    "name": TOOL,
    "description": (
        "Draw a diagram (workflow, architecture, process, family tree, how something works) and show it on "
        "the person's screen. Give the boxes and the arrows between them; the drawing is done for you. "
        "Use 5 to 16 boxes with short texts. Afterwards say in one short sentence what it shows."
    ),
    "parameters": {
        "type": "object",
        "properties": {
            "title": {"type": "string", "description": "What the diagram shows, a few words"},
            "boxes": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "id": {"type": "string", "description": "A short name for the arrows, for example 'cdn'"},
                        "text": {"type": "string", "description": "What stands in the box, at most 12 words"},
                        "group": {"type": "string", "description": "Boxes of the same kind have the same group and colour, for example 'Storage'"},
                    },
                    "required": ["id", "text"],
                },
            },
            "arrows": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "from": {"type": "string"},
                        "to": {"type": "string"},
                        "text": {"type": "string", "description": "Optional, at most 4 words"},
                    },
                    "required": ["from", "to"],
                },
            },
        },
        "required": ["title", "boxes", "arrows"],
    },
}


class DiagramError(ValueError):
    pass


def _read(args: dict):
    boxes, arrows = {}, []
    for box in args.get("boxes") or []:
        if isinstance(box, dict) and str(box.get("id") or "").strip() and str(box.get("text") or "").strip():
            text = " ".join(str(box["text"]).split())[:140]
            boxes[str(box["id"]).strip()] = (textwrap.wrap(text, 25)[:5], " ".join(str(box.get("group") or "").split())[:30])
    if not boxes:
        raise DiagramError("give at least one box with an id and a text")
    if len(boxes) > MOST_BOXES:
        raise DiagramError(f"at most {MOST_BOXES} boxes; put some of them together")
    for arrow in args.get("arrows") or []:
        if not isinstance(arrow, dict):
            continue
        a, b = str(arrow.get("from") or "").strip(), str(arrow.get("to") or "").strip()
        unknown = [x for x in (a, b) if x not in boxes]
        if unknown:
            raise DiagramError(f"an arrow names a box that is not there: {', '.join(unknown)[:80]}")
        if a != b and len(arrows) < MOST_ARROWS and not any(x[:2] == (a, b) for x in arrows):
            arrows.append((a, b, " ".join(str(arrow.get("text") or "").split())[:34]))
    return boxes, arrows


def _depth(boxes: dict, arrows: list) -> dict[str, int]:
    """Every box below the ones that lead to it. An arrow that would close a circle does not count."""
    after: dict[str, list[str]] = {b: [] for b in boxes}
    for a, b, _ in arrows:
        seen, look = set(), [b]
        while look:
            x = look.pop()
            if x not in seen:
                seen.add(x)
                look += after[x]
        if a not in seen:
            after[a].append(b)
    depth = dict.fromkeys(boxes, 0)
    for _ in boxes:
        for a, nexts in after.items():
            for b in nexts:
                depth[b] = max(depth[b], depth[a] + 1)
    return depth


def _rows(boxes: dict, arrows: list):
    """Rows of boxes and of lanes. A lane is a free place in a row for an arrow that goes on to a
    row further away, so that no arrow runs through a box. Also the way of every arrow."""
    depth = _depth(boxes, arrows)
    rows = [[b for b in boxes if depth[b] == d] for d in range(max(depth.values()) + 1)]
    # a row that is too wide goes on in the next line
    rows = [row[i : i + 4] for row in rows for i in range(0, len(row), 4)]
    at = {b: n for n, row in enumerate(rows) for b in row}
    ways = []
    for n, (a, b, _) in enumerate(arrows):
        step = 1 if at[b] > at[a] else -1
        lanes = [(n, r) for r in range(at[a] + step, at[b], step)]
        for lane in lanes:
            rows[lane[1]].append(lane)
        ways.append([a, *lanes, b])
    near: dict = {}
    for way in ways:
        for x, y in zip(way, way[1:]):
            near.setdefault(x, []).append(y)
            near.setdefault(y, []).append(x)
    for sweep in range(12):
        order = range(len(rows)) if sweep % 2 == 0 else range(len(rows) - 1, -1, -1)
        place = {x: (i + 0.5) / len(row) for row in rows for i, x in enumerate(row)}
        for r in order:
            other = set(rows[r - 1] if sweep % 2 == 0 and r else rows[r + 1] if sweep % 2 and r + 1 < len(rows) else [])

            def middle(x, other=other, place=place):
                spots = [place[y] for y in near.get(x, []) if y in other]
                return sum(spots) / len(spots) if spots else place[x]

            rows[r].sort(key={x: middle(x) for x in rows[r]}.__getitem__)
            place.update({x: (i + 0.5) / len(rows[r]) for i, x in enumerate(rows[r])})
    return rows, ways


def _curve(a, b) -> str:
    (ax, ay), (bx, by) = a, b
    bend = (by - ay) * 0.45
    return f"C{ax:.0f} {ay + bend:.0f} {bx:.0f} {by - bend:.0f} {bx:.0f} {by:.0f}"


def draw(args: dict) -> tuple[str, str]:
    """The title and the page."""
    title = " ".join(str(args.get("title") or "Diagram").split())[:90]
    boxes, arrows = _read(args)
    rows, ways = _rows(boxes, arrows)
    groups = list(dict.fromkeys(g for _, g in boxes.values() if g))
    colour = {g: COLOURS[i % len(COLOURS)] for i, g in enumerate(groups)}
    width = lambda x: WIDE if isinstance(x, str) else LANE  # noqa: E731
    wide = max(sum(map(width, r)) + GAP_X * (len(r) - 1) for r in rows) + 2 * PAD
    at, y = {}, PAD
    for row in rows:
        high = max((len(boxes[b][0]) for b in row if isinstance(b, str)), default=1) * LINE + 30
        x = (wide - sum(map(width, row)) - GAP_X * (len(row) - 1)) / 2
        for b in row:
            at[b] = (x, y, high)
            x += width(b) + GAP_X
        y += high + GAP_Y
    tall = y - GAP_Y + PAD
    # where the arrows leave and reach a box: side by side, in the order of where they lead
    ports: dict = {}
    for n, way in enumerate(ways):
        for end, other in ((0, 1), (-1, -2)):
            box, to = way[end], way[other]
            below = at[to][1] > at[box][1]
            ports.setdefault((box, below), []).append((at[to][0] + width(to) / 2, n, end))
    spot = {}
    for (box, below), ends in ports.items():
        for i, (_, n, end) in enumerate(sorted(ends)):
            x, top, high = at[box]
            spot[(n, end)] = (x + WIDE * (i + 1) / (len(ends) + 1), top + high if below else top)
    lines, words, taken = [], [], []
    solid = [(x, t, WIDE, h) for b, (x, t, h) in at.items() if isinstance(b, str)]
    for n, (way, (_, _, text)) in enumerate(zip(ways, arrows)):
        here, end = spot[(n, 0)], spot[(n, -1)]
        down = end[1] > here[1]
        end = (end[0], end[1] - 7 if down else end[1] + 7)
        path, bits = f"M{here[0]:.0f} {here[1]:.0f}", []
        if at[way[0]][1] == at[way[-1]][1]:  # neighbours in one row
            low = here[1] + 46
            path += f"C{here[0]:.0f} {low:.0f} {end[0]:.0f} {low:.0f} {end[0]:.0f} {here[1] + 7:.0f}"
            bits.append((here, (end[0], here[1] + 60)))
        else:
            for lane in way[1:-1]:
                x, top, high = at[lane]
                first, last = ((x + LANE / 2, t) for t in ((top, top + high) if down else (top + high, top)))
                path += _curve(here, first) + f"L{last[0]:.0f} {last[1]:.0f}"
                bits.append((here, first))
                here = last
            path += _curve(here, end)
            bits.append((here, end))
        lines.append(f'<path d="{path}" class="line" marker-end="url(#tip)"/>')
        if not text:
            continue
        w = len(text) * 6.7 + 14
        spots = []
        for a, b in bits:
            for t in (0.5, 0.42, 0.58, 0.34, 0.66, 0.26, 0.74, 0.18, 0.82):
                s = t * t * (3 - 2 * t)
                spots.append((a[0] + (b[0] - a[0]) * s - w / 2, a[1] + (b[1] - a[1]) * t - 11))
        clash = lambda c: sum(c[0] < o[0] + o[2] and o[0] < c[0] + c[2] and c[1] < o[1] + o[3] and o[1] < c[1] + c[3] for o in taken + solid) + (c[0] < 4 or c[0] + c[2] > wide - 4)  # noqa: E731
        # on its line if there is room, otherwise next to it
        tag = min(((x + side, y, w, 22) for side in (0, w / 2, -w / 2, w, -w) for x, y in spots), key=clash)
        taken.append(tag)
        words.append(f'<rect x="{tag[0]:.0f}" y="{tag[1]:.0f}" width="{w:.0f}" height="22" rx="11" class="tag"/><text x="{tag[0] + w / 2:.0f}" y="{tag[1] + 15:.0f}" class="small">{html.escape(text)}</text>')
    shapes = []
    for b, (text, group) in boxes.items():
        x, y0, high = at[b]
        fill, edge = colour.get(group, COLOURS[1])
        first = y0 + high / 2 - (len(text) - 1) * LINE / 2 + 5
        rows_ = "".join(f'<tspan x="{x + WIDE / 2:.0f}" y="{first + i * LINE:.0f}">{html.escape(t)}</tspan>' for i, t in enumerate(text))
        shapes.append(f'<rect x="{x:.0f}" y="{y0:.0f}" width="{WIDE}" height="{high:.0f}" rx="13" fill="{fill}" stroke="{edge}" stroke-width="1.6"/><text class="box">{rows_}</text>')
    legend = "".join(f'<span><i style="background:{colour[g][0]};border-color:{colour[g][1]}"></i>{html.escape(g)}</span>' for g in groups)
    page = f"""<!doctype html><html lang="en"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<title>{html.escape(title)}</title><style>
body{{margin:0;background:#fafbfc;color:#1c2430;font:15px 'Segoe UI',system-ui,sans-serif;text-align:center}}h1{{font-size:25px;font-weight:650;margin:30px 20px 6px}}
.key{{display:flex;gap:20px;justify-content:center;flex-wrap:wrap;color:#4a5568;margin:8px 20px}}.key span{{display:flex;align-items:center;gap:7px}}.key i{{width:15px;height:15px;border-radius:5px;border:1.6px solid}}
svg{{max-width:96vw;height:auto}}.box{{text-anchor:middle;font-size:15px;font-weight:550;fill:#1c2430}}.small{{text-anchor:middle;font-size:12.5px;fill:#4a5568}}.line{{fill:none;stroke:#7a8699;stroke-width:1.7}}.tag{{fill:#fafbfc}}
</style></head><body><h1>{html.escape(title)}</h1><div class="key">{legend}</div>
<svg xmlns="http://www.w3.org/2000/svg" width="{wide:.0f}" height="{tall:.0f}" viewBox="0 0 {wide:.0f} {tall:.0f}" role="img" aria-label="{html.escape(title, quote=True)}"><defs><marker id="tip" viewBox="0 0 10 10" refX="7" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0 0L10 5L0 10z" fill="#7a8699"/></marker></defs>
{"".join(lines)}{"".join(shapes)}{"".join(words)}</svg></body></html>"""
    return title, page


def file_name(title: str) -> str:
    return (re.sub(r"[^a-z0-9]+", "-", title.lower()).strip("-") or "diagram")[:50]
