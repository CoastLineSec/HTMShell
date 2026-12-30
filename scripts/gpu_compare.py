"""Independent, exact comparisons of tightly packed offscreen RGBA8 captures.

Scan one row at a time. Coordinates and extents are in physical pixels.
No adapter, assertion, historic pixel position or tolerance enters this oracle.
"""

from contextlib import ExitStack
import hashlib
import json


BUFFERS = ("I", "P", "F", "I2", "F2", "R")
PAIRS = ("I:P", "I:F", "P:F", "I:I2", "F:F2", "F:R")
DETAIL_LIMIT = 64 * 1024 * 1024


def _coords(values, length):
    if not isinstance(values, list) or len(values) != length or any(
            type(v) is not int or abs(v) > 2**32 for v in values):
        raise ValueError(f"expected {length} integer coordinates, got {values!r}")
    if length == 4 and min(values[2:]) <= 0:
        raise ValueError("rectangle must have positive extent")
    return values


def _contains(outer, inner):
    x, y, w, h = outer
    a, b, c, d = inner
    return x <= a and y <= b and a + c <= x + w and b + d <= y + h


def _geometry(target, damage, copies):
    if not isinstance(damage, list) or not 1 <= len(damage) <= 256:
        raise ValueError("invalid physical damage inventory")
    if not isinstance(copies, list) or len(copies) > 4096:
        raise ValueError("invalid partial copy inventory")
    bad_damage = [i for i, rect in enumerate(damage) if not _contains(target, _coords(rect, 4))]
    bad_source, bad_destination = [], []
    for i, copy in enumerate(copies):
        dst = _coords(copy["dst"], 4)
        core = _coords(copy["core"], 4)
        scratch = _coords(copy["scratch"], 4)
        sx, sy = _coords(copy["src"], 2)
        ox, oy, sw, sh = scratch
        # Translate the submitted source offset back into surface coordinates.
        if (not _contains([0, 0, sw, sh], [sx, sy, *dst[2:]])
                or not _contains(scratch, core) or [sx + ox, sy + oy] != dst[:2]):
            bad_source.append(i)
        if (not _contains(target, core) or not _contains(core, dst)
                or copy["target"] != target[2:] or copy["single_layer"] is not True):
            bad_destination.append(i)
    return dict(damage_pixels=0, copy_pixels=0, missing_pixels=0, extra_pixels=0,
                overlap_pixels=0, missing_known_changes=0, invalid_damage=bad_damage,
                invalid_sources=bad_source, invalid_destinations=bad_destination,
                invalid_copies=sorted(set(bad_source + bad_destination)))


def _union(rects, width, y):
    """Independent scanline bitsets: no tile intersection or area summation."""
    covered = repeated = 0
    for x, top, w, h in rects:
        if top <= y < top + h:
            left, right = max(0, x), min(width, x + w)
            if left < right:
                bits = ((1 << (right - left)) - 1) << left
                repeated |= covered & bits
                covered |= bits
    return covered, repeated


def _empty_stats():
    return dict(raw=0, visible=0, outside=0, visible_outside=0, alpha=0, bounds=None,
                channels=[0] * 4, max_delta=[0] * 4)


def _record(stats, x, y, inside, before, after):
    delta = [b - a for a, b in zip(before, after)]
    visible = bool(before[3] or after[3])
    stats["raw"] += 1
    stats["visible"] += visible
    stats["outside"] += not inside
    stats["visible_outside"] += visible and not inside
    stats["alpha"] += delta[3] != 0
    for i, d in enumerate(delta):
        stats["channels"][i] += d != 0
        stats["max_delta"][i] = max(stats["max_delta"][i], abs(d))
    left, top, right, _ = stats["bounds"] or [x, y, x + 1, y + 1]
    stats["bounds"] = [min(left, x), top, max(right, x + 1), y + 1]
    return delta


def _classify(pair, inside, rows, offset, findings):
    if pair in ("I:I2", "F:F2"):
        findings.add("full_variability")
    elif pair == "F:R":
        findings.add("readback_instability")
    elif pair == "I:P" and not inside:
        findings.add("out_of_damage_write")
    elif pair == "P:F" and inside:
        findings.add("incorrect_partial")
        pixel = slice(offset, offset + 4)
        if not rows["F"][pixel] == rows["F2"][pixel] == rows["R"][pixel]:
            findings.add("unresolved")
    elif pair == "I:F" and not inside:
        # Even two apparently stable full draws cannot prove a causal change.
        findings.add("unresolved")
        if rows["I"][offset + 3] or rows["F"][offset + 3]:
            pixel = slice(offset, offset + 4)
            if (rows["I"][pixel] == rows["I2"][pixel]
                    and rows["F"][pixel] == rows["F2"][pixel] == rows["R"][pixel]):
                findings.add("missing_damage_candidate")


def compare(directory, capture, *, known_changes=()):
    """Compare one capture; only controlled fixtures supply known required changes.

    I/P/F are the original workload maps. I2/F2 are independent draws on new
    targets. R is a second map of F. Missing/malformed files raise, never pass.
    """
    width, height = capture["width"], capture["height"]
    if (any(type(n) is not int or not 1 <= n <= 8192 for n in (width, height))
            or width * height > 8 * 1024**2):
        raise ValueError("invalid or oversized diagnostic texture")
    damage, copies = capture["damage"], capture["copies"]
    target = [0, 0, width, height]
    geometry = _geometry(target, damage, copies)
    if any(not _contains(target, _coords(rect, 4)) for rect in known_changes):
        raise ValueError("expected changed region exceeds texture")
    destinations = [copy["dst"] for copy in copies]
    stats = {pair: _empty_stats() for pair in PAIRS}
    hashes = {name: hashlib.sha256() for name in BUFFERS}
    findings = set()
    path = directory / "differences.jsonl"
    written = size = 0
    truncated = False
    with ExitStack() as stack:
        files = {name: stack.enter_context((directory / f"{name}.rgba").open("rb"))
                 for name in BUFFERS}
        stream = stack.enter_context(path.open("xb"))
        for y in range(height):
            dirty, _ = _union(damage, width, y)
            copied, overlap = _union(destinations, width, y)
            required, _ = _union(known_changes, width, y)
            # bin().count keeps Python 3.9 compatibility.
            geometry["damage_pixels"] += bin(dirty).count("1")
            geometry["copy_pixels"] += bin(copied).count("1")
            geometry["missing_pixels"] += bin(dirty & ~copied).count("1")
            geometry["extra_pixels"] += bin(copied & ~dirty).count("1")
            geometry["overlap_pixels"] += bin(overlap).count("1")
            geometry["missing_known_changes"] += bin(required & ~dirty).count("1")
            rows = {name: file.read(width * 4) for name, file in files.items()}
            for name, row in rows.items():
                if len(row) != width * 4:
                    raise ValueError(f"{name}: incomplete row {y}")
                hashes[name].update(row)
            for pair, summary in stats.items():
                a, b = pair.split(":")
                left, right = rows[a], rows[b]
                if left == right:
                    continue
                for x in range(width):
                    i = x * 4
                    before, after = left[i:i + 4], right[i:i + 4]
                    if before == after:
                        continue
                    inside = bool((dirty >> x) & 1)
                    delta = _record(summary, x, y, inside, before, after)
                    _classify(pair, inside, rows, i, findings)
                    if truncated:
                        continue
                    indices = [j for j, rect in enumerate(destinations)
                               if _contains(rect, [x, y, 1, 1])]
                    detail = dict(pair=pair, x=x, y=y, before=list(before), after=list(after),
                                  delta=delta, inside=inside, copies=indices)
                    line = (json.dumps(detail, separators=(",", ":")) + "\n").encode()
                    if size + len(line) > DETAIL_LIMIT:
                        truncated = True
                        findings.add("incomplete")
                        continue
                    stream.write(line)
                    size += len(line)
                    written += 1
        if any(file.read(1) for file in files.values()):
            raise ValueError("unexpected bytes after last RGBA row")

    if (geometry["missing_pixels"] or geometry["extra_pixels"]
            or geometry["invalid_damage"] or geometry["invalid_destinations"]):
        findings.add("damage_coverage")
    if geometry["invalid_sources"]:
        findings.add("incorrect_source_mapping")
    if geometry["missing_known_changes"]:
        findings.add("missing_damage")
    details = dict(file=path.name, bytes=size, limit=DETAIL_LIMIT, written=written,
                   total=sum(s["raw"] for s in stats.values()), truncated=truncated)
    return dict(complete=not truncated, findings=sorted(findings), geometry=geometry,
                comparisons=stats, buffers={k: h.hexdigest() for k, h in hashes.items()},
                details=details)
