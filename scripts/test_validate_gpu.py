"""Offline runner checks using synthetic, serial libtest output."""

from contextlib import redirect_stdout
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch


spec = importlib.util.spec_from_file_location("runner", Path(__file__).with_name("validate-gpu.py"))
runner = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runner)

GPU = dict(name="Example", backend="Vulkan", device_type="IntegratedGpu", vendor=1, device=2,
           driver="", driver_info="", rank=[0, 0, "example", 1, 2], pci="0000:00:02.0")
CANDIDATE = dict(GPU, eligible=True, accepted=True, rejection=None, identity_error=None,
                 evidence=dict(basis="wgpu-pci", name="Example", vendor=1, device=2, pci=GPU["pci"]))
INIT = dict(event="init", status="ready", selected=GPU, candidates=[CANDIDATE])
DRAW = dict(event="execution", path="physical", status="ok", fallback=False, readback="frame")


def stream(*records, mode="vulkan", test=None, failed=False):
    name = test or runner.CONTROL.get(mode, runner.OWNERSHIP)
    base = dict(mode=mode, test=name, process=27, category="offscreen", id=1)
    log = f"test {name} ... "
    counts = {}
    for record in records:
        renderer = record.get("id", 1)
        seq = counts.get(renderer, 0)
        attrs = dict(sequence=seq, generation=int(mode not in ("cpu", "fallback", "list")))
        if record["event"] == "init":
            attrs["request"] = {"mode": mode}
        log += "HTM_GPU " + json.dumps(base | attrs | record) + "\n"
        counts[renderer] = seq + 1
    if mode != "list":
        for renderer, count in counts.items():
            end = dict(base, event="finish", id=renderer, sequence=count, executions=count - 1)
            log += "HTM_GPU " + json.dumps(end) + "\n"
    if failed:
        return log + "FAILED\n\ntest result: FAILED. 0 passed; 1 failed; 0 ignored;\n"
    return log + "ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored;\n"


def replay(log, mode="vulkan", name=runner.OWNERSHIP, code=0):
    with redirect_stdout(io.StringIO()):
        parsed = runner.parse(io.StringIO(log), [name], 27)
    focus = name if mode in runner.PHYSICAL else None
    return runner.evaluate({"mode": mode}, [name], code, *parsed, focus)


def report(*records, mode="vulkan", test=None, failed=False):
    return replay(stream(*records, mode=mode, test=test, failed=failed), mode,
                  test or runner.CONTROL.get(mode, runner.OWNERSHIP), 101 if failed else 0)


class RunnerTests(unittest.TestCase):
    def test_successful_harness_does_not_override_incomplete_or_wrong_evidence(self):
        for records in (
            (), (DRAW,), (INIT,), (INIT, INIT, DRAW), (INIT, dict(DRAW, test="other")),
            (INIT, dict(DRAW, id=2)), (INIT, DRAW, dict(DRAW, generation=2), DRAW),
            (INIT, DRAW, dict(DRAW, path="cpu-fallback", fallback=True)),
            (INIT, dict(DRAW, path="cpu")), (INIT, dict(DRAW, status="failed")),
            (INIT, dict(DRAW, readback=None)), (INIT, dict(DRAW, readback="retained")),
            (dict(INIT, candidates=[]), DRAW),
            (dict(INIT, candidates=[dict(CANDIDATE, eligible=False)]), DRAW),
            (dict(INIT, selected=dict(GPU, backend="Gl")), DRAW),
        ):
            with self.subTest(records=records):
                self.assertFalse(report(*records)["success"])

    def test_two_renderers_and_reset(self):
        second = dict(INIT, id=2)
        self.assertFalse(report(INIT, DRAW, second, DRAW, test=runner.SHARED)["success"])
        valid = report(INIT, DRAW, second, dict(DRAW, id=2), dict(DRAW, generation=2),
                       test=runner.SHARED)
        self.assertTrue(valid["success"])

    def test_assertion_can_fail_after_valid_gpu_execution(self):
        result = report(INIT, DRAW, failed=True)
        self.assertFalse(result["success"])
        self.assertFalse(result["functional"])
        self.assertTrue(result["selection"])
        self.assertTrue(result["execution"])

    def test_independent_controls(self):
        listing = report(dict(event="list", status="ok", candidates=[]), mode="list")
        self.assertTrue(listing["success"])
        self.assertIsNone(listing["execution"])
        cpu = dict(INIT, status="not-requested", selected=None, candidates=[])
        fallback = dict(cpu, status="modeled-unavailable")
        software = dict(GPU, device_type="Cpu")
        cpu_adapter = dict(CANDIDATE | software, evidence={"basis": "wgpu-cpu"})
        for mode, init, path in (
            ("cpu", cpu, "cpu"),
            ("fallback", fallback, "cpu-fallback"),
            ("software", dict(INIT, selected=software, candidates=[cpu_adapter]), "software"),
        ):
            with self.subTest(mode=mode):
                execution = dict(DRAW, path=path, fallback=mode == "fallback")
                if mode == "fallback":
                    execution["reason"] = "AdapterUnavailable"
                self.assertTrue(report(init, execution, mode=mode)["success"])
                self.assertFalse(report(init, DRAW, mode=mode)["success"])

    def test_missing_terminal_or_interior_record_cannot_be_hidden_by_an_earlier_map(self):
        log = stream(INIT, DRAW, dict(DRAW, generation=2))
        self.assertTrue(replay(log)["success"])
        lines = log.splitlines(keepends=True)
        for index in range(4):
            with self.subTest(removed=index):
                self.assertFalse(replay("".join(lines[:index] + lines[index + 1:]))["success"])
        for broken in ("HTM_GPU {\n", "HTM_GPU\n", 'HTM_GPU {"test":1,"test":2}\n'):
            self.assertFalse(replay(log.replace("ok\n", broken + "ok\n"))["success"])
        self.assertFalse(replay(log.rstrip().split("test result:")[0])["success"])
        self.assertFalse(replay(log, code=-9)["success"])
        self.assertFalse(replay("")["success"])
        self.assertFalse(runner.evaluate({"mode": "auto"}, [], 0, {}, [], [])["success"])

    def test_late_failure_wrong_process_and_retained_only_generation(self):
        for last in (
            dict(DRAW, status="failed"), dict(DRAW, process=28), dict(DRAW, category="native"),
            dict(DRAW, generation=2, readback="retained"), dict(DRAW, sequence=1),
            dict(DRAW, fallback=True, path="cpu-fallback"),
        ):
            with self.subTest(last=last):
                self.assertFalse(report(INIT, DRAW, last)["success"])
        self.assertFalse(report(dict(INIT, candidates=[None, CANDIDATE]), DRAW)["success"])
        self.assertFalse(report(dict(INIT, status="unavailable", selected=None), DRAW)["success"])
        self.assertFalse(report(INIT, DRAW, dict(INIT, id=2), dict(DRAW, id=2),
                                dict(DRAW, id=2, status="failed"), test=runner.SHARED)["success"])

    def test_discovery_and_filtered_scope(self):
        names = [runner.COUNTER, runner.SHARED, runner.OWNERSHIP]
        names.extend(f"render::gpu::case{i}" for i in range(40))
        listing = "".join(f"{name}: test\n" for name in names)
        with patch.object(runner.subprocess, "check_output", return_value=listing):
            for focus in ("", "unknown", "case1"):
                with self.assertRaises(ValueError):
                    runner.discover("unused", "auto", focus, {})
            self.assertEqual(runner.discover("unused", "auto", None, {}), names)
        with patch.object(runner.subprocess, "check_output", return_value=""):
            with self.assertRaises(ValueError):
                runner.discover("unused", "auto", None, {})
        result = report(INIT, DRAW)
        self.assertTrue(result["success"])
        self.assertEqual(result["scope"], "filtered")
        self.assertEqual(result["filter"], runner.OWNERSHIP)
        self.assertFalse(runner.evaluate(result["request"], [runner.OWNERSHIP], 0,
                                         {runner.OWNERSHIP: "ok"}, result["events"], [])["success"])

    def test_existing_report_is_neither_reused_nor_overwritten(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp, "old.json")
            path.write_text('{"success":true}', encoding="utf-8")
            with patch.object(runner, "arguments", return_value=({"mode": "cpu"}, None, path)), \
                    patch.object(runner, "run") as run:
                with self.assertRaises(FileExistsError):
                    runner.main()
                run.assert_not_called()
            self.assertEqual(path.read_text(encoding="utf-8"), '{"success":true}')
