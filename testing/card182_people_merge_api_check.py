#!/usr/bin/env python3
# Last updated: 2026-12-02T09:39:06Z
"""API check of card 182 step 1 (People merge server). Not yet run by the build helper.
Run against a test server with faces found (e.g. the NASA seed), as a FAMILY account (not the owner):
    card182_people_merge_api_check.py http://<host>:<port> --user <family> --password <pw>
Prints each step and PASS/FAIL:
1. GET /api/photos/people: needs at least 2 unnamed entries (groups or one-face entries); keeps the list.
2. GET /api/photos/people/<first>/alike: every other entry once, "sim" falling.
3. POST /api/photos/people/merge {"ids": [second], "into": first}: 200 with person, merge, pictures;
   the list has one entry fewer.
4. POST /api/photos/people/merges/<merge>/undo: 200; the list (id, name, count) is exactly as in 1.
5. The same undo again: 409.
6. Batch: POST merge {"ids": [second, third], "into": first} (needs 3 unnamed): list two fewer; undo; list as in 1."""
import http.cookiejar, json, sys, urllib.error, urllib.request


class Api:
    def __init__(self, base, user, pw):
        self.base = base.rstrip("/") + "/"
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        code, _ = self.call("POST", "api/login", {"username": user, "password": pw})
        assert code == 200, f"login {code}"

    def call(self, m, path, body=None):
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
            return code, json.loads(b or b"null")
        except ValueError:
            return code, b.decode(errors="replace")


def entries(api):
    code, v = api.call("GET", "api/photos/people")
    assert code == 200, f"list {code} {v}"
    return [(c["id"], c["name"], c["count"]) for k in ("people", "groups") for c in v[k]]


def main():
    args = sys.argv[1:]
    base = args[0]
    user = args[args.index("--user") + 1]
    pw = args[args.index("--password") + 1]
    api = Api(base, user, pw)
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
    print("ALL PASS" if not fails else f"{len(fails)} FAILED")
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
