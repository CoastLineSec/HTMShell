"""Synthetic controls for the offscreen retained-rendering oracle."""

import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

if __package__:
    from . import gpu_compare
else:
    import gpu_compare


def set_pixel(directory, image, x, y, rgba):
    with (directory / f"{image}.rgba").open("r+b") as file:
        file.seek(4 * (8 * y + x))
        file.write(bytes(rgba))


def fixture(directory):
    """An 8x4 frame with one known 4x2 edit crossing the two tile cores."""
    for name in gpu_compare.BUFFERS:
        (directory / f"{name}.rgba").write_bytes(bytes([10, 20, 30, 255]) * 32)
        if name not in ("I", "I2"):
            for y in (1, 2):
                for x in range(2, 6):
                    set_pixel(directory, name, x, y, [80, 90, 100, 255])
    return dict(width=8, height=4, damage=[[2, 1, 4, 2]], copies=[
        dict(dst=[2, 1, 2, 2], src=[2, 1], core=[0, 0, 4, 4], scratch=[0, 0, 5, 4],
             target=[8, 4], single_layer=True),
        dict(dst=[4, 1, 2, 2], src=[1, 1], core=[4, 0, 4, 4], scratch=[3, 0, 5, 4],
             target=[8, 4], single_layer=True),
    ])


class ComparisonTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.capture = fixture(self.root)

    def compare(self):
        return gpu_compare.compare(self.root, self.capture, known_changes=[[2, 1, 4, 2]])

    def test_exact_update_with_overlapping_rectangles(self):
        self.capture["damage"].append([3, 2, 3, 1])
        self.capture["copies"].append(self.capture["copies"][0])
        report = self.compare()
        self.assertTrue(report["complete"])
        self.assertFalse(report["findings"])
        self.assertEqual(report["geometry"]["damage_pixels"], 8)
        self.assertEqual(report["geometry"]["copy_pixels"], 8)
        self.assertEqual(report["geometry"]["overlap_pixels"], 4)
        self.assertEqual(report["comparisons"]["I:P"]["bounds"], [2, 1, 6, 3])
        self.assertEqual(report["comparisons"]["P:F"]["raw"], 0)
        self.assertEqual(report["buffers"]["P"], report["buffers"]["F"])
        self.assertEqual(report["details"]["written"], 16)

    def test_omitted_damage_even_when_backing_preserved_and_copies_exact(self):
        self.capture["damage"] = [[2, 1, 2, 2]]
        self.capture["copies"].pop()
        for y in (1, 2):
            for x in (4, 5):
                set_pixel(self.root, "P", x, y, [10, 20, 30, 255])
        report = self.compare()
        self.assertEqual(report["geometry"]["missing_pixels"], 0)
        self.assertEqual(report["geometry"]["missing_known_changes"], 4)
        self.assertEqual(report["comparisons"]["I:P"]["outside"], 0)
        self.assertEqual(report["comparisons"]["P:F"]["visible_outside"], 4)
        self.assertIn("missing_damage", report["findings"])
        self.assertIn("missing_damage_candidate", report["findings"])

    def test_duplicate_copy_cannot_hide_missing_tile(self):
        self.capture["copies"][1] = self.capture["copies"][0]
        report = self.compare()
        self.assertIn("damage_coverage", report["findings"])
        self.assertEqual(report["geometry"]["overlap_pixels"], 4)
        self.assertEqual(report["geometry"]["missing_pixels"], 4)

    def test_shifted_copy_preserving_summed_and_union_area(self):
        self.capture["copies"][1].update(dst=[5, 1, 2, 2], src=[2, 1])
        report = self.compare()
        self.assertIn("damage_coverage", report["findings"])
        self.assertEqual(report["geometry"]["copy_pixels"], 8)
        self.assertEqual(report["geometry"]["missing_pixels"], 2)
        self.assertEqual(report["geometry"]["extra_pixels"], 2)

    def test_wrong_offset_within_scratch_and_past_edge(self):
        self.capture["copies"][0]["src"][0] -= 1
        self.capture["copies"][1]["src"][0] = 4
        report = self.compare()
        self.assertIn("incorrect_source_mapping", report["findings"])
        self.assertEqual(report["geometry"]["invalid_sources"], [0, 1])

    def test_out_of_bounds_claim_cannot_pass_by_clipping(self):
        self.capture["copies"][1].update(dst=[4, 1, 5, 2], src=[1, 1])
        self.capture["damage"][0][2] = 7
        report = self.compare()
        self.assertIn("damage_coverage", report["findings"])
        self.assertEqual(report["geometry"]["invalid_damage"], [0])
        self.assertEqual(report["geometry"]["invalid_destinations"], [1])

    def test_stale_pixel_and_outside_alpha_write(self):
        set_pixel(self.root, "P", 5, 1, [10, 20, 30, 255])
        set_pixel(self.root, "P", 7, 3, [10, 20, 30, 254])
        report = self.compare()
        self.assertEqual(set(report["findings"]), {"out_of_damage_write", "incorrect_partial"})
        pf = report["comparisons"]["P:F"]
        self.assertEqual((pf["visible"], pf["outside"], pf["alpha"]), (2, 1, 1))
        self.assertEqual(pf["max_delta"], [70, 70, 70, 1])
        with (self.root / "differences.jsonl").open() as file:
            details = [json.loads(line) for line in file]
        self.assertEqual(len(details), report["details"]["total"])
        self.assertEqual([d["copies"] for d in details if d["pair"] == "P:F"], [[1], []])

    def test_invisible_outside_change_is_still_a_write(self):
        for name in gpu_compare.BUFFERS:
            set_pixel(self.root, name, 0, 0, [int(name == "P"), 2, 3, 0])
        report = self.compare()
        ip = report["comparisons"]["I:P"]
        self.assertEqual((ip["outside"], ip["visible_outside"]), (1, 0))
        self.assertIn("out_of_damage_write", report["findings"])

    def test_unstable_draw_and_readback_are_separate_observations(self):
        set_pixel(self.root, "I2", 1, 1, [11, 20, 30, 255])
        set_pixel(self.root, "F", 1, 1, [11, 20, 30, 255])
        report = self.compare()
        self.assertEqual(set(report["findings"]),
                         {"unresolved", "full_variability", "readback_instability"})
        for name in ("I:I2", "F:F2", "F:R"):
            self.assertEqual(report["comparisons"][name]["raw"], 1)

    def test_mismatch_with_an_unstable_reference_is_inconclusive(self):
        set_pixel(self.root, "F", 4, 1, [79, 90, 100, 255])
        set_pixel(self.root, "R", 4, 1, [79, 90, 100, 255])
        self.assertEqual(set(self.compare()["findings"]),
                         {"incorrect_partial", "full_variability", "unresolved"})

    def test_truncated_artifact_retains_complete_counts(self):
        with patch.object(gpu_compare, "DETAIL_LIMIT", 1):
            report = self.compare()
        self.assertFalse(report["complete"])
        self.assertIn("incomplete", report["findings"])
        self.assertEqual(report["details"]["written"], 0)
        self.assertEqual(report["details"]["total"], 16)

    def test_missing_or_truncated_control(self):
        path = self.root / "R.rgba"
        path.unlink()
        with self.assertRaises(FileNotFoundError):
            self.compare()
        path.write_bytes(b"\0")
        with self.assertRaisesRegex(ValueError, "incomplete row"):
            self.compare()
