#!/usr/bin/env python3
"""Real-input check: Drive's "Sharing" view (what I am sharing right now), two users.

Run from a workstation:
    python3 testing/drive-sharing-view-input.py <base-url> [chromium|firefox ...]
(ships itself + ~/.claude/tools/starbase_ui.py to the build box and runs there under Xvfb).

Set-up (through the API, as ada; it is not what is tested): three new files with a name unique to
this run; ada shares one with bob (can edit), turns the sign-in link on for the second (can view),
and gives the third a public link. A fourth file stays private.

Steps, all real clicks, per browser:
 1. ada, Drive: click "Sharing" in the left list (target drive:sharing) -> home.view == "sharing".
 2. The rows (home.sharing.rows) hold this run's three shared files, each with the right "with" line,
    and NOT the private file. Counted against this run's names, never an absolute number.
 3. Click "Manage" on the bob row (target sharing:manage:<id>) -> the Share dialog opens
    (target share:dialog); Escape closes it; the row is unchanged.
 4. Click "Stop sharing" (sharing:stop:<id>) -> the "Stop sharing?" dialog (home.sharing.confirm_stop == id).
    Cancel (sharing:confirm:cancel): row still there and the file's `sharing` still set (API). Again, then the
    red button (sharing:confirm:ok): row gone, file still in My files, its `sharing` gone.
 5. bob: "Shared with me" no longer has the file; bob's "Sharing" view has none of ada's rows
    (bob must only ever see his own shares), and the API list gives bob no `sharing` on ada's files.
 Also a folder (one file inside) shared with bob (can view): its row, Manage, Stop sharing, and bob
 seeing the file inside before the stop and not after.
 6. ada again: stop the other two (link, public link) the same way -> none of this run's rows left.
"""
import json, os, sys, time

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui
from starbase_ui import Session


def api(s, method, path, body=None, raw=None):
    data = raw if raw is not None else (json.dumps(body) if body is not None else None)
    r = s.ctx.request.fetch(s.base + "/" + path, method=method, data=data, headers={"content-type": "application/octet-stream" if raw is not None else "application/json"})
    assert r.status < 400, f"{method} {path}: {r.status} {r.text()[:200]}"
    try: return r.json()
    except Exception: return None


def files(s):
    return api(s, "GET", "api/files")["files"]


def rows(s, tag):
    """This run's rows of the Sharing view, by name."""
    return {r["name"]: r for r in (s.snapshot("home.sharing.rows") or []) if tag in r["name"]}


def open_sharing(s):
    s.click_text("drive:sharing", settle=1.5)
    assert s.wait_for(lambda: s.snapshot("home.view") == "sharing", secs=20), f"Sharing did not open: view={s.snapshot('home.view')}"


def stop(s, fid, name, tag, file_id=None):
    """Stop sharing via the dialog: Cancel keeps the share, the red button removes it."""
    s.click_text(f"sharing:stop:{fid}", settle=1)
    asked = s.wait_for(lambda: s.snapshot("home.sharing.confirm_stop") == fid, secs=10)
    s.click_text("sharing:confirm:cancel", settle=1)
    cancelled = s.wait_for(lambda: not s.snapshot("home.sharing.confirm_stop"), secs=10) and name in rows(s, tag)
    still = [x for x in files(s) if x["id"] == (file_id or fid)]
    cancelled = cancelled and (file_id is not None or (len(still) == 1 and bool(still[0].get("sharing"))))  # Cancel left a file share in place (a folder share sits on the folder, not the file inside)
    s.click_text(f"sharing:stop:{fid}", settle=1)
    s.wait_for(lambda: s.snapshot("home.sharing.confirm_stop") == fid, secs=10)
    s.shot("dialog-" + name.split("-")[-1].split(".")[0])
    s.click_text("sharing:confirm:ok", settle=1.5)
    gone = s.wait_for(lambda: name not in rows(s, tag) and not s.snapshot("home.loading"), secs=20)
    f = [x for x in files(s) if x["id"] == (file_id or fid)]  # a folder row: the file inside it must still be there
    kept = len(f) == 1 and not f[0].get("sharing")
    print(f"  stop {name}: dialog={bool(asked)} Cancel kept it={bool(cancelled)} red button gone={bool(gone)} file kept, unshared={kept}")
    return bool(asked) and bool(cancelled) and bool(gone) and kept


def run(browser, base):
    tag = f"shv{int(time.time())}{browser[:2]}"
    names = {k: f"{tag}-{k}.txt" for k in ("bob", "link", "public", "private")}
    ok = True
    with Session(browser, base=base, outdir=f"shots/{browser}-setup") as s:
        s.sign_in("ada")
        for n in names.values():
            api(s, "POST", f"api/files?name={n}&folder=ada&as_is=1", raw="hello " + n)
        mine = {f["name"]: f["id"] for f in files(s) if tag in f["name"]}
        assert len(mine) == 4, f"set-up: {len(mine)} of 4 files made: {mine}"
        ids = {k: mine[n] for k, n in names.items()}
        # A folder shared with bob (can view), with one file inside it.
        dname, inside = f"{tag}-dir", f"{tag}-inside.txt"
        dpath = f"ada/{dname}"
        api(s, "POST", f"api/folders?path=ada&name={dname}")
        api(s, "POST", f"api/files?name={inside}&folder={dpath}&as_is=1", raw="hello inside")
        inside_id = [f["id"] for f in files(s) if f["name"] == inside][0]
        api(s, "POST", f"api/folders/sharing?path={dpath.replace('/', '%2F')}", {"people": {"bob": "view"}})
        api(s, "POST", f"api/files/{ids['bob']}/sharing", {"people": {"bob": "edit"}})
        api(s, "POST", f"api/files/{ids['link']}/sharing", {"link": "view"})
        api(s, "POST", f"api/files/{ids['public']}/sharing", {"public": {"on": True}})


    # bob can open both before anything is stopped (so "loses access" below means something).
    # (Its own session after ada's: two browser sessions cannot be open at once.)
    with Session(browser, base=base, outdir=f"shots/{browser}-bob0") as b:
        b.sign_in("bob")
        before = sorted(f["name"] for f in files(b) if tag in f["name"])
    has = names["bob"] in before and inside in before
    print(f"{browser}: bob before: sees {before} -> shared file and the file in the shared folder both there={has}")
    ok &= has

    with Session(browser, base=base, outdir=f"shots/{browser}-ada") as s:
        s.sign_in("ada").open("drive")
        # 1. The left list entry.
        open_sharing(s)
        # 2. The rows.
        got = s.wait_for(lambda: len(rows(s, tag)) == 4 and rows(s, tag), secs=20) or rows(s, tag)
        want = {names["bob"]: "Bob (can edit)", names["link"]: "Anyone signed in with the link can view", names["public"]: "Public link (no sign-in needed)"}
        for n, w in want.items():
            r = got.get(n)
            # bob's display name is whatever the test server calls him: check the role words and that a person is named.
            good = bool(r) and (r["with"] == w or (n == names["bob"] and r["with"].endswith("(can edit)") and r["people"] == [{"username": "bob", "role": "edit"}]))
            print(f"{browser}: row {n}: {r and r['with']!r} -> {good}")
            ok &= good
        d = next((r for r in got.values() if r["kind"] == "folder"), None)
        dgood = bool(d) and d["key"] == dpath and d["with"].endswith("(can view)") and d["people"] == [{"username": "bob", "role": "view"}]
        print(f"{browser}: folder row: {d and (d['name'], d['key'], d['with'])!r} -> {dgood}")
        private_hidden = names["private"] not in got and inside not in got
        print(f"{browser}: rows of this run {len(got)}/4, private file and the file inside the folder not listed={private_hidden}")
        ok &= len(got) == 4 and private_hidden and dgood
        s.shot("1-sharing-view")
        # 3. Manage opens the Share dialog.
        s.click_text(f"sharing:manage:{ids['bob']}", settle=1.5)
        dialog = s.wait_for(lambda: (s.snapshot().get("targets") or {}).get("share:dialog"), secs=15)
        s.shot("2-manage-dialog")
        s.key("Escape", settle=1)
        closed = s.wait_for(lambda: not (s.snapshot().get("targets") or {}).get("share:dialog"), secs=10)
        print(f"{browser}: Manage -> Share dialog open={bool(dialog)}, Escape closed it={bool(closed)}, rows still {len(rows(s, tag))}/4")
        ok &= bool(dialog) and bool(closed) and len(rows(s, tag)) == 4
        if d:  # Manage on the folder row too
            s.click_text(f"sharing:manage:{dpath}", settle=1.5)
            dialog = s.wait_for(lambda: (s.snapshot().get("targets") or {}).get("share:dialog"), secs=15)
            s.shot("2b-manage-folder-dialog")
            s.key("Escape", settle=1)
            closed = s.wait_for(lambda: not (s.snapshot().get("targets") or {}).get("share:dialog"), secs=10)
            print(f"{browser}: Manage (folder) -> Share dialog open={bool(dialog)}, Escape closed it={bool(closed)}")
            ok &= bool(dialog) and bool(closed)
        # 4. Stop sharing with bob.
        ok &= stop(s, ids["bob"], names["bob"], tag)
        if d:
            ok &= stop(s, dpath, d["name"], tag, file_id=inside_id)
        s.shot("3-after-stop")

    # 5. bob sees nothing of ada's.
    with Session(browser, base=base, outdir=f"shots/{browser}-bob") as b:
        b.sign_in("bob")
        listed = [f for f in files(b) if tag in f["name"]]
        leaked = [f["name"] for f in files(b) if f.get("owner") != "bob" and f.get("sharing")]
        b.open("drive")
        open_sharing(b)
        theirs = rows(b, tag)
        total = len(b.snapshot("home.sharing.rows") or [])
        b.shot("4-bob-sharing")
        print(f"{browser}: bob: ada's files listed for him={len(listed)} (want 0), others' shares in his list={leaked} (want []), "
              f"ada's rows in his Sharing view={len(theirs)} (want 0; his own rows: {total})")
        ok &= not listed and not leaked and not theirs

    # 6. ada stops the two link shares.
    with Session(browser, base=base, outdir=f"shots/{browser}-ada2") as s:
        s.sign_in("ada").open("drive")
        open_sharing(s)
        assert s.wait_for(lambda: len(rows(s, tag)) == 2, secs=20), f"expected 2 rows left, got {list(rows(s, tag))}"
        for k in ("link", "public"):
            ok &= stop(s, ids[k], names[k], tag)
        left = rows(s, tag)
        print(f"{browser}: this run's rows left={len(left)} (want 0)")
        ok &= not left
        for fid in list(ids.values()) + [inside_id]:  # tidy up: this run's files to the bin
            api(s, "DELETE", f"api/files/{fid}")
        api(s, "DELETE", f"api/folders?path={dpath.replace('/', '%2F')}")
    return ok


if __name__ == "__main__":
    a = sys.argv[1:]
    if "--remote" not in a:
        sys.exit(starbase_ui.ship_and_run(__file__, a, rd="/tmp/drive-sharing-view", pyname="t.py",
                                          shots_to=os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/shv"))))
    a.remove("--remote")
    base, browsers = a[0], a[1:] or ["chromium", "firefox"]
    ok = True
    for br in browsers:
        try:
            r = run(br, base)
        except Exception as e:
            print(f"{br}: ERROR {e}"); r = False
        print(f"{br}: {'PASS' if r else 'FAIL'}"); ok &= r
    sys.exit(0 if ok else 1)
