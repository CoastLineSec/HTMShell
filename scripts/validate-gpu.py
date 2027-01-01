#!/usr/bin/env python3
"""Run one serial htm-runtime offscreen validation lane. No compositor required."""

import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
RUNTIME = ROOT / "crates/htm-runtime"
PHYSICAL = ("auto", "vulkan", "gl")
OWNERSHIP = "style_owner::tests::ownership_aware_physical_gpu_scope_proof"
SHARED = "render::gpu::tests::hardware_offscreen_proof_renders_reads_back_and_shares_device"
COUNTER = "render::gpu::live::tests::package_graph_inline_counter_partial_backing_matches_fresh_full_render"
REMOVAL = "render::gpu::live::tests::persistent_backing_partial_removal_matches_fresh_full_render"
TEXT_OVERFLOW = "render::gpu::live::tests::text_overflow_partial_backing_matches_fresh_full_render"
FOCUS = "render::gpu::live::tests::axis_focus_partial_backing_matches_fresh_full_render"
IMAGE_POSITION = "render::gpu::live::tests::shared_image_position_partial_backing_matches_fresh_full_render"
# Expected primary backing map sequences (I, P, F). Movement inherits
# removal's P. Each F is immediately followed by three supplemental maps.
CAPTURES = {COUNTER: {"counter": (1, 2, 3)},
            IMAGE_POSITION: {"shift": (1, 2, 3), "reset": (7, 8, 9),
                             "shift125": (13, 14, 15), "reset125": (19, 20, 21)},
            FOCUS: {"show": (1, 2, 3), "clear": (7, 8, 9),
                    "show125": (13, 14, 15), "clear125": (19, 20, 21)},
            TEXT_OVERFLOW: {"grow": (1, 2, 3), "shrink": (7, 8, 9),
                            "clip": (13, 14, 15), "restore": (19, 20, 21)},
            REMOVAL: {"removal": (1, 2, 3), "movement": (2, 7, 8)}}
EXTRA = ("diagnostic-R", "diagnostic-I2", "diagnostic-F2")
CONTROL = {
    "list": "render::gpu::validation::tests::list_adapters",
    "cpu": "render::gpu::tests::validation_cpu_reference",
    "fallback": "render::gpu::tests::modeled_adapter_absence_preserves_complete_cpu_fallback",
    "software": "style_owner::tests::ownership_aware_gpu_feature_path_matches_cpu_at_scope_boundaries",
}


def hex_id(text):
    if not re.fullmatch(r"(?:0[xX])?[0-9a-fA-F]{1,8}", text):
        raise argparse.ArgumentTypeError("expected a hexadecimal u32, e.g. 0x8086")
    if int(text, 16) == 0:
        raise argparse.ArgumentTypeError("zero is not a verifiable ID")
    return int(text, 16)


class Once(argparse.Action):
    def __call__(self, parser, namespace, value, option_string=None):
        if getattr(namespace, self.dest) is not None:
            parser.error(f"duplicate option: {option_string}")
        setattr(namespace, self.dest, value)


def arguments():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("mode", choices=(*CONTROL, *PHYSICAL))
    parser.add_argument("--output", type=Path, action=Once, help="create a new JSON report")
    group = parser.add_argument_group("physical modes only (auto, vulkan, gl)")
    group.add_argument("--test", action=Once, help="exact full name of one ignored GPU test")
    group.add_argument("--diagnostics", type=Path, action=Once, metavar="NEW_DIR",
                       help="save retained evidence for counter, removal, text overflow, focus or image placement")
    group = parser.add_argument_group("exact filters (vulkan or gl only)")
    group.add_argument("--name", action=Once, help="exact adapter name")
    group.add_argument("--vendor", action=Once, type=hex_id, help="hexadecimal vendor ID")
    group.add_argument("--device", action=Once, type=hex_id, help="hexadecimal device ID")
    group.add_argument("--pci", action=Once, help="lowercase PCI bus ID (dddd:bb:ss.f)")
    args = vars(parser.parse_args())
    output, focus = args.pop("output"), args.pop("test")
    diagnostics = args.pop("diagnostics")
    if diagnostics is not None and output is not None:
        parser.error("--diagnostics writes DIR/report.json; omit --output")
    if diagnostics is not None and focus not in CAPTURES:
        parser.error("--diagnostics requires --test " + " or ".join(CAPTURES))
    request = {key: value for key, value in args.items() if value is not None}
    if request["mode"] in CONTROL and (len(request) > 1 or focus is not None):
        parser.error("adapter filters and --test are for physical modes only")
    if any(not value.strip() for value in request.values() if isinstance(value, str)):
        parser.error("empty adapter filter")
    if request["mode"] == "auto" and len(request) > 1:
        parser.error("automatic selection does not accept adapter filters; use vulkan or gl")
    name = request.get("name", "")
    if name.strip() != name or not name.isprintable() or name.lower() in ("?", "unknown"):
        parser.error("expected a complete printable adapter name")
    pci = r"[0-9a-f]{4}:[0-9a-f]{2}:[01][0-9a-f]\.[0-7]"
    if "pci" in request and not re.fullmatch(pci, request["pci"]):
        parser.error("expected a lowercase PCI address (dddd:bb:ss.f)")
    if not ("name" in request or "pci" in request) and ("vendor" in request) != ("device" in request):
        parser.error("specify both vendor and device IDs, an exact name, or a PCI address")
    return request, focus, output, diagnostics


def build():
    command = [
        "cargo", "test", "--offline", "--locked", "-p", "htm-runtime", "--lib",
        "--features", "gpu-renderer", "--no-run", "--message-format=json",
    ]
    result = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, text=True)
    binaries = []
    for line in result.stdout.splitlines():
        message = json.loads(line)
        if message["reason"] == "compiler-message":
            print(message["message"]["rendered"], file=sys.stderr, end="")
        if (message["reason"] == "compiler-artifact"
                and message["target"]["name"] == "htm_runtime"
                and message["profile"]["test"] and message["executable"]):
            binaries.append(message["executable"])
    result.check_returncode()
    if len(binaries) != 1:
        raise ValueError(f"expected one htm-runtime test binary, found {len(binaries)}")
    return binaries[0]


def complete_inventory(tests):
    return (len(tests) >= 43 and len(set(tests)) == len(tests)
            and {SHARED, OWNERSHIP, COUNTER}.issubset(tests))


def discover(binary, mode, focus, env):
    if mode in CONTROL:
        return [CONTROL[mode]]
    listing = subprocess.check_output(
        [binary, "--list", "--ignored"], cwd=RUNTIME, env=env, text=True
    )
    tests = [name for name in re.findall(r"^(\S+): test$", listing, re.MULTILINE)
             if name.startswith("render::gpu::") or name == OWNERSHIP]
    # Explicit diagnostics must not hide a missing automatic workload.
    automatic = [test for test in tests if test not in (TEXT_OVERFLOW, FOCUS, IMAGE_POSITION)]
    if not complete_inventory(automatic):
        raise ValueError(f"incomplete ignored GPU test inventory ({len(automatic)} discovered)")
    if focus is not None:
        if focus not in tests:
            raise ValueError(f"not an ignored GPU test: {focus!r}")
        return [focus]
    return automatic


def unique_fields(pairs):
    obj = dict(pairs)
    if len(obj) != len(pairs):
        raise ValueError("duplicate record field")
    return obj


def parse(stream, tests, process):
    """libtest writes 'test NAME ... ' without a newline before test stderr."""
    results, events, errors = {}, [], []
    current = None
    owners = {}
    summaries = []
    for raw in stream:
        line, marker, payload = raw.partition("HTM_GPU ")
        match = re.match(r"^test (\S+) \.\.\. (.*)$", line)
        if match:
            if current or match[1] not in tests or match[1] in results or summaries:
                errors.append(f"unexpected test start: {match[1]}")
            current, line = match.groups()
        if not marker:
            print(raw, end="", flush=True)
            status = line.strip()
            if "HTM_GPU" in line:
                errors.append(f"{current}: incomplete GPU marker")
            if current and status in ("ok", "FAILED"):
                results[current] = status
                current = None
            if status.startswith("test result:"):
                summaries.append(status)
            continue
        if match:
            print(f"test {current} ... ", end="", flush=True)
        try:
            event = json.loads(payload, object_pairs_hook=unique_fields)
        except ValueError:
            errors.append(f"{current}: malformed HTM_GPU record")
            continue
        if (not isinstance(event, dict) or not current or event.get("test") != current
                or type(event.get("process")) is not int or event["process"] != process
                or event.get("category") != "offscreen" or not payload.endswith("\n")):
            errors.append(f"{current}: incomplete or misattributed HTM_GPU record")
            continue
        renderer = event.get("id")
        if (type(renderer) is not int or renderer < 1
                or owners.setdefault(renderer, current) != current):
            errors.append(f"{current}: invalid or reused renderer ID")
            continue
        events.append(event)
    for test in set(tests) - results.keys():
        errors.append(f"{test}: missing test outcome")
    passed = sum(status == "ok" for status in results.values())
    failed = len(results) - passed
    verdict = "FAILED" if failed else "ok"
    prefix = f"test result: {verdict}. {passed} passed; {failed} failed; 0 ignored;"
    if len(summaries) != 1 or not summaries[0].startswith(prefix):
        errors.append("missing or inconsistent libtest completion summary")
    return results, events, errors


def selected_matches(selected, request):
    mode = request["mode"]
    if mode in ("cpu", "fallback"):
        return selected is None
    if not isinstance(selected, dict) or not selected.get("name"):
        return False
    apis = {"vulkan": ("Vulkan",), "gl": ("Gl",)}.get(mode, ("Vulkan", "Gl"))
    types = ("Cpu",) if mode == "software" else ("IntegratedGpu", "DiscreteGpu")
    return (selected.get("backend") in apis and selected.get("device_type") in types
            and all(selected.get(k) == v for k, v in request.items() if k != "mode"))


def valid_candidates(rows):
    if not isinstance(rows, list):
        return False
    for row in rows:
        if (not isinstance(row, dict) or type(row.get("accepted")) is not bool
                or type(row.get("eligible")) is not bool or "evidence" not in row
                or not all(isinstance(row.get(k), str) for k in ("name", "backend", "device_type"))
                or not {"pci", "vendor", "device", "driver", "driver_info", "rank",
                        "rejection", "identity_error"} <= row.keys()):
            return False
    return True


def verified_candidate(event, request):
    selected = event["selected"]
    if selected is None:
        return not event["candidates"]  # reference and modeled fallback
    # Rust checks the hardware. Check that the *record* contains the same
    # identity, not merely a nonempty string or a truthy acceptance field.
    rows = [row for row in event["candidates"] if row["accepted"] and row["eligible"]
            and all(k in selected and row[k] == selected[k] for k in (
                "name", "vendor", "device", "pci", "backend", "device_type",
                "driver", "driver_info", "rank"))]
    if not rows or (len(request) > 1 and sum(
            row["evidence"] is not None for row in event["candidates"]) != 1):
        return False
    if request["mode"] == "software":
        return rows[0]["evidence"] == {"basis": "wgpu-cpu"}
    identity = {k: selected[k] for k in ("name", "vendor", "device", "pci")}
    identity["basis"] = "wgpu-pci" if selected["pci"] else "wgpu-model"
    return rows[0]["evidence"] == identity


def expected_readbacks(test):
    # Primary maps remain backing reads. Removal also maps the backing
    # twice to verify that rejected stale work left it intact.
    cases = CAPTURES[test]
    count = max(seq[2] for seq in cases.values()) + len(EXTRA)
    kinds = ["backing"] * (count + (2 if test == REMOVAL else 0))
    for _, _, fresh in cases.values():
        kinds[fresh:fresh + len(EXTRA)] = EXTRA
    return kinds


def validate(test, request, events, diagnostics=False):
    """Require a complete stream per renderer and execution per used generation."""
    mode = request["mode"]
    expected_status = {"cpu": "not-requested", "fallback": "modeled-unavailable"}.get(mode, "ready")
    path = {"cpu": "cpu", "fallback": "cpu-fallback", "software": "software"}.get(mode, "physical")
    generations, counts, finished, executed = {}, {}, set(), set()
    selection_errors, execution_errors = [], []
    for event in events:
        renderer, generation = event["id"], event.get("generation")
        kind, status = event.get("event"), event.get("status")
        sequence = event.get("sequence")
        if (event.get("mode") != mode or type(sequence) is not int
                or (kind != "finish" and type(generation) is not int)):
            selection_errors.append("invalid mode, sequence or generation")
            continue
        if mode == "list":
            if (kind != "list" or status != "ok" or sequence != 0 or generation != 0
                    or not valid_candidates(event.get("candidates"))):
                selection_errors.append("invalid adapter listing")
        elif kind == "init":
            if renderer in generations or sequence != 0:
                selection_errors.append(f"renderer {renderer}: duplicate or invalid initialization")
            generations[renderer] = generation
            counts[renderer] = 0
            actual = event.get("request")
            if (status != expected_status or generation != int(status == "ready")
                    or not isinstance(actual, dict)
                    or {k: v for k, v in actual.items() if v is not None} != request
                    or not valid_candidates(event.get("candidates"))
                    or "selected" not in event or not selected_matches(event["selected"], request)
                    or not verified_candidate(event, request)):
                reason = event.get("reason") or "request mismatch"
                selection_errors.append(f"renderer {renderer}: unexpected selection ({status}): {reason}")
        elif (renderer not in counts or renderer in finished
              or sequence != counts[renderer] + 1):
            execution_errors.append(f"renderer {renderer}: missing or out-of-order record {sequence}")
        elif kind == "finish":
            if type(event.get("executions")) is not int or event["executions"] != counts[renderer]:
                execution_errors.append(f"renderer {renderer}: inconsistent execution count")
            finished.add(renderer)
        elif kind == "execution":
            counts[renderer] += 1
            previous = generations[renderer]
            gpu_path = path in ("physical", "software")
            if generation != previous and not (
                    gpu_path and generation == previous + 1 and (renderer, previous) in executed):
                execution_errors.append(f"renderer {renderer}: unexpected generation {generation}")
                continue
            generations[renderer] = generation
            if (status != "ok" or event.get("path") != path
                    or event.get("fallback") is not (mode == "fallback")
                    or (mode == "fallback" and event.get("reason") != "AdapterUnavailable")):
                execution_errors.append(f"renderer {renderer}: {event.get('path')} ({status}), "
                                        f"fallback={event.get('fallback')}")
            elif gpu_path and event.get("readback") not in (
                    "frame", "hybrid-resource", "texture", "backing"):
                # Supplemental maps never establish primary execution.
                if (event.get("readback") != "retained"
                        and not (diagnostics and event.get("readback") in EXTRA)):
                    execution_errors.append(f"renderer {renderer}: missing GPU result evidence")
            else:
                executed.add((renderer, generation))
        else:
            selection_errors.append(f"unexpected event {kind!r}")
    if mode == "list":
        if len(events) != 1:
            selection_errors.append("expected one adapter listing")
    else:
        expected = 2 if test == SHARED else 1
        if len(generations) != expected:
            selection_errors.append(f"expected {expected} initializations, got {len(generations)}")
        if finished != set(generations):
            execution_errors.append("missing renderer completion")
        if not generations or not set(generations.items()) <= executed:
            execution_errors.append(f"missing successful {path} execution")
    if diagnostics:
        kinds = [e.get("readback") for e in events if e.get("event") == "execution"]
        if kinds != expected_readbacks(test):
            execution_errors.append("missing or unexpected primary or diagnostic readbacks")
    return selection_errors, execution_errors


def run(request, focus, diagnostics=None):
    mode = request["mode"]
    binary = build()
    with tempfile.TemporaryDirectory(prefix="htmshell-gpu-") as tmp:
        env = dict(os.environ, TMPDIR=tmp, HTMSHELL_GPU_VALIDATION=json.dumps(request))
        env.pop("HTMSHELL_GPU_DIAGNOSTICS", None)
        if diagnostics is not None:
            env["HTMSHELL_GPU_DIAGNOSTICS"] = str(diagnostics.resolve())
        tests = discover(binary, mode, focus, env)
        args = [binary, "--test-threads=1", "--nocapture", "--color=never", "--exact"]
        if mode in PHYSICAL:
            args.append("--ignored")
        with subprocess.Popen(
            [*args, *tests], cwd=RUNTIME, env=env, stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace",
        ) as child:
            results, events, errors = parse(child.stdout, tests, child.pid)
    return evaluate(request, tests, child.returncode, results, events, errors, focus, diagnostics)


def evaluate(request, tests, exit_code, results, events, errors, focus=None, diagnostics=None):
    mode = request["mode"]
    scope = "control" if mode in CONTROL else ("filtered" if focus is not None else "full")
    if (not tests or len(set(tests)) != len(tests) or set(results) != set(tests)
            or (scope == "filtered" and tests != [focus])
            or (scope == "control" and tests != [CONTROL[mode]])
            or (scope == "full" and not complete_inventory(tests))):
        errors.append("incomplete or incorrect workload inventory")
    outcomes = {}
    for test in tests:
        records = [event for event in events if event["test"] == test]
        selection, execution = validate(test, request, records, diagnostics is not None)
        outcomes[test] = {
            "functional": results.get(test, "missing"),
            "selection": not selection,
            "execution": None if mode == "list" else not execution,
            "errors": selection + execution,
        }
    functional = exit_code == 0 and all(results.get(test) == "ok" for test in tests)
    selection = not errors and all(outcome["selection"] for outcome in outcomes.values())
    execution = None if mode == "list" else (
        not errors and all(outcome["execution"] for outcome in outcomes.values())
    )
    report = {
        "scope": scope, "filter": focus,
        "request": request, "exit_code": exit_code, "tests": outcomes,
        "events": events, "errors": errors, "functional": functional,
        "selection": selection, "execution": execution,
        "success": functional and selection and execution is not False,
    }
    if diagnostics is not None:
        report["diagnostics"] = inspect_captures(report, diagnostics)
        report["success"] &= report["diagnostics"]["success"]
    return report


def read_capture(directory, case, sequences, primary):
    path = directory / "capture.json"
    if path.stat().st_size > 1024 * 1024:
        raise ValueError("oversized capture metadata")
    data = json.loads(path.read_bytes(), object_pairs_hook=unique_fields)
    if not isinstance(data, dict):
        raise ValueError("missing capture metadata")
    identity = {k: primary[k] for k in ("test", "process", "id", "generation")}
    identity.update(case=case, fresh_sequence=sequences[2], format="Rgba8Unorm")
    for key, expected in identity.items():
        if type(data.get(key)) is not type(expected) or data[key] != expected:
            raise ValueError(f"{case}: wrong {key}")
    for key, minimum in (("scale", 1), ("revisions", 0)):
        pair = data.get(key)
        if (not isinstance(pair, list) or len(pair) != 2
                or not all(type(n) is int and n >= minimum for n in pair)):
            raise ValueError(f"{case}: invalid {key}")
    if data["revisions"][0] >= data["revisions"][1]:
        raise ValueError(f"{case}: missing scene transition")
    if not isinstance(data.get("copies"), list) or not all(
            isinstance(c, dict) and {"target", "single_layer"} <= c.keys() for c in data["copies"]):
        raise ValueError(f"{case}: incomplete copy descriptors")
    return data


def inspect_captures(report, directory):
    """Join receipts to the exact maps, even if the Rust comparison panicked."""
    try:
        from gpu_compare import compare
    except ModuleNotFoundError:  # unittest from the repository root
        from scripts.gpu_compare import compare

    events = report["events"]
    workload = report["filter"]
    expected = CAPTURES[workload]
    records = [e for e in events if e.get("event") == "execution"]
    findings, errors, cases = set(), [], {}
    if not report["selection"]:
        findings.add("adapter_selection_failure")
    if not report["execution"]:
        findings.add("execution_failure")
    if any(e.get("fallback") is True for e in records):
        findings.add("unexpected_cpu_fallback")

    kinds = expected_readbacks(workload)
    for case, sequences in expected.items():
        try:
            fresh = sequences[2]
            samples = dict(zip(("I", "P", "F", "R", "I2", "F2"),
                               (*sequences, fresh + 1, fresh + 2, fresh + 3)))
            primary = records[fresh - 1]
            for index in samples.values():
                e = records[index - 1]
                if (any(e[k] != primary[k] for k in ("process", "test", "id", "generation"))
                        or e["sequence"] != index or e["readback"] != kinds[index - 1]
                        or e["status"] != "ok" or e["path"] != "physical" or e["fallback"] is not False):
                    raise ValueError("inconsistent samples")
            folder = directory / case
            data = read_capture(folder, case, sequences, primary)
            result = compare(folder, data)
            cases[case] = dict(capture=data, sequences=samples, **result)
            findings.update(result["findings"])
            if not result["complete"]:
                errors.append(f"{case}: incomplete differences")
        except (OSError, ValueError, TypeError, KeyError, IndexError) as error:
            errors.append(f"{case}: {error}")

    if "movement" in cases and "removal" in cases:
        prior, current = cases["removal"]["capture"], cases["movement"]["capture"]
        if (any(prior[k] != current[k] for k in ("width", "height", "scale"))
                or prior["revisions"][1] != current["revisions"][0]
                or cases["movement"]["buffers"]["I"] != cases["removal"]["buffers"]["P"]):
            errors.append("movement did not start from retained removal")
    if errors or report["errors"] or not report["execution"]:
        findings.add("incomplete")
    # Hidden RGB and independent redraw differences are findings, not proof
    # of a missed update. Keep them visible without rewriting Rust's verdict.
    blocking = findings - {"full_variability", "unresolved"}
    return dict(complete="incomplete" not in findings, findings=sorted(findings),
                success=not blocking, errors=errors, cases=cases)


def summary(report):
    for error in report["errors"]:
        print(error, file=sys.stderr)
    for test, outcome in report["tests"].items():
        for error in outcome["errors"]:
            print(f"{test}: {error}", file=sys.stderr)
    adapters, rejected = set(), set()
    for event in report["events"]:
        if event.get("event") == "list":
            print(json.dumps(event.get("candidates"), indent=2))
        elif event.get("event") == "init" and event.get("selected"):
            adapters.add(json.dumps(event["selected"], sort_keys=True))
        elif event.get("event") == "init" and isinstance(event.get("candidates"), list):
            for row in event["candidates"]:
                if isinstance(row, dict) and row.get("rejection"):
                    rejected.add(f"{row.get('backend')} {row.get('name')}: {row['rejection']}")
    for reason in sorted(rejected):
        print(f"Rejected: {reason}", file=sys.stderr)
    for adapter in sorted(adapters):
        print(f"Selected: {adapter}")
    passed = sum(t["functional"] == "ok" for t in report["tests"].values())
    labels = {True: "pass", False: "FAIL", None: "n/a"}
    print(f"{report['request']['mode']} ({report['scope']}): {passed}/{len(report['tests'])} tests passed; "
          f"functional={labels[report['functional']]} selection={labels[report['selection']]} "
          f"execution={labels[report['execution']]}")
    if "diagnostics" in report:
        diag = report["diagnostics"]
        print(f"diagnostics={labels[diag['success']]} complete={diag['complete']} "
              f"findings={', '.join(diag['findings']) or 'none'}")
        for error in diag["errors"]:
            print(error, file=sys.stderr)
        for case, result in diag["cases"].items():
            stats = result["comparisons"]
            pf = stats["P:F"]
            print(f"{case}: I:P outside={stats['I:P']['outside']} "
                  f"P:F inside={pf['raw'] - pf['outside']} "
                  f"P:F visible={pf['visible']} F:R raw={stats['F:R']['raw']}")


def main():
    request, focus, output, diagnostics = arguments()
    if output and os.path.lexists(output):
        raise FileExistsError(f"report already exists: {output}")
    if diagnostics is not None:
        diagnostics.mkdir(mode=0o700)
        output = diagnostics / "report.json"
    report = run(request, focus, diagnostics)
    summary(report)
    if output:
        with output.open("x", encoding="utf-8") as file:
            json.dump(report, file, indent=2)
            file.write("\n")
    return 0 if report["success"] else 1


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, subprocess.CalledProcessError) as exc:
        sys.exit(f"validation failed: {exc}")
