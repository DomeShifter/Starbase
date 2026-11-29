"""Real input for card #24 PR 1: per-account Drive and Photos paths, over HTTP (no UI).

    python3 -I testing/library-paths-api.py --url URL --owner NAME --owner-password PW

Creates accounts ada and bob (owner login needed), then as each one: lists paths, adds
and removes a Photos folder, and checks that ada can not add bob's folder, an overlapping
or ".." path, and that photos indexed in a folder are still there after remove + re-add.
Uses testing/seed.py's fixtures (as_is uploads, waits for the index).
"""
import argparse
import http.cookiejar
import json
import os
import sys
import time
import urllib.error
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import seed  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", required=True)
    ap.add_argument("--owner", required=True)
    ap.add_argument("--owner-password", required=True)
    # Test servers already have ada (the owner) and bob: pass their passwords.
    ap.add_argument("--ada-password", default="ada-password-1")
    ap.add_argument("--bob-password", default="bob-password-1")
    a = ap.parse_args()
    owner = seed.Client(a.url)
    owner.call("POST", "api/login", {"username": a.owner, "password": a.owner_password})
    pw = {"ada": a.ada_password, "bob": a.bob_password}
    who = {}

    def call(n, method, path, body=None):
        # seed.Client.call exits on any HTTP error; refusals are expected here, so ask directly.
        c = who[n]
        data = json.dumps(body).encode() if body is not None else None
        req = urllib.request.Request(c.base + path, data=data, method=method)
        if data is not None:
            req.add_header("Content-Type", "application/json")
        try:
            with c.op.open(req, timeout=60) as r:
                raw = r.read()
                return r.status, (json.loads(raw) if raw else {})
        except urllib.error.HTTPError as e:
            raw = e.read()
            try:
                return e.code, json.loads(raw or b"{}")
            except ValueError:
                return e.code, {"raw": raw[:200].decode(errors="replace")}

    for n in ("ada", "bob"):
        who[n] = owner
        code, r = call(n, "POST", "api/users", {"username": n, "name": n, "password": pw[n]})
        if code != 200:  # already there (test server, or a rerun)
            print("user", n, "not created:", code, r)
    for n in ("ada", "bob"):
        c = seed.Client(a.url)
        c.call("POST", "api/login", {"username": n, "password": pw[n]})
        who[n] = c

    def reset_ada():  # back to the default single root (her whole space)
        r = call("ada", "GET", "api/library-paths")[1]
        if [e["path"] for e in r["photos"]] != ["ada"]:
            for e in r["photos"]:
                call("ada", "DELETE", f"api/library-paths/photos/{e['id']}")
            call("ada", "POST", "api/library-paths/photos", {"path": "ada"})

    reset_ada()  # a crashed earlier run may have left other paths
    # A fresh folder name per run, so reruns and test servers with seeded data both work.
    F = f"Pics{int(time.time())}"
    call("bob", "POST", "api/folders?" + seed.q(name=F))
    # Seed ada's photos first, while the default root (her whole space) is still listed.
    sys.argv = ["seed", "--url", a.url, "--user", "ada", "--password", pw["ada"], "--set", "gps", "--folder", F]
    seed.main()
    code, r = call("ada", "GET", "api/library-paths")
    assert code == 200 and r["photos"][0]["path"] == "ada", r
    main_id = r["photos"][0]["id"]
    # Default is the whole space: inside it is refused until it is removed.
    assert call("ada", "POST", "api/library-paths/photos", {"path": f"ada/{F}"})[0] == 400
    assert call("ada", "DELETE", f"api/library-paths/photos/{main_id}")[0] == 200
    code, r = call("ada", "POST", "api/library-paths/photos", {"path": f"ada/{F}", "label": "Pics"})
    assert code == 200, r
    pid = [e for e in r["photos"] if e["path"] == f"ada/{F}"][0]["id"]
    for path in (f"bob/{F}", f"ada/../bob/{F}", f"ada/{F}/x", "ada"):
        code, r = call("ada", "POST", "api/library-paths/photos", {"path": path})
        assert code == 400, (path, code, r)
        print("refused as expected:", path, code, r.get("error"))
    code, r = call("bob", "GET", "api/library-paths")
    assert [e["path"] for e in r["photos"]] == ["bob"], r
    assert call("bob", "DELETE", f"api/library-paths/photos/{pid}")[0] == 404
    # Index rows survive remove + re-add.
    before = call("ada", "GET", "api/photos?" + seed.q(folder=f"ada/{F}"))[1]
    assert call("ada", "DELETE", f"api/library-paths/photos/{pid}")[0] == 200
    assert call("ada", "GET", "api/photos?" + seed.q(folder=f"ada/{F}"))[0] == 403  # hidden while removed
    # Gap check: a deep (sub=1) view of the parent while the folder is removed.
    code, r = call("ada", "GET", "api/photos?" + seed.q(folder="ada", sub=1))
    leak = [p["name"] for p in r.get("photos", [])] if code == 200 else []
    print(f"parent deep view while removed: HTTP {code}, {len(leak)} rows", leak[:3])
    assert call("ada", "POST", "api/library-paths/photos", {"path": f"ada/{F}"})[0] == 200
    after = call("ada", "GET", "api/photos?" + seed.q(folder=f"ada/{F}"))[1]
    assert [p["id"] for p in before["photos"]] == [p["id"] for p in after["photos"]], "rows changed"
    assert all(p["state"] == "ready" for p in after["photos"]), "re-added rows are ready at once"
    reset_ada()  # so the browser apps see her whole space again
    print("OK: library paths API")


if __name__ == "__main__":
    main()
