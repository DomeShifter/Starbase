#!/usr/bin/env python3
"""Card 189 slice 3: restore many Bin items as one server job (no UI; API only).

Usage (against a TEST server, never production; seed first with card189_batch_bin_check.py URL seed --n 2000):
  card189_restore_many_check.py URL roundtrip    list "Batch test", bin it all as one job, restore all of it as
                                                 one job, list again: same ids, same names, same folder
  card189_restore_many_check.py URL taken        bin 3 files, upload a new file under the first one's name,
                                                 restore the 3 plus a made-up Bin name: the first comes back as
                                                 "name (2)", the made-up one fails alone, the new file is kept
For the restart check: `roundtrip --restart-pause 20` pauses 20 s after starting the restore so the
test server can be restarted meanwhile; the job must still end "done" with every file back.
"""
import argparse
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from card189_batch_bin_check import FOLDER_NAME, Api, folder_of, poll  # noqa: E402
import urllib.parse  # noqa: E402


def listing(api, folder):
    """{id: name} of the files in `folder`."""
    code, files = api.call("GET", "api/files")
    if code != 200:
        sys.exit(f"FAIL list: {code} {files}")
    files = files.get("files", files) if isinstance(files, dict) else files
    return {f["id"]: f.get("name") for f in files if isinstance(f, dict) and f.get("id") and f.get("folder") == folder}


def batch(api, body, what):
    code, r = api.call("POST", "api/files/batch", body)
    if code != 202:
        sys.exit(f"FAIL start {what}: {code} {r}")
    print(f"{what}: job {r['job']} total {r['total']}")
    return r["job"]


def bin_all(api, ids):
    st = poll(api, batch(api, {"op": "bin", "ids": ids}, "bin"))
    if st["state"] != "done" or st["binned"] != len(ids) or st["failed"]:
        sys.exit(f"FAIL bin: {st['state']} {st['binned']}/{len(ids)} failed {st['failed'][:3]}")
    return [{"bin": r["bin"], "original": r["original"]} for r in st["results"]]


def roundtrip(api, folder, pause):
    before = listing(api, folder)
    if not before:
        sys.exit("FAIL no files (seed first); a check over 0 items is a fail")
    items = bin_all(api, list(before))
    if listing(api, folder):
        sys.exit("FAIL files still in the folder after the Bin job")
    t = time.time()
    job = batch(api, {"op": "restore", "items": items}, "restore")
    if pause:
        print(f"restart the test server now ({pause} s)")
        time.sleep(pause)
    st = poll(api, job)
    took = time.time() - t
    after = listing(api, folder)
    ok = st["state"] == "done" and st["restored"] == len(items) and not st["failed"] and after == before
    diff = len(set(before.items()) ^ set(after.items()))
    print(("PASS" if ok else "FAIL") + f": {st['restored']} of {len(items)} back in {took:.1f} s, "
          f"{len(after)} listed, {diff} differ from before, failed {st['failed'][:3]}")
    sys.exit(0 if ok else 1)


def taken(api, user, folder):
    before = listing(api, folder)
    ids = sorted(before)[:3]
    if len(ids) < 3:
        sys.exit("FAIL need 3 files (seed first)")
    items = bin_all(api, ids)
    first = before[ids[0]]
    q = urllib.parse.urlencode({"name": first, "as_is": "1", "folder": folder})
    code, made = api.call("POST", "api/files?" + q, raw=b"new")
    if code not in (200, 201):
        sys.exit(f"FAIL upload under the taken name: {code} {made}")
    st = poll(api, batch(api, {"op": "restore", "items": items + [{"bin": "no-such-bin-item-189"}]}, "restore"))
    after = listing(api, folder)
    stem, dot, ext = first.rpartition(".")
    numbered = f"{stem} (2).{ext}" if dot else f"{first} (2)"
    failed = [f.get("bin") for f in st["failed"]]
    ok = (st["restored"] == 3 and failed == ["no-such-bin-item-189"] and after.get(ids[0]) == numbered
          and all(after.get(i) == before[i] for i in ids[1:]) and first in after.values())
    print(("PASS" if ok else "FAIL") + f": restored {st['restored']}, first back as {after.get(ids[0])!r} "
          f"(want {numbered!r}), failed {st['failed']}")
    sys.exit(0 if ok else 1)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("url")
    ap.add_argument("mode", choices=["roundtrip", "taken"])
    ap.add_argument("--user", default="ada")
    ap.add_argument("--password", default="adapassword")
    ap.add_argument("--restart-pause", type=int, default=0)
    a = ap.parse_args()
    api = Api(a.url, a.user, a.password)
    folder = folder_of(api, a.user)
    assert folder.endswith(FOLDER_NAME)
    if a.mode == "roundtrip":
        roundtrip(api, folder, a.restart_pause)
    else:
        taken(api, a.user, folder)


if __name__ == "__main__":
    main()
