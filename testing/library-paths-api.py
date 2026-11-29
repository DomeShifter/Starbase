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
import urllib.error
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import seed  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--url", required=True)
    ap.add_argument("--owner", required=True)
    ap.add_argument("--owner-password", required=True)
    a = ap.parse_args()
    owner = seed.Client(a.url)
    owner.call("POST", "api/login", {"username": a.owner, "password": a.owner_password})
    for n in ("ada", "bob"):
        try:
            owner.call("POST", "api/users", {"username": n, "name": n, "password": n + "-password-1"})
        except Exception as e:  # already there on a rerun
            print("user", n, "exists or failed:", e)
    who = {}
    for n in ("ada", "bob"):
        c = seed.Client(a.url)
        c.call("POST", "api/login", {"username": n, "password": n + "-password-1"})
        who[n] = c

    def call(n, method, path, body=None):
        try:
            return 200, who[n].call(method, path, body)
        except urllib.error.HTTPError as e:
            return e.code, json.loads(e.read() or b"{}")

    # ada/Pics is made by seed.py further down; it must exist before it is added, so make it now.
    for n in ("ada", "bob"):
        who[n].call("POST", "api/folders?" + seed.q(name="Pics"), None)
    code, r = call("ada", "GET", "api/library-paths")
    assert code == 200 and r["photos"][0]["path"] == "ada", r
    main_id = r["photos"][0]["id"]
    # Default is the whole space: inside it is refused until it is removed.
    assert call("ada", "POST", "api/library-paths/photos", {"path": "ada/Pics"})[0] == 400
    assert call("ada", "DELETE", f"api/library-paths/photos/{main_id}")[0] == 200
    code, r = call("ada", "POST", "api/library-paths/photos", {"path": "ada/Pics", "label": "Pics"})
    assert code == 200, r
    pid = [e for e in r["photos"] if e["path"] == "ada/Pics"][0]["id"]
    for path in ("bob/Pics", "ada/../bob/Pics", "ada/Pics/x", "ada"):
        code, r = call("ada", "POST", "api/library-paths/photos", {"path": path})
        assert code == 400, (path, code, r)
    code, r = call("bob", "GET", "api/library-paths")
    assert [e["path"] for e in r["photos"]] == ["bob"], r
    assert call("bob", "DELETE", f"api/library-paths/photos/{pid}")[0] == 404
    # Index rows survive remove + re-add.
    sys.argv = ["seed", "--url", a.url, "--user", "ada", "--password", "ada-password-1", "--set", "gps", "--folder", "Pics"]
    seed.main()
    before = call("ada", "GET", "api/photos?folder=ada/Pics")[1]
    assert call("ada", "DELETE", f"api/library-paths/photos/{pid}")[0] == 200
    assert call("ada", "GET", "api/photos?folder=ada/Pics")[0] == 403  # hidden while removed
    assert call("ada", "POST", "api/library-paths/photos", {"path": "ada/Pics"})[0] == 200
    after = call("ada", "GET", "api/photos?folder=ada/Pics")[1]
    assert [p["id"] for p in before["photos"]] == [p["id"] for p in after["photos"]], "rows changed"
    assert all(p["state"] == "ready" for p in after["photos"]), "re-added rows are ready at once"
    print("OK: library paths API")


if __name__ == "__main__":
    main()
