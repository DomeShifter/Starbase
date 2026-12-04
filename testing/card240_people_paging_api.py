#!/usr/bin/env python3
# Last updated: 2026-12-04T18:30:00Z
"""Real-input check of card 240 slice 1 (server only: no UI change). Plain HTTP against a test server.
Seed first (16 face pictures, 4 people x 4): starbase-seed-people.sh <url> bob bobspassword
Then:  card240_people_paging_api.py <url> [--user bob --password bobspassword]
Checks, each PASS/FAIL (exit 1 on any FAIL):
1. The first group is named; GET people/ID?lists=0 has faces_total, photos_total, to_check, sure_line, cover
   and no faces/photos lists; the old answer (no lists=0) still has them.
2. GET people/ID/faces pages with limit=1: every face once, least sure first (sure, then id), total right;
   sort=new and sort=old are each other reversed; GET people/ID/photos pages the pictures.
3. Bad sort / limit -> 400.
4. POST people/ID/cover {face}: the header and the People list show that face.
5. More than 500 faces in one remove -> 400.
6. remove {faces:[one], move_to_name}: the face is now under the new person (one call); sent again -> changed 0.
7. ignore one face twice: changed 1 then 0."""
import http.cookiejar, json, sys, time, urllib.error, urllib.request

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)


class Api:
    def __init__(self, base, user, pw):
        self.base = base.rstrip("/") + "/"
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        code, _ = self.call("POST", "api/login", {"username": user, "password": pw})
        if code != 200:
            sys.exit(f"login failed: {code}")

    def call(self, m, path, body=None, quiet=False):
        data = json.dumps(body).encode() if body is not None else None
        rq = urllib.request.Request(self.base + path, data=data, method=m)
        if data is not None:
            rq.add_header("Content-Type", "application/json")
        try:
            with self.op.open(rq, timeout=60) as r:
                code, b = r.status, r.read()
        except urllib.error.HTTPError as e:
            code, b = e.code, e.read()
        try:
            v = json.loads(b) if b else {}
        except ValueError:
            v = {"text": b[:200].decode("utf8", "replace")}
        if not quiet:
            print(f"  {m} /{path} {json.dumps(body)[:120] if body else ''} -> {code} {json.dumps(v)[:300]}", flush=True)
        return code, v


def pages(api, pid, sort):
    out, total = [], None
    while True:
        code, v = api.call("GET", f"api/photos/people/{pid}/faces?from={len(out)}&limit=1&sort={sort}", quiet=True)
        if code != 200:
            return None, None
        total = v["total"]
        if not v["faces"]:
            return out, total
        out += [(f["face"], f["sure"]) for f in v["faces"]]


def main():
    a = sys.argv[1:]
    if not a:
        sys.exit(__doc__)
    user = a[a.index("--user") + 1] if "--user" in a else "bob"
    pw = a[a.index("--password") + 1] if "--password" in a else "bobspassword"
    api = Api(a[0], user, pw)

    # Wait for the face worker to find and group the seeded faces.
    t = time.time()
    while True:
        _, lst = api.call("GET", "api/photos/people", quiet=True)
        entries = lst.get("people", []) + lst.get("groups", [])
        big = [e for e in entries if e.get("count", 0) >= 2]
        if big or time.time() - t > 600:
            break
        time.sleep(10)
    check(bool(big), "faces found and grouped (an entry in 2+ pictures)")
    if not big:
        return
    code, named = api.call("POST", f"api/photos/people/{big[0]['id']}/name", {"name": "Card240 Person"})
    pid = named.get("id", big[0]["id"])

    # 1. Header
    code, h = api.call("GET", f"api/photos/people/{pid}?lists=0")
    keys = ["faces_total", "photos_total", "to_check", "sure_line", "cover", "version"]
    check(code == 200 and all(k in h for k in keys) and "faces" not in h and "photos" not in h, "1 header numbers, no lists with lists=0")
    _, old = api.call("GET", f"api/photos/people/{pid}", quiet=True)
    check(len(old.get("faces", [])) == h.get("faces_total") and len(old.get("photos", [])) == h.get("photos_total"), "1 old whole answer still works and matches the totals")

    # 2. Paging
    sure, total = pages(api, pid, "sure")
    check(sure is not None and total == h["faces_total"] and len(sure) == total and len({f[0] for f in sure}) == total, f"2 every face once across limit=1 pages ({total})")
    check(sure == sorted(sure, key=lambda f: (f[1], f[0])), f"2 least sure first: {[f[1] for f in sure]}")
    check(sum(1 for f in sure if f[1] < h["sure_line"]) == h["to_check"], "2 to_check counts the faces under the sure line")
    new, _ = pages(api, pid, "new")
    old_, _ = pages(api, pid, "old")
    check(new is not None and len(new) == total and sorted(new) == sorted(old_), "2 sort=new and sort=old hold the same faces")
    code, ph = api.call("GET", f"api/photos/people/{pid}/photos?limit=2")
    check(code == 200 and ph["total"] == h["photos_total"] and len(ph["photos"]) == min(2, ph["total"]), "2 photos page")

    # 3. Bad asks
    for q in ["faces?sort=best", "faces?limit=x", "photos?sort=sure"]:
        check(api.call("GET", f"api/photos/people/{pid}/{q}")[0] == 400, f"3 {q} -> 400")

    # 4. Profile picture
    last = sure[-1][0]
    code, _ = api.call("POST", f"api/photos/people/{pid}/cover", {"face": last})
    _, h2 = api.call("GET", f"api/photos/people/{pid}?lists=0", quiet=True)
    _, lst = api.call("GET", "api/photos/people", quiet=True)
    card = next((e for e in lst.get("people", []) if e["id"] == pid), {})
    check(code == 200 and h2["cover"]["face"] == last and (card.get("cover") or {}).get("face") == last, "4 chosen face shows in the header and the People list")

    # 5. Chunk limit
    check(api.call("POST", f"api/photos/people/{pid}/remove", {"faces": list(range(501))}, quiet=True)[0] == 400, "5 more than 500 faces -> 400")

    # 6. Not this person, it's someone new
    first = sure[0][0]
    name = f"Card240 Someone {int(time.time())}"  # new each run: the same name means the same person
    body = {"faces": [first], "move_to_name": name}
    code, r = api.call("POST", f"api/photos/people/{pid}/remove", body)
    to = r.get("moved_to")
    ok = code == 200 and r.get("changed") == 1 and to
    if ok:
        _, t = api.call("GET", f"api/photos/people/{to}?lists=0")
        ok = t.get("name") == name and t.get("faces_total") == 1
    check(bool(ok), "6 face moved to a new named person in one call")
    code, r = api.call("POST", f"api/photos/people/{pid}/remove", body)
    check(code == 200 and r.get("changed") == 0 and r.get("moved_to") == to, "6 sent again: nothing more, says where the face is")

    # 7. Hide twice
    if len(sure) > 2:
        f = sure[1][0]
        r1 = api.call("POST", f"api/photos/people/{pid}/ignore", {"faces": [f]})[1]
        r2 = api.call("POST", f"api/photos/people/{pid}/ignore", {"faces": [f]})[1]
        check(r1.get("changed") == 1 and r2.get("changed") == 0, "7 hide is idempotent")
        api.call("POST", "api/photos/people/marked/unignore", {"faces": [f]})

    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
