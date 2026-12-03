#!/usr/bin/env python3
"""Card 224 seed: on top of seed_people_questions.py, add hard copies of the named people's portraits
so the list holds several UNNAMED groups of different sizes, each near a named person.

    card224_seed.py URL USER PASS 'person:variant:copies,...'   e.g. aldrin:small14:4,ride:blur8:2
Copies are JPEG re-encodes of one hard variant (quality 60,61,...): same face, different bytes, so they
cluster as one group of that size. Prints the questions (group size, face count) and questions_total."""
import os, sys, time, io
from urllib.parse import quote
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from card182_people_merge_api_check import Api  # noqa: E402
from seed_people_questions import variants, people  # noqa: E402

DIRECT = "--direct" in sys.argv
if DIRECT:
    # --direct CONTAINER: set suggestions straight in a TEST server photo index (never production).
    # Run from a shell that can `ssh $SB_CT105_SSH` (host) and `pct exec 105`: env SB_CT105_SSH=root@host.
    import subprocess, textwrap
    ct = sys.argv[sys.argv.index("--direct") + 1]
    sizes = [6, 3, 2, 1, 1]
    code = textwrap.dedent(f"""
        set -e; D=/tmp/direct_{ct}; rm -rf $D; mkdir -p $D
        docker stop {ct} >/dev/null
        docker cp {ct}:/cache/photos/index.sqlite $D/; docker cp {ct}:/cache/photos/index.sqlite-wal $D/ || true
        python3 - <<PY
        import sqlite3
        c = sqlite3.connect("$D/index.sqlite")
        c.execute("pragma wal_checkpoint(truncate)")
        people = [r[0] for r in c.execute("select id from people order by id")]
        ids = [r[0] for r in c.execute("select id from faces where person is null and hidden=0 order by id")]
        c.execute("update faces set grp=id, suggest=null where person is null and hidden=0")
        i = 0
        for n, size in enumerate({sizes}):
            g = ids[i:i + size]; i += size
            c.executemany("update faces set grp=?, suggest=? where id=?", [(g[0], people[n % len(people)], f) for f in g])
        c.commit()
        print("groups set:", {sizes}, "unnamed faces:", len(ids))
        PY
        rm -f $D/index.sqlite-wal
        docker cp $D/index.sqlite {ct}:/cache/photos/index.sqlite
        docker exec {ct} rm -f /cache/photos/index.sqlite-wal /cache/photos/index.sqlite-shm 2>/dev/null || true
        docker start {ct} >/dev/null
    """)
    subprocess.run(["ssh", os.environ["SB_CT105_SSH"], "pct exec 105 -- bash -s"], input=code.encode(), check=True)
    sys.argv.remove("--direct"); sys.argv.remove(ct)
    sys.argv.append("")  # no extra uploads: plan below is skipped
    plan_skip = True
else:
    plan_skip = False
PICS = os.path.expanduser("~/.cache/starbase-shots/peopleAR/pics")
url, user, pw = sys.argv[1:4]
plan = "" if plan_skip else sys.argv[4]
api = Api(url, user, pw)
code, lib = api.call("GET", "api/photos?all=1")
items = lib.get("photos") or lib.get("items") or []
folders = {i.get("name"): i.get("folder") for i in items}
from PIL import Image
for spec in (plan.split(",") if plan else []):
    person, tag, n = spec.split(":")
    src = f"{person}1.jpg"
    data = dict(variants(os.path.join(PICS, src)))[tag]
    im = Image.open(io.BytesIO(data)).convert("RGB")
    for k in range(int(n)):
        b = io.BytesIO(); im.save(b, "JPEG", quality=60 + k)
        name = f"{person}1-{tag}-c{k}.jpg"
        c, _ = api.call("POST", f"api/files?name={quote(name)}&as_is=1&folder={quote(folders[src])}", raw=b.getvalue())
        print("upload", name, c, flush=True)
t0 = time.time()
while time.time() - t0 < 600:
    v = people(api); p = v.get("progress") or {}
    if p.get("all") and p.get("done") == p.get("all") and time.time() - t0 > 20:
        break
    time.sleep(5)
v = people(api)
print("questions_total:", v.get("questions_total"), "returned:", len(v.get("questions") or []))
for q in v.get("questions") or []:
    print("  count", q.get("count"), "suggest", q["a"].get("suggest"), "grp", q["a"].get("grp"))
