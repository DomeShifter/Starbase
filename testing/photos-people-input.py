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
        Rename and Hide (people:menu-*); Select on the Faces tab turns on picking (hook
        people.picking) and a face click selects it (people.selected) instead of opening it; Cancel ends
        it; Hide and Undo of a face change the server and put it back; Slideshow opens the viewer.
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
        model, detect = "auraface", 99  # the default embedder; detect high so the worker doesn't re-look at them
        thumbs = [r[0] for r in c.execute("SELECT hash FROM photos WHERE hash IS NOT NULL LIMIT 3")]
        assert len(thumbs) == 3, f"need 3 indexed pictures, found {len(thumbs)} (run testing/seed.py first)"
        pid = c.execute("INSERT INTO people(name, created) VALUES(?, ?)", (NAME, int(time.time()))).lastrowid
        for t in thumbs * 20:  # 60 faces: the person page is taller than the window, so the wheel has something to scroll
            c.execute("INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb, person, hash) VALUES(?, ?, 0.3, 0.2, 0.4, 0.4, 0.99, 120, ?, ?, ?)",
                      (t, model, bytes(512 * 4), pid, t))
            c.execute("INSERT OR IGNORE INTO faces_done(thumb, model, detect) VALUES(?, ?, ?)", (t, model, detect))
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

    def centre(r):  # a target is its centre [x, y] in CSS pixels
        return r[0], r[1]

    def click(S, name):
        t = S.snapshot("targets") or {}
        if name not in t:
            return False
        S.click_xy(*centre(t[name])); return True

    post = lambda S, on: S.pg.request.post(f"{S.base}/api/photos/faces", data=json.dumps({"on": on}), headers={"Content-Type": "application/json"})
    if phase == "off":
        S = session(arg(a, "--user", "ada")); pe = lambda: S.snapshot("home.photos.people") or {}
        post(S, False); S.close()
        # The People view reads the face switch when it opens; it only refreshes live from PR 6 on, so reload.
        # off_page is in the snapshot whatever the state: "on" == False is what says the off page is drawn.
        S = session(arg(a, "--user", "ada")); pe = lambda: S.snapshot("home.photos.people") or {}
        rec("owner: faces read as off after a reload", S.wait_for(lambda: pe().get("on") is False, secs=30, every=2), str(pe().get("on")))
        off = pe().get("off_page") or {}; t = S.snapshot("targets") or {}; S.shot(f"{br}-1-off-owner")
        rec("owner: heading", off.get("heading") == "Face recognition is off", str(off))
        rec("owner: one 'Turn on face recognition' button", off.get("button") == "Turn on face recognition" and "empty:people-off:main" in t, str([k for k in t if k.startswith("empty:")]))
        rec("owner: button opens Settings > Photos", click(S, "empty:people-off:main") and S.wait_text("Photos", secs=15))
        S.shot(f"{br}-2-settings"); S.close()
        if "--guest" in a:
            G = session(arg(a, "--guest"), arg(a, "--guest-password"))
            off = (G.snapshot("home.photos.people") or {}).get("off_page") or {}; t = G.snapshot("targets") or {}; G.shot(f"{br}-3-off-guest")
            rec("guest: owner line", off.get("line") == "Ask the server owner to turn on face recognition.", str(off))
            rec("guest: no button", off.get("heading") and off.get("button") is None and "empty:people-off:main" not in t)
            G.close()
        S = session(arg(a, "--user", "ada")); post(S, True)
    else:
        S = session(arg(a, "--user", "ada")); pe = lambda: S.snapshot("home.photos.people") or {}
        S.wait_for(lambda: pe().get("named") or pe().get("groups"), secs=60, every=3)
        cards = (pe().get("named") or []) + (pe().get("groups") or [])
        n = next((i for i, c in enumerate(cards) if c.get("name") == NAME), 0)
        rec("a person to open", cards, f"{len(cards)} cards")
        click(S, f"person:{n}"); time.sleep(3); t = S.snapshot("targets") or {}; S.shot(f"{br}-4-person")
        left = ["people:face", "people:title", "people:count"]; right = ["people:also", "people:slideshow", "people:more"]
        rec("title row targets", all(k in t for k in left + right), str([k for k in t if k.startswith("people:")]))
        if all(k in t for k in left + right):
            xs = lambda k: centre(t[k])[0]
            ys = lambda k: centre(t[k])[1]
            # Frame 2.2: face, then the name with a row under it: count, Also this person, Slideshow, ⋮.
            rec("face left; name over count, Also, Slideshow, ⋮", xs("people:face") < xs("people:title") and ys("people:title") < ys("people:count")
                and xs("people:count") < xs("people:also") < xs("people:slideshow") < xs("people:more"))
        click(S, "people:more"); time.sleep(1); t = S.snapshot("targets") or {}; S.shot(f"{br}-5-menu")
        menu = sorted(k for k in t if k.startswith("people:menu-"))
        rec("menu = Rename, Hide", menu == ["people:menu-hide", "people:menu-rename"], str(menu))
        S.key("Escape", settle=0.8)  # card 651: picking starts on the Faces tab, no longer in this menu
        click(S, f"tab:Faces {(pe().get('page') or {}).get('faces_total', 0):,}"); time.sleep(2)
        click(S, "people:select-faces"); time.sleep(1)
        rec("Select on the Faces tab: picking on", pe().get("picking") is True)
        faces = pe().get("faces") or 0
        rec("person has faces", faces > 0, f"{faces} faces")
        click(S, "face:0"); time.sleep(1)
        rec("face click selects (not opens)", len(pe().get("selected") or []) == 1, str(pe().get("selected"))); S.shot(f"{br}-6-picking")
        click(S, "people:select-cancel") or click(S, "people:pick-cancel"); time.sleep(1)
        rec("Cancel ends picking", pe().get("picking") is False and not pe().get("selected"))
        # Card 666, on the real server: Hide a face and Undo, by what the server itself says.
        faces_of = lambda: S.ctx.request.get(S.base + f"/api/photos/people/{((pe().get('named') or []) + (pe().get('groups') or []))[n]['id']}/faces?limit=500").json()
        have = lambda: sorted(f["face"] for f in faces_of().get("faces") or [])
        f0 = have()
        click(S, "people:select-faces"); time.sleep(1); click(S, "people:face-select:0"); time.sleep(1)
        click(S, "people:select-more"); time.sleep(1); click(S, "people:hide-selected")
        rec("Hide: the server has one face fewer", S.wait_for(lambda: len(have()) == len(f0) - 1, 10), f"{len(f0)} -> {len(have())}")
        click(S, "message-bar:action")
        rec("Undo: the server has every face again", S.wait_for(lambda: have() == f0, 10), f"{len(have())} of {len(f0)}")
        rec("Undo says so", S.wait_for(lambda: (pe().get("fix") or {}).get("note") == "Undone.", 5), str((pe().get("fix") or {}).get("note")))
        click(S, "people:slideshow"); time.sleep(2)
        rec("Slideshow opens the viewer", S.snapshot("home.photos.viewer") not in (None, {}, False), str(S.snapshot("home.photos.viewer"))[:120])
        S.shot(f"{br}-7-slideshow")
        # SMOKE (card 109): click into the content, type, wheel-scroll; each must take effect.
        for _ in range(3):  # leave the slideshow (one Escape may only stop it), then the viewer
            if S.snapshot("home.photos.viewer") in (None, {}, False): break
            S.key("Escape", settle=1.5)
        rec("Escape closes the viewer", S.snapshot("home.photos.viewer") in (None, {}, False))
        click(S, "people:title"); time.sleep(1)
        rec("smoke click: the name opens for renaming", pe().get("editing") not in (None, False, 0), str(pe().get("editing")))
        S.key("ctrl+a", settle=0.3); subprocess.run(["xdotool", "type", "--delay", "40", "Pp Twelve"], check=True); S.key("Return", settle=2)
        S.shot(f"{br}-8-renamed")
        t = S.snapshot("targets") or {}
        S.wait_for(lambda: any(c.get("name") == "Pp Twelve" for c in (pe().get("named") or [])) or pe().get("editing") in (None, False, 0), secs=5)
        click(S, "people:back"); time.sleep(2)
        rec("smoke type: the typed name is kept", any(c.get("name") == "Pp Twelve" for c in (pe().get("named") or [])), str([c.get("name") for c in (pe().get("named") or [])]))
        n = next((i for i, c in enumerate((pe().get("named") or []) + (pe().get("groups") or [])) if c.get("name") == "Pp Twelve"), 0)
        click(S, f"person:{n}"); time.sleep(3)
        # The page opens again on the Faces tab, whose grid scrolls by itself.
        S.pg.set_viewport_size({"width": 1100, "height": 500}); time.sleep(2)
        at = lambda: (pe().get("page") or {}).get("offset")
        g, y0 = (S.snapshot("targets") or {}).get("people:faces-grid"), at()
        if g:
            S._at(*centre(g)); subprocess.run(["xdotool", "click", "--repeat", "6", "--delay", "80", "5"], check=True); time.sleep(1.5)
        rec("smoke wheel: the faces scroll", g and y0 is not None and (at() or 0) > y0, f"{y0} -> {at()}")
        S.shot(f"{br}-9-scrolled")
    print(f"{sum(res)}/{len(res)} PASS", flush=True)
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
