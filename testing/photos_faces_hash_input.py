#!/usr/bin/env python3
# Last updated: 2026-11-29T00:00:00Z
"""Real-input check of PR photos-faces-by-hash (card 27): names survive a picture moved on disk, with or without its
.xmp (faces.hash, index schema v7). Launch from anywhere (runs the browser on CT105):
  photos_faces_hash_input.py http://<host>:<port> --browser chromium|firefox --phase setup|label|check --pics DIR [--user ada]
    [--photos a.jpg,b.jpg]  [--folder ada/Faces]
Pictures are <person><n>.jpg (CC0 / public-domain portraits of >= 3 people; the prefix is the ground truth).
  setup: uploads the pictures to <folder>, turns Photos + face recognition on, waits until the faces are grouped.
  label: names the aldrin group "Buzz Test", the armstrong group "Neil Test", ignores one jemison face, edits
         (sidecar) the picture named by --edit.
  check: opens People (real clicks), prints the named people with their picture names, the ignored count, and for
         every --photos picture opens the viewer, clicks Info and prints the People names shown there. Shots in ./shots."""
import glob, json, os, sys, time, urllib.parse
sys.path.insert(0, os.path.expanduser("~/.claude/tools")); sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui as ui
RD = "/tmp/faces-hash"
J = {"Content-Type": "application/json"}

def launcher():
    a = sys.argv[1:]; pics = a[a.index("--pics") + 1]; rest = [x for x in a if x not in ("--pics", pics)]
    extra = {os.path.basename(f): open(f, "rb").read() for f in sorted(glob.glob(pics + "/*.jpg"))}
    d = os.path.join(os.getcwd(), "shots")
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), rest, RD, pyname="p.py", extra=extra, shots_to=d))

def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1]; phase = a[a.index("--phase") + 1]
    user = a[a.index("--user") + 1] if "--user" in a else "ada"
    folder = a[a.index("--folder") + 1] if "--folder" in a else f"{user}/Faces"
    S = ui.Session(br, base=base); pg = S.pg; S.sign_in(user)
    q = lambda x: urllib.parse.quote(x, safe="")
    get = lambda p: pg.request.get(f"{S.base}/api/{p}").json()
    post = lambda p, b: pg.request.post(f"{S.base}/api/{p}", data=json.dumps(b), headers=J)
    ppl = lambda: get("photos/people")
    def open_photos(enable=False):
        S.open("drive"); S.hook("home:folder", path=folder); time.sleep(2); S.hook("home:photos", on=True); time.sleep(2)
        if enable: S.hook("home:photos:enable"); time.sleep(8)
    def groups():  # [(id, name_or_None, [picture names], [face ids])]
        d = ppl(); out = []
        for g in d.get("groups", []) + d.get("named", d.get("people", [])):
            o = get(f"photos/people/{g['id']}"); out.append((g["id"], g.get("name"), [p["name"] for p in o.get("photos", [])], [f["face"] for f in o.get("faces", [])]))
        return out
    pref = lambda n: n.rstrip("0123456789.jpg")
    if phase == "setup":
        pg.request.post(f"{S.base}/api/folders?path={q(user)}&name={q(folder.split('/')[-1])}")
        for f in sorted(glob.glob("*.jpg")): pg.request.post(f"{S.base}/api/files?name={q(f)}&as_is=1&folder={q(folder)}", data=open(f, "rb").read())
        open_photos(enable=True); post("photos/faces", {"on": True})
        ok = S.wait_for(lambda: sum(g["count"] for g in ppl().get("groups", [])) >= 15, secs=500, every=5)
        print("indexed", ok, [(g[0], g[2]) for g in groups()], flush=True)
    elif phase == "label":
        gs = groups()
        for id_, name, pics, faces in gs:
            who = {pref(p) for p in pics}
            if who == {"aldrin"} or (len(who) and max(map(lambda w: sum(1 for p in pics if pref(p) == w), who)) >= 4 and "aldrin" in who):
                post(f"photos/people/{id_}/name", {"name": "Buzz Test"}); print("named Buzz Test", id_, pics)
            elif "armstrong" in who and not name:
                post(f"photos/people/{id_}/name", {"name": "Neil Test"}); print("named Neil Test", id_, pics)
        for id_, name, pics, faces in groups():
            if not name and "jemison" in {pref(p) for p in pics} and faces:
                print("ignore", post(f"photos/people/{id_}/ignore", {"faces": [faces[0]]}).status, pics); break
        if "--edit" in a:
            pid = a[a.index("--edit") + 1]
            items = [p for g in groups() for p in g[2]]
            print("edit target", pid, "in people:", pid in items)
            r = pg.request.put(f"{S.base}/api/photos/edits/{q(folder + '/' + pid)}", data=json.dumps({"exposure": 0.3}), headers={**J, "If-Match": "none"})
            print("edit PUT", r.status, r.text()[:120])
        print("state", json.dumps({"people": [(g[1], g[2]) for g in groups() if g[1]], "ignored_count": ppl().get("ignored_count")}))
    else:
        open_photos(); S.hook("home:photos:tab", tab="people"); time.sleep(4); S.shot(f"{br}-people")
        tg = lambda: S.snapshot("targets") or {}
        d = ppl(); print("people:", json.dumps([(g[1], sorted(g[2])) for g in groups() if g[1]]), "ignored_count", d.get("ignored_count"), flush=True)
        named = [i for i, g in enumerate([g for g in groups() if g[1]])]
        if "person:0" in tg(): S.click_text("person:0"); time.sleep(3); S.shot(f"{br}-person0"); S.click_text("people:back"); time.sleep(2)
        S.hook("home:photos:tab", tab="photos"); time.sleep(2)
        its = [i.get("name") for i in (S.snapshot("home.photos.items") or [])]; print("grid items", its, flush=True)
        for n in (a[a.index("--photos") + 1].split(",") if "--photos" in a else []):
            if n not in its: print("INFO", n, "NOT IN GRID"); continue
            S.hook("home:photos:open", index=its.index(n)); time.sleep(4); S.click_text("viewer:info"); time.sleep(3)
            vw = S.snapshot("home.photos.viewer") or {}
            print("INFO", n, json.dumps(vw.get("people")), flush=True); S.shot(f"{br}-info-{n}"); S.key("Escape"); time.sleep(1)

if __name__ == "__main__":
    (main if "--remote" in sys.argv else launcher)()
