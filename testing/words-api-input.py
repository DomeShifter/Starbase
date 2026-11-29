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
import sys
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

JSON = {"content-type": "application/json"}


def call(session, method, path, body=None):
    r = session.pg.request.fetch(session.base + "/api/" + path, method=method, headers=JSON, data=json.dumps(body) if body is not None else None)
    return r.status, (r.json() if r.status == 200 else None)


def check(browser, testn, second):
    tag = uuid4().hex[:6]
    with Session(browser, testn=testn) as a, Session(browser, testn=testn) as b:
        assert call(a, "GET", "words")[0] == 401, "signed out must get 401"
        a.sign_in("ada")
        b.sign_in(second)
        word = f"zq{tag}"
        got = call(a, "POST", "words", {"word": word})[1]["words"]
        assert got.count(word) == 1, got
        assert call(a, "POST", "words", {"word": "   "})[0] == 400
        assert call(a, "POST", "words", {"word": "a" * 65})[0] == 400
        status, merged = call(a, "POST", "words/import", {"words": [f"{word}x", word, ""]})
        assert status == 200 and f"{word}x" in merged["words"] and merged["added"] == 1, merged
        assert word not in call(b, "GET", "words")[1]["words"], "second user must not see ada's words"
        assert call(b, "DELETE", f"words/{word}")[0] == 200
        assert word in call(a, "GET", "words")[1]["words"], "deleting as another user must not touch ada's list"
        for w in (word, f"{word}x"):
            assert w not in call(a, "DELETE", f"words/{w}")[1]["words"]
    print(f"PASS {browser}: personal dictionary API (401, add, duplicate, import, isolation, delete)", flush=True)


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
