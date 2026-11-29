#!/usr/bin/env python3
"""Check the spell dictionaries are served to the browser (spellcheck job A) on a CT105 test server.

Run: python3 testing/spell-assets-input.py --testn 53
Expected: from each app's page (Sheets /, Docs /docs/, Slides /slides/) a window fetch of the
absolute /spell/<en-gb|en-us>/spelling.{aff,dic} is 200 with the right size; the Accept-Encoding
header the browser sends gets br or gzip back when the site was pre-compressed (PRECOMPRESS=1 on
the test server; otherwise it is reported as identity, not a failure); /api/words works from the
page (signed in: list, add, remove; signed out: 401).
"""

import argparse
import json
from pathlib import Path
import sys
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

JS = """async ([url, method, body]) => {
  const r = await fetch(url, {method, headers: body ? {'content-type': 'application/json'} : {}, body});
  const t = await r.text();
  return {status: r.status, enc: r.headers.get('content-encoding'), len: t.length, text: t.length < 2000 ? t : ''};
}"""


def check(browser, testn):
    tag = uuid4().hex[:6]
    with Session(browser, testn=testn) as s:
        seen = []
        s.pg.on("request", lambda rq: seen.append(rq.url) if "/spell/" in rq.url else None)
        for app in ("/", "/docs/", "/slides/"):
            seen.clear()
            s.pg.goto(s.base + app)
            s.pg.wait_for_timeout(4000)
            assert not seen, f"{app}: spell files fetched at app start: {seen}"
            print(f"{app}: no /spell/ request at app start", flush=True)
            for lang in ("en-gb", "en-us"):
                for ext, minimum in (("aff", 2000), ("dic", 400000)):
                    r = s.pg.evaluate(JS, [f"/spell/{lang}/spelling.{ext}", "GET", None])
                    assert r["status"] == 200 and r["len"] > minimum, (app, lang, ext, r["status"], r["len"])
                    print(f"{app} {lang}.{ext}: 200, {r['len']} chars, content-encoding={r['enc'] or 'identity'}", flush=True)
        s.pg.goto(s.base + "/")
        assert s.pg.evaluate(JS, ["/api/words", "GET", None])["status"] == 401, "signed out must get 401"
        s.sign_in("ada")
        s.pg.goto(s.base + "/docs/")
        word = f"zq{tag}"
        add = json.loads(s.pg.evaluate(JS, ["/api/words", "POST", json.dumps({"word": word})])["text"])
        assert word in add["words"], add
        assert word in json.loads(s.pg.evaluate(JS, ["/api/words", "GET", None])["text"])["words"]
        rem = json.loads(s.pg.evaluate(JS, [f"/api/words/{word}", "DELETE", None])["text"])
        assert word not in rem["words"], rem
    print(f"PASS {browser}: dictionaries served at /spell from all three apps, words API from a page", flush=True)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--testn", type=int, required=True)
    p.add_argument("--browser", choices=("chromium", "firefox"), default="chromium")
    p.add_argument("--remote", action="store_true")
    a = p.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/spell-assets-input", env="set -o pipefail &&"))
    check(a.browser, a.testn)
