#!/usr/bin/env python3
"""Card 189 slice 4: move many files as one server job, and its Undo (no UI; API only).

Usage (against a TEST server, never production; seed first with card189_batch_bin_check.py URL seed --n 2000):
  card189_batch_move_check.py URL roundtrip   list "Batch test", move it all into a new folder as one job,
                                              then send the job's own undo items back as one job: every file
                                              is back with the same id and name; prints both timings
  card189_batch_move_check.py URL refusals    move 3 files plus a made-up id, and one into a folder that does
                                              not exist: the made-up id and the bad folder fail alone with a
                                              reason, the rest move; then one single Move still works
"""
import argparse
import os
import sys
import time
import urllib.parse

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from card189_batch_bin_check import FOLDER_NAME, Api, folder_of, poll  # noqa: E402
from card189_restore_many_check import batch, listing  # noqa: E402


def new_folder(api, user, name):
    code, r = api.call("POST", "api/folders?" + urllib.parse.urlencode({"path": user, "name": name}))
    if code not in (200, 201):
        sys.exit(f"FAIL make folder: {code} {r}")
    return r.get("path") or f"{user}/{name}"


def roundtrip(api, user, folder):
    before = listing(api, folder)
    if not before:
        sys.exit("FAIL no files (seed first); a check over 0 items is a fail")
    to = new_folder(api, user, f"Moved {int(time.time())}")
    t = time.time()
    st = poll(api, batch(api, {"op": "move", "folder": to, "ids": list(before)}, "move"))
    took = time.time() - t
    moved = listing(api, to)
    ok1 = st["state"] == "done" and st["moved"] == len(before) and not st["failed"] and moved == before
    print(("PASS" if ok1 else "FAIL") + f": moved {st['moved']} of {len(before)} in {took:.1f} s, "
          f"{len(moved)} listed in the new folder, failed {st['failed'][:3]}")
    undo = [r["undo"] for r in st["results"]]
    t = time.time()
    st = poll(api, batch(api, {"op": "move", "items": undo}, "undo"))
    took = time.time() - t
    after = listing(api, folder)
    ok2 = st["state"] == "done" and st["moved"] == len(before) and not st["failed"] and after == before
    diff = len(set(before.items()) ^ set(after.items()))
    print(("PASS" if ok2 else "FAIL") + f": undo moved {st['moved']} back in {took:.1f} s, {diff} differ from before")
    sys.exit(0 if ok1 and ok2 else 1)


def refusals(api, user, folder):
    before = listing(api, folder)
    ids = sorted(before)[:4]
    if len(ids) < 4:
        sys.exit("FAIL need 4 files (seed first)")
    to = new_folder(api, user, f"Refusals {int(time.time())}")
    body = {"op": "move", "folder": to, "ids": ids[:3] + ["no-such-id-189"],
            "items": [{"id": ids[3], "folder": f"{user}/No such folder 189"}]}
    st = poll(api, batch(api, body, "move"))
    failed = {f["id"]: f["why"] for f in st["failed"]}
    moved = listing(api, to)
    ok = st["moved"] == 3 and set(failed) == {"no-such-id-189", ids[3]} and set(moved) == set(ids[:3])
    print(("PASS" if ok else "FAIL") + f": moved {st['moved']}, failed {failed}")
    code, r = api.call("POST", f"api/files/{ids[0]}/move?" + urllib.parse.urlencode({"folder": folder}))
    back = listing(api, folder)
    ok2 = code == 200 and ids[0] in back
    print(("PASS" if ok2 else "FAIL") + f": single Move back: {code} {r}")
    st = poll(api, batch(api, {"op": "move", "folder": folder, "ids": ids[1:3]}, "tidy"))
    sys.exit(0 if ok and ok2 and st["moved"] == 2 else 1)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("url")
    ap.add_argument("mode", choices=["roundtrip", "refusals"])
    ap.add_argument("--user", default="ada")
    ap.add_argument("--password", default="adapassword")
    a = ap.parse_args()
    api = Api(a.url, a.user, a.password)
    folder = folder_of(api, a.user)
    assert folder.endswith(FOLDER_NAME)
    if a.mode == "roundtrip":
        roundtrip(api, a.user, folder)
    else:
        refusals(api, a.user, folder)


if __name__ == "__main__":
    main()
