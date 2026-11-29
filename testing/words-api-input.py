#!/usr/bin/env python3
"""Check the personal dictionary API (spellcheck S3) with two real accounts on a CT105 test server.

Run: python3 testing/words-api-input.py --testn 52

No UI yet: this signs in as ada and a second seeded user and calls /api/words with real cookies.
Expected: signed out gets 401; add is lower-cased and de-duplicated; empty and 65-letter words get 400;
import merges; each account sees only its own list; delete removes one word.
"""

import argparse
import json
from pathlib import Path
import subprocess
import sys
import time
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

JSON = {"content-type": "application/json"}


def call(req, base, method, path, body=None):
    r = req.fetch(base + "/api/" + path, method=method, headers=JSON, data=json.dumps(body) if body is not None else None)
    return r.status, (r.json() if r.status == 200 else None)


def check(browser, testn, second):
    tag = uuid4().hex[:6]
    with Session(browser, testn=testn) as a:
        base = a.base
        cb = a.b.new_context()  # second, separate cookie jar for the second user
        A = lambda m, p, body=None: call(a.ctx.request, base, m, p, body)
        B = lambda m, p, body=None: call(cb.request, base, m, p, body)
        assert A("GET", "words")[0] == 401, "signed out must get 401"
        a.sign_in("ada")
        r = cb.request.post(base + "/api/login", data=json.dumps({"username": second, "password": {"bob": "bobspassword"}.get(second, second + "password")}), headers=JSON)
        assert r.status == 200, f"second login {r.status}"
        word = f"zq{tag}"
        got = A("POST", "words", {"word": word})[1]["words"]
        assert got.count(word) == 1, got
        assert A("POST", "words", {"word": word.upper()})[1]["words"].count(word) == 1, "duplicate/case"
        assert A("POST", "words", {"word": "   "})[0] == 400
        assert A("POST", "words", {"word": "a" * 65})[0] == 400, "65 must fail"
        assert A("POST", "words", {"word": "a" * 64})[0] == 200, "64 must pass"
        status, merged = A("POST", "words/import", {"words": [f"{word}x", word, ""]})
        assert status == 200 and f"{word}x" in merged["words"] and merged["added"] == 1, merged
        assert word not in B("GET", "words")[1]["words"], "second user must not see ada's words"
        assert B("DELETE", f"words/{word}")[0] == 200
        assert word in A("GET", "words")[1]["words"], "deleting as another user must not touch ada's list"
        print("basic ok", flush=True)
        # cap: fill the second user's list to 5000 then one more must fail
        bw = [f"cap{tag}{i:05d}" for i in range(5000)]
        st, imp = B("POST", "words/import", {"words": bw})
        print("import 5000 ->", st, (len(imp["words"]), imp["added"]) if imp else None, flush=True)
        st, _ = B("POST", "words", {"word": f"over{tag}"})
        n = len(B("GET", "words")[1]["words"])
        print("add past cap ->", st, "list size", n, flush=True)
        assert n <= 5000 and st == 400, "5000 cap must hold"
        # survives restart
        subprocess.run(["docker", "restart", f"sstest{testn}"], check=True, capture_output=True)
        for _ in range(60):
            time.sleep(2)
            try:
                if A("GET", "words")[0] == 200: break
            except Exception: pass
        assert word in A("GET", "words")[1]["words"], "ada's word must survive a restart"
        assert len(B("GET", "words")[1]["words"]) == n, "second user's list must survive a restart"
        for w in (word, f"{word}x", "a" * 64):
            assert w not in A("DELETE", f"words/{w}")[1]["words"]
        cb.close()
    print(f"PASS {browser}: personal dictionary API (401, add, dup, 64/65, import, isolation, 5000 cap, restart, delete)", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"), default="chromium")
    parser.add_argument("--second", default="bob", help="name of a second seeded user")
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/words-api-input", env="set -o pipefail &&"))
    check(args.browser, args.testn, args.second)
