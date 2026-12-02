#!/usr/bin/env python3
# Last updated: 2026-12-02T12:50:36Z
"""Seed Photos > People so the People list shows at least one "Same person?" question (card 182).

    seed_people_questions.py URL USER PASS [--pics DIR] [--owner ada --owner-password PW]

A question only appears for a face whose best match is a NAMED person at a "maybe" similarity
(server photos/faces.rs: AuraFace suggest 0.45 .. auto-join 0.55). So this script:
1. signs in as USER (if that fails, the owner creates USER with PASS);
2. if USER has no faces yet, uploads DIR/*.jpg (public-domain NASA portraits named <person><n>.jpg,
   e.g. aldrin1.jpg; the NASA Commons set the people_grouping_eval.py labels describe), views the
   folder as photos, has the owner fetch the face models + turn faces on, and waits for the faces;
3. names, for each person prefix, the entry holding most of that person's biggest faces
   ("Aldrin", "Armstrong", ...), one at a time, until the list has a question;
4. prints `questions: N` and every question, and exits 1 (FAIL) when N is 0 or data is missing.
Also prints, per named person, the alike similarity of every other entry, so a set with no face in
the 0.45-0.55 band can be seen and other pictures chosen."""
import argparse, collections, os, re, sys, time
from urllib.parse import quote

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from card182_people_merge_api_check import Api, seed  # noqa: E402


def people(api):
    code, v = api.call("GET", "api/photos/people?groups=1000")
    if code != 200 or not isinstance(v, dict):
        sys.exit(f"FAIL people list: {code} {str(v)[:200]}")
    return v


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("url"); ap.add_argument("user"); ap.add_argument("password")
    ap.add_argument("--pics", default=os.path.expanduser("~/.cache/starbase-shots/peopleAR/pics"))
    ap.add_argument("--owner", default="ada"); ap.add_argument("--owner-password", default="adapassword")
    ap.add_argument("--wait", type=int, default=30, help="seconds to wait for a question after each name")
    a = ap.parse_args()
    try:
        api = Api(a.url, a.user, a.password)
    except AssertionError:
        own = Api(a.url, a.owner, a.owner_password)
        code, r = own.call("POST", "api/users", {"username": a.user, "name": a.user.title(), "password": a.password})
        if code != 200:
            sys.exit(f"FAIL create {a.user}: {code} {str(r)[:200]}")
        api = Api(a.url, a.user, a.password)
    v = people(api)
    if not (v.get("groups") or v.get("people")):
        seed(a.url, a.user, api, a.pics, a.owner, a.owner_password)
        v = people(api)
    if v.get("questions"):
        return report(v)
    # Which picture (file id) is which file name: the user's pictures, by id.
    names = {}
    code, lib = api.call("GET", "api/photos?all=1")
    for it in (lib.get("items") or lib.get("photos") or []) if isinstance(lib, dict) else []:
        names[it.get("id")] = it.get("name") or os.path.basename(it.get("path") or "")
    # Every entry's faces; the biggest face of each picture is the person its file name says.
    faces = {}  # face id -> (entry id, pic id, area)
    for e in v.get("people", []) + v.get("groups", []):
        code, one = api.call("GET", f"api/photos/people/{e['id']}")
        for f in (one.get("faces") or []) if code == 200 else []:
            b = f.get("box") or [0, 0, 0, 0]
            faces[f["face"]] = (e["id"], f.get("id"), b[2] * b[3])
    if not faces:
        sys.exit("FAIL no faces found in any entry")
    best = {}
    for fid, (eid, pic, area) in faces.items():
        if pic not in best or area > best[pic][1]:
            best[pic] = (eid, area)
    votes = collections.defaultdict(collections.Counter)
    for pic, (eid, _) in best.items():
        m = re.match(r"([a-z]+)\d*\.", names.get(pic, ""))
        if m:
            votes[m.group(1)][eid] += 1
    if not votes:
        sys.exit(f"FAIL no picture names matched <person><n>.jpg ({len(names)} names, {len(best)} pictures)")
    named = {e["name"] for e in v.get("people", [])}
    for person, c in sorted(votes.items(), key=lambda kv: -sum(kv[1].values())):
        title = person.title()
        if title in named:
            continue
        eid = c.most_common(1)[0][0]
        code, r = api.call("POST", f"api/photos/people/{eid}/name", {"name": title})
        print(f"named {eid} -> {title}: {code}", flush=True)
        if code != 200:
            continue
        named.add(title)
        t0 = time.time()
        while time.time() - t0 < a.wait:
            v = people(api)
            if v.get("questions"):
                return report(v)
            time.sleep(5)
    show_alike(api, people(api))
    # No face in the "maybe" band yet: add harder pictures of the named people (blurred, turned,
    # small, grey copies of their own NASA portraits) until one lands between suggest and auto-join.
    folders = {it.get("name"): it.get("folder") for it in lib.get("photos", [])} if isinstance(lib, dict) else {}
    for person in sorted(votes):
        src = sorted(n for n in folders if re.match(rf"{person}\d+\.jpg$", n or ""))[1:2]
        for n in src:
            for tag, data in variants(os.path.join(a.pics, n)):
                name = f"{n[:-4]}-{tag}.jpg"
                code, _ = api.call("POST", f"api/files?name={quote(name)}&as_is=1&folder={quote(folders[n])}", raw=data)
                print(f"upload {name}: {code}", flush=True)
            t0 = time.time()
            while time.time() - t0 < a.wait * 2:
                v = people(api)
                p = v.get("progress") or {}
                if v.get("questions"):
                    return report(v)
                if p.get("all") and p.get("done") == p.get("all") and time.time() - t0 > 60:
                    break
                time.sleep(5)
    show_alike(api, people(api))
    return report(people(api))


def variants(path):
    """Harder copies of one portrait: same person, lower similarity. Needs Pillow."""
    import io
    from PIL import Image, ImageFilter, ImageOps
    im = Image.open(path).convert("RGB")
    out = []
    # A ladder from easy to hard: the similarity falls step by step, so some step lands in the band.
    steps = [(f"blur{r}", lambda i, r=r: i.filter(ImageFilter.GaussianBlur(r))) for r in (8, 10, 12, 14, 16, 18)]
    steps += [(f"small{k}", lambda i, k=k: i.resize((max(1, i.width // k), max(1, i.height // k))).resize(i.size)) for k in (8, 10, 12, 14)]
    steps += [(f"turn{d}", lambda i, d=d: i.rotate(d, expand=True, fillcolor=(128, 128, 128))) for d in (35, 50)]
    for tag, f in steps:
        b = io.BytesIO(); f(im).save(b, "JPEG", quality=80); out.append((tag, b.getvalue()))
    return out


def show_alike(api, v):
    for p in v.get("people", []):
        code, al = api.call("GET", f"api/photos/people/{p['id']}/alike")
        rows = al if isinstance(al, list) else (al.get("alike") or al.get("entries") or []) if isinstance(al, dict) else []
        sims = [f"{x.get('id')}:{x.get('sim', 0):.2f}" for x in rows[:6]]
        print(f"alike {p['name']} ({code}): {' '.join(sims)}", flush=True)


def report(v):
    q = v.get("questions") or []
    print(f"questions: {len(q)}")
    for x in q:
        print("  ", str(x)[:160])
    return 0 if q else 1


if __name__ == "__main__":
    sys.exit(main())
