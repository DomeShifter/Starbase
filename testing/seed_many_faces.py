#!/usr/bin/env python3
# Last updated: 2026-12-03T07:14:28Z
"""A big People page (card 208 verify): thousands of unnamed face groups, 15+ "Same person?" cards,
and face finding still busy while a probe watches.

Three steps, run in order (steps 1 and 3 talk to the test server; step 2 runs where the index file is):

1. seed_people_questions.py URL ada adapassword      (named people + their faces, needs Pillow)
2. seed_many_faces.py db INDEX_DB [--groups 3200] [--questions 20]
   Stdlib only (sqlite3): copies real face rows (same picture, nudged box) with a random embedding,
   each its own one-face group (grp = its id): thousands of unnamed groups whose pictures the server
   must cut one by one, exactly like James's 6,362. --questions of them get suggest = a named person,
   which makes them "Same person?" cards. Pipe it in: `ssh BOX "python3 - db PATH" < seed_many_faces.py`.
3. seed_many_faces.py busy URL [--pics DIR] [--n 300]   (needs Pillow; run in the background)
   Uploads N new, distinct copies of the portraits next to the seeded ones, so face finding is
   still running while the probe measures. Prints the face-finding progress at the end.

Fails (exit 1) with a clear message when any data it needs is missing: never a silent pass."""
import argparse, os, random, sqlite3, struct, sys, time


def db_step(a):
    if not os.path.exists(a.index):
        sys.exit(f"FAIL no index file at {a.index}")
    ix = sqlite3.connect(a.index, timeout=30)
    rows = ix.execute("SELECT thumb, model, x, y, w, h, score, px, length(emb) FROM faces WHERE hidden = 0").fetchall()
    named = [r[0] for r in ix.execute("SELECT DISTINCT person FROM faces WHERE person IS NOT NULL")]
    if not rows or not named:
        sys.exit(f"FAIL need real faces and a named person first (faces {len(rows)}, named {len(named)}): run seed_people_questions.py")
    rnd = random.Random(208)
    made = []
    with ix:
        for i in range(a.groups):
            thumb, model, x, y, w, h, score, px, n = rows[i % len(rows)]
            d = lambda: rnd.uniform(-0.04, 0.04) * w
            v = [rnd.gauss(0, 1) for _ in range(n // 4)]
            norm = sum(t * t for t in v) ** 0.5 or 1.0
            emb = struct.pack(f"<{len(v)}f", *(t / norm for t in v))
            c = ix.execute("INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb) VALUES (?,?,?,?,?,?,?,?,?)",
                           (thumb, model, max(0.0, x + d()), max(0.0, y + d()), w, h, score, px, emb))
            fid = c.lastrowid
            sug = named[i % len(named)] if i < a.questions else None
            ix.execute("UPDATE faces SET grp = ?, suggest = ? WHERE id = ?", (fid, sug, fid))
            made.append(fid)
    q = ix.execute("SELECT count(*) FROM faces WHERE person IS NULL AND suggest IS NOT NULL").fetchone()[0]
    g = ix.execute("SELECT count(DISTINCT grp) FROM faces WHERE person IS NULL AND hidden = 0").fetchone()[0]
    print(f"seeded {len(made)} faces; unnamed groups {g}; faces with a 'Same person?' suggestion {q}")
    if g < 3000 or q < 15:
        sys.exit("FAIL fewer than 3000 unnamed groups or 15 questions")


def busy_step(a):
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import io
    from urllib.parse import quote
    from PIL import Image, ImageEnhance
    from card182_people_merge_api_check import Api
    api = Api(a.url, a.user, a.password)
    code, lib = api.call("GET", "api/photos?all=1")
    folders = {it.get("name"): it.get("folder") for it in (lib or {}).get("photos", [])} if code == 200 else {}
    src = sorted(n for n in os.listdir(a.pics) if n.endswith(".jpg") and n in folders)
    if not src:
        sys.exit(f"FAIL no seeded portraits found in the library ({code}): run seed_people_questions.py first")
    rnd = random.Random(time.time())
    for i in range(a.n):
        n = src[i % len(src)]
        im = Image.open(os.path.join(a.pics, n)).convert("RGB")
        s = rnd.uniform(0.7, 1.0)
        im = im.resize((int(im.width * s), int(im.height * s)))
        im = ImageEnhance.Brightness(im).enhance(rnd.uniform(0.8, 1.2))
        b = io.BytesIO(); im.save(b, "JPEG", quality=rnd.randint(70, 92))
        name = f"busy-{int(time.time())}-{i}-{n}"
        code, _ = api.call("POST", f"api/files?name={quote(name)}&as_is=1&folder={quote(folders[n])}", raw=b.getvalue())
        if code not in (200, 201):
            sys.exit(f"FAIL upload {name}: {code}")
    code, v = api.call("GET", "api/photos/people?groups=1")
    print(f"uploaded {a.n}; face finding progress {(v or {}).get('progress') if code == 200 else code}")


ap = argparse.ArgumentParser()
sub = ap.add_subparsers(dest="step", required=True)
d = sub.add_parser("db"); d.add_argument("index"); d.add_argument("--groups", type=int, default=3200)
d.add_argument("--questions", type=int, default=20)
b = sub.add_parser("busy"); b.add_argument("url"); b.add_argument("--n", type=int, default=300)
b.add_argument("--pics", default=os.path.expanduser("~/.cache/starbase-shots/peopleAR/pics"))
b.add_argument("--user", default="ada"); b.add_argument("--password", default="adapassword")
a = ap.parse_args()
db_step(a) if a.step == "db" else busy_step(a)
