#!/usr/bin/env python3
# Last updated: 2026-12-01T22:30:00Z
"""API check of card 170 step 2 (server nesting rules, Photos mode, lists version 2). Not yet run by the build helper.
Run against a test server (no browser needed):
    card170_folders_api_check.py http://<host>:<port> [--user ada --password adapassword]   (the test server's owner account)
Prints every response and PASS/FAIL per check:
1. GET /api/library-paths has photos_mode and photos_only; Drive lists no My files entry.
2. Adding a folder inside My files to Drive or Photos: 400 "This is already in Folders, inside My files." (inside "me").
3. Photos "only these folders": mode only, add Pics/Holiday, then Pics -> 409 would_remove [Holiday];
   again with remove_inside -> 200, removed [Holiday at 0]; Pics/Holiday again -> 400 "inside Pics".
4. Undo: DELETE the new one, POST Holiday back with its id and at -> same id in the list.
5. '..' path -> 400; another account's folder -> 400; photos-mode all -> 200."""
import http.cookiejar, json, sys, time, urllib.error, urllib.parse, urllib.request


class Api:
    def __init__(self, base, user, pw):
        self.base = base.rstrip("/") + "/"
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.call("POST", "api/login", {"username": user, "password": pw})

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
        v = json.loads(b) if b else {}
        print(f"  {m} /{path} {json.dumps(body) if body else ''} -> {code} {json.dumps(v)[:400]}", flush=True)
        return code, v


def main():
    a = sys.argv[1:]
    base = a[0]
    user = a[a.index("--user") + 1] if "--user" in a else "ada"
    pw = a[a.index("--password") + 1] if "--password" in a else "adapassword"
    res = []

    def rec(name, ok):
        res.append(ok)
        print(("PASS " if ok else "FAIL ") + name, flush=True)

    api = Api(base, user, pw)
    top = f"c170-{int(time.time())}"
    for parent, name in [(user, top), (f"{user}/{top}", "Pics"), (f"{user}/{top}/Pics", "Holiday")]:
        api.call("POST", "api/folders?" + urllib.parse.urlencode({"path": parent, "name": name}))
    pics, holiday = f"{user}/{top}/Pics", f"{user}/{top}/Pics/Holiday"

    code, v = api.call("GET", "api/library-paths")
    rec("1 GET has photos_mode + photos_only, no My files in Drive",
        code == 200 and v.get("photos_mode") in ("all", "only") and "photos_only" in v and all(e["path"] != user for e in v["drive"]))
    for kind in ("drive", "photos"):
        code, v = api.call("POST", f"api/library-paths/{kind}", {"path": pics})
        rec(f"2 {kind}: inside My files refused", code == 400 and v.get("error") == "This is already in Folders, inside My files." and v.get("inside") == "me")
    code, v = api.call("POST", "api/library-paths/photos-mode", {"mode": "only"})
    rec("3a photos-mode only", code == 200 and v.get("photos_mode") == "only")
    code, v = api.call("POST", "api/library-paths/photos-only", {"path": holiday})
    hid = (v.get("entry") or {}).get("id")
    rec("3b add Holiday", code == 200 and bool(hid))
    code, v = api.call("POST", "api/library-paths/photos-only", {"path": pics})
    rec("3c containing add -> 409 would_remove Holiday", code == 409 and [e["id"] for e in v.get("would_remove", [])] == [hid])
    code, v = api.call("POST", "api/library-paths/photos-only", {"path": pics, "remove_inside": True})
    removed = v.get("removed", [])
    pid = (v.get("entry") or {}).get("id")
    rec("3d confirmed: Holiday removed", code == 200 and [e["id"] for e in removed] == [hid])
    code, v = api.call("POST", "api/library-paths/photos-only", {"path": holiday})
    rec("3e Holiday now inside Pics", code == 400 and v.get("error") == "This is already in Folders, inside Pics." and v.get("inside") == pid)
    api.call("DELETE", f"api/library-paths/photos-only/{pid}")
    for e in removed:
        code, v = api.call("POST", "api/library-paths/photos-only", {"path": e["path"], "label": e["label"], "id": e["id"], "at": e["at"]})
    rec("4 Undo restores Holiday with its id", any(e["id"] == hid for e in v.get("photos_only", [])))
    code, v = api.call("POST", "api/library-paths/drive", {"path": f"{user}/../someone"})
    rec("5a '..' refused", code == 400)
    code, v = api.call("POST", "api/library-paths/drive", {"path": "someone-else/Folder"})
    rec("5b another account's folder refused", code == 400)
    api.call("DELETE", f"api/library-paths/photos-only/{hid}")
    code, v = api.call("POST", "api/library-paths/photos-mode", {"mode": "all"})
    rec("5c photos-mode all", code == 200 and v.get("photos_mode") == "all")
    print(f"{sum(res)}/{len(res)} PASS")
    sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main()
