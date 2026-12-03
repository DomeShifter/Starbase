#!/usr/bin/env python3
"""Tests of the bench itself (card 190): python3 -I testing/bench/test_bench.py (needs Pillow + ffmpeg)."""
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bench  # noqa: E402
import genlib  # noqa: E402


class Guards(unittest.TestCase):
    def test_generator_refuses_other_paths(self):
        for p in ("/tmp", "/srv/bench-share-other", "/srv/bench-share/../build"):
            with self.assertRaises(genlib.Refused):
                genlib.guard(p, mounts=None)

    def test_generator_needs_a_network_share(self):
        with tempfile.NamedTemporaryFile("w", delete=False) as f:
            f.write("/dev/sda1 /srv/bench-share ext4 rw 0 0\n")
        with self.assertRaises(genlib.Refused):
            genlib.guard("/srv/bench-share/lib-18k", mounts=f.name)
        with open(f.name, "w") as g:
            g.write("//nas/bench /srv/bench-share cifs rw 0 0\n")
        self.assertEqual(genlib.guard("/srv/bench-share/lib-18k", mounts=f.name), "/srv/bench-share/lib-18k")

    def test_bench_refuses_anything_but_a_local_test_server_with_the_library(self):
        lib = "/srv/bench-share/lib-18k"
        ok = ("sstest20", "http://127.0.0.1:3120", lib, [lib])
        bench.guard(*ok)
        for bad in (("starsheets", *ok[1:]), (ok[0], "http://10.0.0.5:3006", *ok[2:]),
                    (*ok[:2], "/data/james", ["/data/james"]), (*ok[:3], ["/srv/bench-share/lib-50k"])):
            with self.assertRaises(bench.Refused, msg=str(bad)):
                bench.guard(*bad)


class Judging(unittest.TestCase):
    B = {"18k/ct105/x": {"median": 100}}

    def test_within_30_percent_passes_more_fails(self):
        self.assertEqual(bench.judge("18k", "ct105", "x", [120, 125, 129, 200, 90], 5, self.B)["result"], "PASS")
        self.assertTrue(bench.judge("18k", "ct105", "x", [131, 140, 150], 5, self.B)["result"].startswith("FAIL"))

    def test_zero_items_always_fails(self):
        self.assertTrue(bench.judge("18k", "ct105", "x", [1], 0, self.B)["result"].startswith("FAIL (0"))
        self.assertTrue(bench.judge("18k", "ct105", "y", [1], 0, {})["result"].startswith("FAIL (0"))

    def test_baselines_are_per_size_and_box(self):
        self.assertEqual(bench.judge("50k", "ct105", "x", [500], 5, self.B)["result"], "NEW (no baseline)")
        self.assertEqual(bench.judge("18k", "fw16", "x", [500], 5, self.B)["result"], "NEW (no baseline)")
        b = bench.accept([bench.judge("18k", "ct105", "x", [90], 5, self.B)], "ct105", dict(self.B), "abc", "2026-12-02")
        self.assertEqual(b["18k/ct105/x"], {"median": 90, "date": "2026-12-02", "commit": "abc"})


class MonthFolder(unittest.TestCase):
    def test_counts_only_the_month_folders_own_files(self):
        listing = {"files": [{"folder": "b/Pictures/2020/05"}, {"folder": "b/Pictures/2020/05"},
                             {"folder": "b/Pictures/2020/06"}, {"folder": "b/Pictures/2020/05/x"}]}
        self.assertEqual(bench.month_files(listing, "b/Pictures/2020/05"), 2)
        self.assertEqual(bench.month_files(None, "b/Pictures/2020/05"), 0)


class Generator(unittest.TestCase):
    def test_plan_matches_james_library_shape(self):
        items = genlib.plan("18k")
        pics = [i for i in items if i[1] in ("pic", "full")]
        self.assertEqual(len(pics), 18413)
        self.assertEqual(sum(1 for i in items if i[1] == "vid"), 697)
        self.assertEqual(len({os.path.dirname(i[0]) for i in items}), 199)
        self.assertEqual(sum(1 for i in items if i[1] == "full"), 300)
        self.assertAlmostEqual(sum(1 for i in pics if i[5]) / len(pics), 0.5, delta=0.01)
        self.assertEqual(len({i[0] for i in items}), len(items))

    def test_every_file_is_unique_valid_and_dated_and_a_rerun_writes_nothing(self):
        from PIL import Image
        every = [i for i in genlib.plan("18k") if i[0].startswith("2010/0")]
        small = [i for i in every if i[1] != "vid"][:400] + [i for i in every if i[1] == "vid"][:60]
        orig = genlib.plan
        genlib.plan = lambda size: small
        try:
            bases = {"pic": genlib.base_jpegs(False), "full": genlib.base_jpegs(False), "vid": genlib.base_video()}
            with tempfile.TemporaryDirectory() as d:
                written, man = genlib.build(d, "18k", bases, 4)
                self.assertEqual(written, len(small))
                again, man2 = genlib.build(d, "18k", bases, 4)
                self.assertEqual(again, 0)
                self.assertEqual(man, man2)
                self.assertEqual(genlib.check(d, "18k")[0], 0)
                blobs = [genlib.content(i, bases) for i in small]
                self.assertEqual(len(set(blobs)), len(blobs), "identical files would be skipped by Photos")
                pic = next(i for i in small if i[1] == "pic" and i[5])
                with Image.open(os.path.join(d, pic[0])) as im:
                    ex = im.getexif()
                    self.assertEqual(ex.get_ifd(0x8769)[0x9003], pic[3])
                    self.assertIn(2, ex.get_ifd(0x8825))
                vid = next(i for i in small if i[1] == "vid")
                self.assertTrue(open(os.path.join(d, vid[0]), "rb").read().endswith(f"video {vid[2]}".encode()))
        finally:
            genlib.plan = orig


class Waiting(unittest.TestCase):
    """The long waits fail only when nothing moves for 10 minutes, never after a fixed time."""

    def clock(self):
        t = [0.0]
        return t, (lambda: t[0])

    def test_slow_but_moving_never_times_out(self):
        t, now = self.clock()
        st = bench.Stall(stall_s=600, hard_s=10**9, now=now)
        for i in range(1, 1000):  # 1000 checks a minute apart, one more picture each time = 16 h
            t[0] = i * 60.0
            self.assertIsNone(st.check((i, 5), 0.0))

    def test_no_change_and_idle_server_fails_after_the_stall_time(self):
        t, now = self.clock()
        st = bench.Stall(stall_s=600, now=now)
        for i in range(1, 11):
            t[0] = i * 60.0
            self.assertIsNone(st.check((7, 3), 1.0))
        t[0] = 661.0  # first sample (t=60) is the last "move"
        self.assertIn("no progress", st.check((7, 3), 1.0))

    def test_a_busy_server_counts_as_progress(self):
        t, now = self.clock()
        st = bench.Stall(stall_s=600, busy_cpu=0.2, now=now)
        for i in range(1, 30):  # counts frozen, server burning half a core
            t[0] = i * 60.0
            self.assertIsNone(st.check((7, 3), i * 30.0))

    def test_hard_cap(self):
        t, now = self.clock()
        st = bench.Stall(stall_s=600, hard_s=3600, now=now)
        t[0] = 3601.0
        self.assertIn("hard cap", st.check((1,), 0.0))

    def test_rate(self):
        self.assertEqual(bench.rate_per_min(100, 400, 60), 300)
        self.assertEqual(bench.rate_per_min(0, 10, 0), 0)


if __name__ == "__main__":
    unittest.main()
