#!/usr/bin/env python3
"""Card 355 S3e (list E, wasm start-up + real network): a public Slides link opened signed out, and signed in as a second user.
The page's WHOLE network log may hold only the app's static files and /api/public/<token>/{meta,content} (the content request once
for the document). Never /api/info, /api/users, /api/files, /api/live, /api/grammar, /api/settings, nor another host.
Run: SBK_BROWSER=chromium|firefox SLOT=s355e ~/.claude/tools/starbase-browser-kit run JOB testing/card355-s3e-public-slides-input.py
Exit 1 on a FAIL, 3 when set-up fails (the test is broken, not the product)."""
import json, re, sys, time
from urllib.parse import urlparse
from starbase_browser import session

FAILS = []
def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:400], flush=True)
    if not ok:
        FAILS.append(what)
        if what.startswith("setup:"): print("INVALID: " + what, flush=True)
    return ok

BAD = re.compile(r"^/api/(info|users|files|live|grammar|login|me|settings|bin|folders|sharing)")

def run_page(s, ctx, token, label):
    page = ctx.new_page()
    seen = []
    page.on("request", lambda r: seen.append(r.url))
    page.goto(s.base + f"/api/public/{token}", wait_until="commit")
    time.sleep(25)  # the wasm app starts, asks meta then content, draws
    page.screenshot(path=f"{s.shots}/public-{label}.png")
    base = urlparse(s.base)
    others = [u for u in seen if urlparse(u).netloc != base.netloc and not u.startswith(("data:", "blob:"))]
    paths = [urlparse(u).path for u in seen if urlparse(u).netloc == base.netloc]
    api = [p for p in paths if p.startswith("/api/")]
    check("/slides/" in "".join(paths), f"{label}: the 303 went to the Slides app", paths[:6])
    check(not others, f"{label}: no request to another site", others)
    ok_api = {f"/api/public/{token}", f"/api/public/{token}/meta", f"/api/public/{token}/content"}
    check(all(p in ok_api for p in api), f"{label}: the only /api/ addresses are the link's own meta and content", api)
    check(not [p for p in api if BAD.match(p)], f"{label}: no sign-in, files, live, grammar or settings call", api)
    check(sum(p.endswith("/content") for p in api) == 1, f"{label}: the file is fetched once", api)
    check(sum(p.endswith("/meta") for p in api) >= 1, f"{label}: meta was asked", api)
    page.close()

with session(verify_theme=False) as s:
    own = s.owner_ctx()
    r = own.request.post(s.base + "/api/templates/plain-deck")
    if not check(r.ok, "setup: a deck from the plain-deck template", r.status): sys.exit(3)
    fid = r.json()["id"]
    r = own.request.post(s.base + f"/api/files/{fid}/sharing", data=json.dumps({"public": {"on": True, "no_download": True}}), headers={"Content-Type": "application/json"})
    pub = (r.json() or {}).get("public") or {}
    token = pub.get("token") or ""
    if not check(bool(token), "setup: public link token", r.text()[:200]): sys.exit(3)
    anon = s.browser.new_context(viewport={"width": 1300, "height": 900})
    run_page(s, anon, token, "signed-out")
    run_page(s, s.ctx, token, "signed-in")
sys.exit(1 if FAILS else 0)
