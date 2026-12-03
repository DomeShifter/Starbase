#!/usr/bin/env python3
# Last updated: 2026-12-03T06:52:09Z
"""Card 208: how long Photos > People's face pictures take, as the People page asks for them.
    card208_people_face_timing.py URL USER PASS [--at-once 6]
Seed first (testing/seed_people_questions.py) so the list has "Same person?" questions and many
unnamed groups. Then this script reads the People list once, and asks for every face picture
the page shows (questions first, then people, then unnamed groups) `--at-once` at a time, like
the app (photos.rs AT_ONCE), with a fresh `?v=` so the server's kept crop is used if it is there
and made if not. Meanwhile one thread keeps reading the People list (as the page's poll does).
Prints per face: url, queued/started/finished ms, status; then the time until all question
faces were in, until all faces were in, and the list's worst answer time while faces loaded.
Before card 208 the crop ran under the server's store lock, so faces came one at a time and the
list waited behind them; after, crops run side by side. FAIL when any question face is not 200."""
import argparse, os, sys, threading, time
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from card182_people_merge_api_check import Api  # noqa: E402


def face_urls(v):
    out = []
    def add(f, kind):
        if isinstance(f, dict) and f.get("face") is not None and f.get("id"):
            out.append((kind, f"api/photos/people/face/{f['face']}/{f['id']}?v={f.get('v', '')}"))
    for q in v.get("questions", []):
        add(q.get("b"), "question")
        add(q.get("a"), "question")
    for c in v.get("people", []):
        add(c.get("cover"), "person")
    for g in v.get("groups", []):
        add(g.get("cover"), "group")
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("url"); ap.add_argument("user"); ap.add_argument("pw")
    ap.add_argument("--at-once", type=int, default=6)
    a = ap.parse_args()
    api = Api(a.url, a.user, a.pw)
    code, v = api.call("GET", "api/photos/people")
    if code != 200 or not isinstance(v, dict):
        print("FAIL people list", code); return 1
    urls = face_urls(v)
    nq = sum(1 for k, _ in urls if k == "question")
    print(f"questions: {len(v.get('questions', []))}, faces to load: {len(urls)} ({nq} on question cards)")
    if nq == 0:
        print("FAIL no Same person? questions: seed first"); return 1
    t0 = time.monotonic(); ms = lambda: round((time.monotonic() - t0) * 1000)
    done, worst_list = threading.Event(), [0]
    def poll():
        while not done.is_set():
            s = time.monotonic(); api.call("GET", "api/photos/people")
            worst_list[0] = max(worst_list[0], round((time.monotonic() - s) * 1000))
    threading.Thread(target=poll, daemon=True).start()
    def one(kind_url):
        kind, url = kind_url
        q = ms(); s = ms(); code, _ = api.call("GET", url); f = ms()
        return kind, url, q, s, f, code
    with ThreadPoolExecutor(a.at_once) as ex:
        rows = list(ex.map(one, urls))
    done.set()
    for kind, url, q, s, f, code in rows:
        print(f"{kind:8} {code} start {s:6} ms  done {f:6} ms  {url}")
    qdone = max(f for k, _, _, _, f, _ in rows if k == "question")
    print(f"all question faces in: {qdone} ms; all faces in: {max(r[4] for r in rows)} ms; worst list answer meanwhile: {worst_list[0]} ms")
    bad = [r for r in rows if r[0] == "question" and r[5] != 200]
    print("FAIL question faces not 200:" if bad else "PASS every question face loaded", len(bad) or "")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
