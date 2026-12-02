#!/usr/bin/env python3
# Last updated: 2026-12-02T09:49:30Z
"""API check of card 182 step 1 (People merge server).
Run against a test server with faces found (e.g. the NASA seed), as a FAMILY account (not the owner):
    card182_people_merge_api_check.py http://<host>:<port> --user <family> --password <pw>
Prints each step and PASS/FAIL:
1. GET /api/photos/people: needs at least 2 unnamed entries (groups or one-face entries); keeps the list.
2. GET /api/photos/people/<first>/alike: every other entry once, "sim" falling.
3. POST /api/photos/people/merge {"ids": [second], "into": first}: 200 with person, merge, pictures;
   the list has one entry fewer.
4. POST /api/photos/people/merges/<merge>/undo: 200; the list (id, name, count) is exactly as in 1.
5. The same undo again: 409.
6. Batch: POST merge {"ids": [second, third], "into": first} (needs 3 unnamed): list two fewer; undo; list as in 1.
7. Alike order: one face is taken out of a group (a one-face entry of the same person); that group's
   alike list must put it first, above every group of another person (person = picture file prefix).
Seeding (optional): --pics DIR --owner ada --owner-password PW uploads DIR/*.jpg (name = person + digit,
e.g. aldrin0.jpg) to the user's folder, views it as photos, has the owner fetch models + turn faces on,
and waits for the faces to be found."""
import glob, http.cookiejar, json, os, re, sys, time, urllib.error, urllib.parse, urllib.request


class Api:
    def __init__(self, base, user, pw):
        self.base = base.rstrip("/") + "/"
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        code, _ = self.call("POST", "api/login", {"username": user, "password": pw})
        assert code == 200, f"login {code}"

    def call(self, m, path, body=None, raw=None):
        data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
        rq = urllib.request.Request(self.base + path, data=data, method=m)
        if raw is None and data is not None:
            rq.add_header("Content-Type", "application/json")
        try:
            with self.op.open(rq, timeout=60) as r:
                code, b = r.status, r.read()
        except urllib.error.HTTPError as e:
            code, b = e.code, e.read()
        try:
            return code, json.loads(b or b"null")
        except ValueError:
            return code, b.decode(errors="replace")


def entries(api):
    code, v = api.call("GET", "api/photos/people")
    assert code == 200, f"list {code} {v}"
    return [(c["id"], c["name"], c["count"]) for k in ("people", "groups") for c in v[k]]


def seed(base, user, api, pics, owner, opw):
    files = sorted(glob.glob(os.path.join(pics, "*.jpg")))
    assert len(files) >= 6, f"seed: only {len(files)} jpg files in {pics}"
    q = urllib.parse.quote
    code, f = api.call("POST", f"api/folders?path={q(user)}&name=People182%20{int(time.time())}")
    assert code in (200, 201), f"seed folder {code} {f}"
    folder = f["path"]
    for x in files:
        code, _ = api.call("POST", f"api/files?name={q(os.path.basename(x))}&as_is=1&folder={q(folder)}", raw=open(x, "rb").read())
        assert code in (200, 201), f"upload {x}: {code}"
    code, _ = api.call("POST", f"api/photos/enable?folder={q(folder)}", raw=b"")
    assert code == 200, f"enable {code}"
    own = Api(base, owner, opw)
    st = lambda: own.call("GET", "api/photos/faces")[1]
    if st().get("missing"):
        own.call("POST", "api/photos/faces/models", {})
        t0 = time.time()
        while st().get("missing"):
            assert time.time() - t0 < 900, "seed: models never arrived"
            time.sleep(5)
    code, _ = own.call("POST", "api/photos/faces", {"on": True})
    assert code == 200, f"faces on {code}"
    t0 = time.time()
    while True:
        v = api.call("GET", "api/photos/people")[1]
        p = v.get("progress") or {}
        if p.get("all") and p.get("done") == p.get("all") and (v.get("groups") or v.get("people")):
            print(f"seed: {len(files)} pictures, progress {p}")
            return
        assert time.time() - t0 < 900, f"seed: faces not found in time {p}"
        time.sleep(5)


def person_of(api, ident):
    code, v = api.call("GET", f"api/photos/people/{ident}")
    assert code == 200, f"detail {ident} {code}"
    names = [re.sub(r"\d*\..*$", "", os.path.basename(p.get("name") or p.get("path") or "")) for p in v.get("photos", [])]
    assert names and all(names), f"detail {ident}: no picture names {v.get('photos')}"
    return max(set(names), key=names.count), v


def main():
    args = sys.argv[1:]
    base = args[0]
    user = args[args.index("--user") + 1]
    pw = args[args.index("--password") + 1]
    api = Api(base, user, pw)
    if "--pics" in args:
        seed(base, user, api, args[args.index("--pics") + 1], args[args.index("--owner") + 1], args[args.index("--owner-password") + 1])
    fails = []

    def check(ok, what):
        print(("PASS " if ok else "FAIL ") + what)
        if not ok:
            fails.append(what)

    before = entries(api)
    unnamed = [e for e in before if e[1] == ""]
    print(f"1. {len(before)} entries, {len(unnamed)} unnamed")
    check(len(unnamed) >= 2, "at least 2 unnamed entries to merge")
    if len(unnamed) < 2:
        sys.exit(1)
    a, b = unnamed[0][0], unnamed[1][0]
    code, al = api.call("GET", f"api/photos/people/{a}/alike")
    sims = [x["sim"] for x in al] if code == 200 else []
    check(code == 200 and len(al) == len(before) - 1 and a not in [x["id"] for x in al], f"2. alike of {a}: {len(al) if code == 200 else code} entries")
    check(all(x >= y for x, y in zip(sims, sims[1:])), "2. alike most alike first")
    code, r = api.call("POST", "api/photos/people/merge", {"ids": [b], "into": a})
    print(f"3. merge {b} into {a}: {code} {r}")
    check(code == 200 and isinstance(r, dict) and r.get("merge"), "3. merge answered with a record")
    after = entries(api)
    check(len(after) == len(before) - 1, f"3. list {len(before)} -> {len(after)}")
    code, u = api.call("POST", f"api/photos/people/merges/{r['merge']}/undo")
    print(f"4. undo: {code} {u}")
    back = entries(api)
    check(code == 200 and sorted(back) == sorted(before), "4. list exactly as before")
    code, u = api.call("POST", f"api/photos/people/merges/{r['merge']}/undo")
    check(code == 409, f"5. second undo refused ({code})")
    if len(unnamed) >= 3:
        c = unnamed[2][0]
        code, r = api.call("POST", "api/photos/people/merge", {"ids": [b, c], "into": a})
        print(f"6. batch merge {b},{c} into {a}: {code}")
        check(code == 200 and isinstance(r, dict) and r.get("merge"), "6. batch merge answered with a record")
        after = entries(api)
        check(len(after) == len(before) - 2, f"6. list {len(before)} -> {len(after)}")
        code, _ = api.call("POST", f"api/photos/people/merges/{r['merge']}/undo") if code == 200 else (0, None)
        check(code == 200 and sorted(entries(api)) == sorted(before), "6. batch undo: list exactly as before")
    else:
        check(False, "6. batch merge needs 3 unnamed entries")
    # 7. alike order: take one face out of a group with >= 2 faces -> same-person one-face entry
    groups = [e for e in entries(api) if e[1] == "" and e[2] >= 2 and not str(e[0]).startswith("f")]
    check(bool(groups), "7. a group with 2+ pictures to split a face from")
    if groups:
        g = groups[0][0]
        who, det = person_of(api, g)
        face = det["faces"][-1]["face"]
        code, r = api.call("POST", f"api/photos/people/{g}/remove", {"face": face})
        print(f"7. took face {face} ({who}) out of {g}: {code}")
        lone = f"f{face}"
        ids = [e[0] for e in entries(api)]
        check(code == 200 and lone in ids, f"7. one-face entry {lone} listed")
        code, al = api.call("GET", f"api/photos/people/{g}/alike")
        order = [x["id"] for x in al] if code == 200 else []
        others = [x for x in order if x != lone and person_of(api, x)[0] != who]
        print(f"7. alike of {g} ({who}): {[(x['id'], round(x['sim'], 3)) for x in al][:6]}")
        check(code == 200 and lone in order and bool(others), "7. alike has the lone face and other people")
        if lone in order and others:
            check(order.index(lone) < min(order.index(o) for o in others), f"7. same person ({lone}) above every other person")
    print("ALL PASS" if not fails else f"{len(fails)} FAILED")
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
