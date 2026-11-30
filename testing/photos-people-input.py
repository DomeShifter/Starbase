#!/usr/bin/env python3
# Last updated: 2026-11-30T14:52:31Z
"""Real-input check of card 127 step 11 (People: off page wording, person page title row).
  photos-people-input.py http://<host>:<port> --browser chromium|firefox --phase off|person
      [--user OWNER] [--guest NAME --guest-password PW] [--seed-db CONTAINER]
off:    as the OWNER with face recognition off: the shared empty page shows "Face recognition is off" and a
        "Turn on face recognition" button (target empty:people-off:main); clicking it opens Settings > Photos.
        As --guest (not the owner): the line reads "Ask the server owner to turn on face recognition." and
        there is NO button. Faces are switched off first through the API (owner) and back on at the end.
person: needs a person with faces. With --seed-db CONTAINER (run on the build box, where docker and the test
        data live) it stops the test server, writes one person "Pp Eleven" with 3 faces on 3 of the owner's
        pictures straight into the Photos index (faces setting on), and starts it again. Seed pictures first:
        testing/seed.py --set shapes. Then: open the person; the title row has people:face, people:title,
        people:count on the left, people:slideshow and people:more on the right; the menu has exactly
        Merge with… / Hide / Not this person (people:menu-*); "Not this person" turns on picking (hook
        people.picking) and a face click selects it (people.selected) instead of opening it; Cancel ends
        it; Slideshow opens the viewer.
Checks print PASS/FAIL; a check with nothing to compare FAILs. Shots in ./shots."""
import json, os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools")); sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui as ui
RD = "/tmp/photos-people-pp11"
NAME = "Pp Eleven"


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], RD, pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def arg(a, k, d=None):
    return a[a.index(k) + 1] if k in a else d


def seed_db(cn, user):
    """One person with 3 faces, straight into the index of container `cn` (stopped meanwhile)."""
    import sqlite3
    db = subprocess.check_output(["bash", "-c", f"find /srv/build/testdata/{cn} -name index.sqlite -path '*cache/photos*'"], text=True).split()[0]
    subprocess.run(["docker", "stop", cn], check=True, capture_output=True)
    try:
        c = sqlite3.connect(db)
        model = (c.execute("SELECT model FROM faces_done LIMIT 1").fetchone() or c.execute("SELECT model FROM faces LIMIT 1").fetchone() or ["scrfd"])[0]
        thumbs = [r[0] for r in c.execute("SELECT COALESCE(thumb, hash) FROM photos LIMIT 3")]
        assert len(thumbs) == 3, f"need 3 indexed pictures, found {len(thumbs)} (run testing/seed.py first)"
        pid = c.execute("INSERT INTO people(name, created) VALUES(?, ?)", (NAME, int(time.time()))).lastrowid
        for t in thumbs:
            c.execute("INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb, person) VALUES(?, ?, 0.3, 0.2, 0.4, 0.4, 0.99, 120, ?, ?)",
                      (t, model, bytes(512 * 4), pid))
            c.execute("INSERT OR IGNORE INTO faces_done(thumb, model) VALUES(?, ?)", (t, model))
        c.execute("INSERT OR REPLACE INTO settings(k, v) VALUES('faces', 'on')")
        c.commit(); c.close()
    finally:
        subprocess.run(["docker", "start", cn], check=True, capture_output=True)
    time.sleep(8)


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = arg(a, "--browser", "chromium"); phase = arg(a, "--phase", "off")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    if phase == "person" and "--seed-db" in a:
        seed_db(arg(a, "--seed-db"), arg(a, "--user", "ada"))

    def session(user, pw=None):
        S = ui.Session(br, base=base); S.sign_in(user, password=pw)
        S.open("drive", path="/?test"); S.hook("home:photos", on=True); time.sleep(2)
        S.hook("home:photos:tab", tab="people"); time.sleep(3)
        return S

    def centre(r):
        if isinstance(r, dict):
            return r["x"] + r["w"] / 2, r["y"] + r["h"] / 2
        if len(r) == 4 and r[2] > r[0] and r[3] > r[1] and r[2] > 50:  # [x0, y0, x1, y1]
            return (r[0] + r[2]) / 2, (r[1] + r[3]) / 2
        return r[0] + r[2] / 2, r[1] + r[3] / 2

    def click(S, name):
        t = S.snapshot("targets") or {}
        if name not in t:
            return False
        S.click_xy(*centre(t[name])); return True

    post = lambda S, on: S.pg.request.post(f"{S.base}/api/photos/faces", data=json.dumps({"on": on}), headers={"Content-Type": "application/json"})
    if phase == "off":
        S = session(arg(a, "--user", "ada")); pe = lambda: S.snapshot("home.photos.people") or {}
        post(S, False); S.hook("home:photos:tab", tab="photos"); time.sleep(1); S.hook("home:photos:tab", tab="people"); time.sleep(3)
        off = pe().get("off_page") or {}; t = S.snapshot("targets") or {}; S.shot(f"{br}-1-off-owner")
        rec("owner: heading", off.get("heading") == "Face recognition is off", str(off))
        rec("owner: one 'Turn on face recognition' button", off.get("button") == "Turn on face recognition" and "empty:people-off:main" in t, str([k for k in t if k.startswith("empty:")]))
        rec("owner: button opens Settings > Photos", click(S, "empty:people-off:main") and S.wait_text("Photos", secs=15))
        S.shot(f"{br}-2-settings")
        if "--guest" in a:
            G = session(arg(a, "--guest"), arg(a, "--guest-password"))
            off = (G.snapshot("home.photos.people") or {}).get("off_page") or {}; t = G.snapshot("targets") or {}; G.shot(f"{br}-3-off-guest")
            rec("guest: owner line", off.get("line") == "Ask the server owner to turn on face recognition.", str(off))
            rec("guest: no button", off.get("heading") and off.get("button") is None and "empty:people-off:main" not in t)
            G.close()
        post(S, True)
    else:
        S = session(arg(a, "--user", "ada")); pe = lambda: S.snapshot("home.photos.people") or {}
        S.wait_for(lambda: pe().get("named") or pe().get("groups"), secs=600, every=5)
        cards = (pe().get("named") or []) + (pe().get("groups") or [])
        n = next((i for i, c in enumerate(cards) if c.get("name") == NAME), 0)
        rec("a person to open", cards, f"{len(cards)} cards")
        click(S, f"person:{n}"); time.sleep(3); t = S.snapshot("targets") or {}; S.shot(f"{br}-4-person")
        left = ["people:face", "people:title", "people:count"]; right = ["people:slideshow", "people:more"]
        rec("title row targets", all(k in t for k in left + right), str([k for k in t if k.startswith("people:")]))
        if all(k in t for k in left + right):
            xs = lambda k: centre(t[k])[0]
            rec("face, name, count left; Slideshow then ⋮ right", xs("people:face") < xs("people:title") < xs("people:count") < xs("people:slideshow") < xs("people:more"))
        click(S, "people:more"); time.sleep(1); t = S.snapshot("targets") or {}; S.shot(f"{br}-5-menu")
        menu = sorted(k for k in t if k.startswith("people:menu-"))
        rec("menu = Merge, Hide, Not this person", menu == ["people:menu-hide", "people:menu-merge", "people:menu-not"], str(menu))
        click(S, "people:menu-not"); time.sleep(1)
        rec("Not this person: picking on", pe().get("picking") is True)
        faces = pe().get("faces") or 0
        rec("person has faces", faces > 0, f"{faces} faces")
        click(S, "face:0"); time.sleep(1)
        rec("face click selects (not opens)", len(pe().get("selected") or []) == 1, str(pe().get("selected"))); S.shot(f"{br}-6-picking")
        click(S, "people:select-cancel"); time.sleep(1)
        rec("Cancel ends picking", pe().get("picking") is False and not pe().get("selected"))
        click(S, "people:slideshow"); time.sleep(2)
        rec("Slideshow opens the viewer", S.snapshot("home.photos.viewer") not in (None, {}, False), str(S.snapshot("home.photos.viewer"))[:120])
        S.shot(f"{br}-7-slideshow")
    print(f"{sum(res)}/{len(res)} PASS", flush=True)
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
