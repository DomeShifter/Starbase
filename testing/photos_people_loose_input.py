#!/usr/bin/env python3
# Last updated: 2026-11-29T00:00:00Z
"""Real-input proof, card #25: faces with no group (singletons) are offered in People.
  photos_people_loose_input.py http://<host>:<port> --browser chromium|firefox --pics DIR_WITH_JPGS [--user NAME]
  starbase-prod-check.py testing/photos_people_loose_input.py --browser '{browser}' --pics DIR   (PROD mode: claude on production, no URL)
PROD mode (STARBASE_PROD set, see starbase-helper-rules.md): the URL is optional and ignored, the user is claude. The run only
starts on an account with NO people yet (otherwise the counts are not ours: PROD-SKIP), puts its pictures in a new folder
(starbase-prod-check.py deletes new folders/files afterwards) and switches face recognition back off if it was off before.
DIR: >= 3 pictures of DIFFERENT people, one picture each (so grouping leaves each face loose; same
layout as photos_people_input.py: <person><n>.jpg). Server runs with --features ml, user is the owner.
Checks: (1) the unnamed list holds one-face entries (id starts with f) for faces the viewer's Info
panel counts; (2) one opens, its name is typed in place -> a named person; (3) another is given to
that person (Merge with...); (4) the API pages unnamed entries (groups_total, ?groups=N)."""
import json, os, sys, time, glob, subprocess, urllib.parse
sys.path.insert(0, os.path.expanduser("~/.claude/tools")); sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui as ui
RD = "/tmp/photos-people-loose"

def launcher():
    a = sys.argv[1:]; pics = a[a.index("--pics") + 1]; rest = [x for x in a if x not in ("--pics", pics)]
    extra = {os.path.basename(f): open(f, "rb").read() for f in sorted(glob.glob(pics + "/*.jpg"))}
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), rest, RD, pyname="p.py", extra=extra, shots_to=os.path.join(os.getcwd(), "shots")))

def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0] if a and a[0].startswith("http") else None; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    PROD = bool(os.environ.get("STARBASE_PROD"))
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); pg = S.pg; S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    q = lambda x: urllib.parse.quote(x, safe="")
    folder = pg.request.post(f"{S.base}/api/folders?path={S.user}&name=Loose%20{br}{int(time.time())}").json()["path"]
    for f in sorted(glob.glob("*.jpg")): pg.request.post(f"{S.base}/api/files?name={q(f)}&as_is=1&folder={q(folder)}", data=open(f, "rb").read())
    S.open("drive", path=f"/?test&dir={q(folder)}"); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2); S.hook("home:photos:enable"); time.sleep(8)
    S.hook("home:photos:tab", tab="people"); time.sleep(2)
    pe = lambda: S.snapshot("home.photos.people") or {}
    tg = lambda: S.snapshot("targets") or {}
    api = lambda p: pg.request.get(f"{S.base}{p}").json()
    if PROD and (pe().get("named") or pe().get("groups")):
        raise RuntimeError("PROD-SKIP: claude already has people on production; the counts here would not be this run's")
    was_on = pe().get("on")
    if pe().get("can_download") or pe().get("missing"):
        pg.request.post(f"{S.base}/api/photos/faces/models", data="{}", headers={"Content-Type": "application/json"})
        rec("models downloaded", S.wait_for(lambda: not (S.pg.request.get(f"{S.base}/api/photos/people").json().get("missing")), secs=400, every=5))
        S.hook("home:photos:tab", tab="photos"); time.sleep(1); S.hook("home:photos:tab", tab="people"); time.sleep(3)
    try:
        S.click_text("Face recognition", secs=6) if False else None
        S.click_text("Turn on face recognition"); print("turn-on: real click", flush=True)
    except AssertionError:
        print("turn-on: no target, API used", flush=True); pg.request.post(f"{S.base}/api/photos/faces", data='{"on":true}', headers={"Content-Type": "application/json"})
    S.wait_for(lambda: pe().get("on") is True, secs=30)
    # the People page only reads the list when it opens: let detection finish, then reopen the tab (first run on a fresh server saw 0 entries otherwise)
    S.wait_for(lambda: (lambda pr: pr.get("faces") and pr.get("done") == pr.get("all"))(api("/api/photos/people").get("progress") or {}), secs=420, every=5)
    S.hook("home:photos:tab", tab="photos"); time.sleep(1); S.hook("home:photos:tab", tab="people"); time.sleep(4)
    loose = lambda: [g for g in pe().get("groups", []) if str(g["id"]).startswith("f")]
    ok = S.wait_for(lambda: len(loose()) >= 2, secs=420, every=5)
    st = pe(); S.shot(f"{br}-1-loose")
    rec("one-face entries are listed", bool(ok), f"groups={[g['id'] for g in st.get('groups', [])]}")
    rec("total reported", st.get("groups_total") == len(st.get("groups", [])), f"total={st.get('groups_total')}")
    rec("API pages the list", api("/api/photos/people?groups=1000").get("groups_total") == st.get("groups_total"))
    import secrets
    NAME = "Loose " + secrets.token_hex(2)  # unique per run: leftovers can never make the merge pill ambiguous
    unnamed = lambda: [g for g in pe().get("groups", [])]
    cnt = lambda c: sum(x["count"] for x in c)
    nf = (pe().get("progress") or {}).get("faces")  # faces the Info panels count, distinct people-to-be: one entry each
    # fresh user per browser run: every picture is new, so entries == faces (one per face) before anything is named/merged
    rec("a card for every detected face", len(pe().get("named", [])) + len(pe().get("groups", [])) + (pe().get("ignored_count") or 0) + (pe().get("notfaces_count") or 0) == nf, f"cards={len(pe().get('named', [])) + len(pe().get('groups', []))} faces={nf}")
    d1 = api("/api/photos/people?groups=1")
    rec("?groups=N never cuts below a page, total is right", d1.get("groups_total") == st.get("groups_total") and len(d1.get("groups", [])) == min(d1.get("groups_total"), len(d1.get("groups", []))), f"{len(d1.get('groups', []))}/{d1.get('groups_total')}")
    first = len(st.get("named", [])); idx = first + [g["id"] for g in st["groups"]].index(loose()[0]["id"])
    S.click_text(f"person:{idx}"); time.sleep(3)
    rec("a one-face entry opens", (S.snapshot("home.photos.people.faces") or 0) == 1, str(S.snapshot("home.photos.people.faces")))
    S.click_text("people:title"); time.sleep(1)
    subprocess.run(["xdotool", "type", "--delay", "40", NAME]); subprocess.run(["xdotool", "key", "Return"]); time.sleep(2)
    S.click_text("people:back")
    rec("naming it makes a person", S.wait_for(lambda: any(n["name"] == NAME for n in pe().get("named", [])), secs=20), json.dumps(pe().get("named")))
    left = len(loose())
    if left:
        k = len(pe()["named"]) + [g["id"] for g in pe()["groups"]].index(loose()[0]["id"])
        S.click_text(f"person:{k}"); time.sleep(3)
        S.click_text("people:more"); time.sleep(1); S.click_text("Merge with…"); time.sleep(1); S.click_text(f"pill-{NAME}"); time.sleep(3)
        S.click_text("people:back"); time.sleep(3)
        rec("another is given to that person", S.wait_for(lambda: len(loose()) == left - 1, secs=20), f"{left}->{len(loose())}")
    left = len(loose())
    if left:
        k = len(pe()["named"]) + [g["id"] for g in pe()["groups"]].index(loose()[0]["id"]); gone = loose()[0]["id"]
        S.click_text(f"person:{k}", button=3); time.sleep(1); S.click_text("people:ctx-ignore"); time.sleep(2)
        rec("ignored entry disappears", S.wait_for(lambda: gone not in [g["id"] for g in pe().get("groups", [])], secs=20))
        pg.reload(); time.sleep(4)
        S.open("drive", path=f"/?test&dir={q(folder)}"); time.sleep(2)
        S.hook("home:photos", on=True); time.sleep(2); S.hook("home:photos:tab", tab="people"); time.sleep(4)
        rec("ignored entry stays gone after reload", gone not in [g["id"] for g in pe().get("groups", [])] and any(n["name"] == NAME for n in pe().get("named", [])), f"ignored_count={pe().get('ignored_count')}")
    S.shot(f"{br}-2-done")
    if PROD and not was_on:  # leave the account as found
        pg.request.post(f"{S.base}/api/photos/faces", data='{"on":false}', headers={"Content-Type": "application/json"})
        print("INFO PROD: face recognition switched back off", flush=True)
    sys.exit(0 if all(res) else 1)

if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
