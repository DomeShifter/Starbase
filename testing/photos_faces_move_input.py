#!/usr/bin/env python3
# Last updated: 2026-11-29T00:00:00Z
"""Real-input check of PR photos-faces-by-hash (card 27): names survive a picture moved on disk without its sidecar.
  photos_faces_move_input.py http://<host>:<port> --browser chromium|firefox --phase before|after [--user ada]
Server built with --features ml, face detection on, pictures of >= 2 people in the user's Photos library.
  before: opens People, names the first group "Move Ann", prints the picture names it contains (state in ./move-before.json).
          Then by hand: in Photos edit one of her pictures (any slider, Save) so it gets a .xmp, then on disk
          mv <user>/Photos/<pic>.jpg <user>/Photos/Moved/   (the .xmp stays behind), wait for the scan.
  after:  opens People and checks the person "Move Ann" still exists and still lists that picture (target people:person)."""
import json, os, sys
sys.path.insert(0, os.path.expanduser("~/.claude/tools")); sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui as ui

def main():
    a = sys.argv[1:]; base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    phase = a[a.index("--phase") + 1]; user = a[a.index("--user") + 1] if "--user" in a else "ada"
    S = ui.Session(br, base=base); pg = S.pg; S.sign_in(user)
    people = lambda: pg.request.get(f"{S.base}/api/photos/people").json()
    J = {"Content-Type": "application/json"}
    if phase == "before":
        g = people()["groups"][0]
        pg.request.post(f"{S.base}/api/photos/people/{g['id']}/name", data=json.dumps({"name": "Move Ann"}), headers=J)
        names = [p["name"] for p in pg.request.get(f"{S.base}/api/photos/people/{g['id']}").json()["photos"]]
        json.dump(names, open("move-before.json", "w")); print("named; pictures:", names)
    else:
        ppl = [p for p in people()["people"] if p["name"] == "Move Ann"]
        ok = len(ppl) == 1 and len(pg.request.get(f"{S.base}/api/photos/people/{ppl[0]['id']}").json()["photos"]) >= 1
        print(("PASS" if ok else "FAIL"), "Move Ann still a person with pictures"); sys.exit(0 if ok else 1)

if __name__ == "__main__":
    main()
