#!/usr/bin/env python3
"""Card 192 real input, for the verify helper: Photos keeps each video's length and shoot date in its index,
so the library (All photos) shows video lengths like a folder does, and a server restart reads no video again.

Run with the browser kit (needs a server whose photo index starts empty or old):
  ~/.claude/tools/starbase-browser-kit run c192 testing/card192-video-lengths-input.py
Then RESTART the test server (kit down/up on the same TESTN, same data) and run again with C192_AFTER_RESTART=1.

Per browser (Chromium, Firefox), Photos is always dark:
 1. Seed 12 tiny MP4s (made here: a valid moov/mvhd header, length 3..14 s, dates in 2021) in c192-videos, Photos on.
 2. API: the folder listing AND the library (all=1) give every seeded video its length (duration) and the
    same value in both; the date falls back to the header's date. Before this card all=1 had no duration.
 3. REAL click on the All photos side-menu row (photos:menu:view:all); shot c192-<browser>-library: the
    video tiles show the length badge (LOOK at it). Card 109 smoke: click a tile, wheel-scroll, type in search.
 4. Status (owner only; skipped with a note otherwise): video_header_reads_since_start. With
    C192_AFTER_RESTART=1 it must stay 0 after listing the library (lengths came from the index, not the files).
Exit 1 on any FAIL; a check that compared 0 videos = FAIL."""
import datetime, json, os, struct, sys, time
from starbase_browser import session

FAILS = []
OWNER = None
FOLDER = "c192-videos"
N = int(sys.argv[1]) if len(sys.argv) > 1 else 12  # verify seeds ~700: pass 700 (the kit forwards args, not env)
EPOCH_1904 = 2_082_844_800
AFTER = os.environ.get("C192_AFTER_RESTART") == "1" or "after-restart" in sys.argv  # the kit forwards args only


def check(ok, what):
    if not ok or N <= 12 or "length" not in what and "date of" not in what and "upload" not in what:
        print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def mp4(i):
    """ftyp + moov > mvhd v0: 1000 ticks/s, (3 + i) seconds, created 2021-01-(1+i)."""
    created = EPOCH_1904 + 1_609_459_200 + i * 86_400
    body = bytearray(100)
    body[4:8] = struct.pack(">I", created)
    body[12:16] = struct.pack(">I", 1000)
    body[16:20] = struct.pack(">I", (3 + i) * 1000)
    mvhd = struct.pack(">I", len(body) + 8) + b"mvhd" + bytes(body)
    moov = struct.pack(">I", len(mvhd) + 8) + b"moov" + mvhd
    return struct.pack(">I", 16) + b"ftypisom\0\0\0\0" + moov


def state(page):
    page.wait_for_function("window.starsheets", timeout=180_000)
    return json.loads(page.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def run(page, target, **kw):
    return json.loads(page.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(target)},{json.dumps(kw)}))"))


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v:
                return v
        except Exception:
            pass
        time.sleep(0.4)
    return None


def seed(s):
    global FOLDER
    r = OWNER.request
    made = r.post(s.base + f"/api/folders?name={FOLDER}")
    try:
        FOLDER = (made.json() or {}).get("path") or FOLDER
    except Exception:
        pass
    for i in range(N):
        up = r.post(s.base + f"/api/files?folder={FOLDER}&name=c192-{i:02d}.mp4&as_is=1", data=mp4(i), headers={"content-type": "application/octet-stream"})
        check(up.ok or up.status == 409, f"upload c192-{i:02d}.mp4 ({up.status})")
    check(r.post(s.base + f"/api/photos/enable?folder={FOLDER}").ok, "enable Photos on the seed folder")


def vids(s, q):
    got = OWNER.request.get(s.base + f"/api/photos?{q}").json().get("photos", [])
    return {p["name"]: p for p in got if p["name"].startswith("c192-") and p["name"].endswith(".mp4")}


def reads(s):
    # the status counter is owner-only: ask as the test owner (the claude account gets 403)
    st = OWNER.request.get(s.base + "/api/photos/status")
    return st.json().get("video_header_reads_since_start") if st.ok else None


def changed(p, act, what):
    clip = {"x": 300, "y": 150, "width": 600, "height": 500}
    a = p.screenshot(clip=clip)
    act()
    time.sleep(1.5)
    return check(a != p.screenshot(clip=clip), what)


def one(s, b):
    # Everything runs as the test OWNER `ada` (brief: owner account): the kit recreates `claude` on every session
    # (which drops its files), and the header-read counter is owner-only. The seeded videos must survive the restart.
    global OWNER
    OWNER = s.owner_ctx()
    p = OWNER.new_page()
    p.set_viewport_size({"width": 1280, "height": 720})
    p.goto(s.base + "/?test", wait_until="commit")
    state(p)
    if not AFTER:
        seed(s)
    before = reads(s)
    global FOLDER
    lib = wait(lambda: (lambda v: v if len(v) >= N else None)(vids(s, "all=1")), 60) or {}
    if AFTER and lib:  # no seeding after a restart: the seed folder's real path comes from the library rows
        FOLDER = next(iter(lib.values())).get("folder") or FOLDER
    folder = wait(lambda: (lambda v: v if len(v) >= N else None)(vids(s, f"folder={FOLDER}&sub=1")), 60) or {}
    check(len(folder) >= N and len(lib) >= N, f"{b}: {N} videos listed (folder {len(folder)}, library {len(lib)})")
    for i in range(N):
        n = f"c192-{i:02d}.mp4"
        want = float(3 + i)
        check(folder.get(n, {}).get("duration") == want, f"{b}: folder gives {n} length {want} (got {folder.get(n, {}).get('duration')})")
        check(lib.get(n, {}).get("duration") == want, f"{b}: library gives {n} length {want} (got {lib.get(n, {}).get('duration')})")
        day = (datetime.date(2021, 1, 1) + datetime.timedelta(days=i)).isoformat()
        check(str(lib.get(n, {}).get("taken") or "").startswith(day), f"{b}: library date of {n} from the header ({lib.get(n, {}).get('taken')})")
    after = reads(s)
    if after is None:
        check(False, f"{b}: video_header_reads_since_start missing from the owner's /api/photos/status")
    elif AFTER:
        check(after == 0, f"{b}: after a restart no video header was read (video_header_reads_since_start {after})")
    else:
        print(f"NOTE {b}: header reads {before} -> {after} (first run fills the index)", flush=True)
    run(p, "home:photos", on=True)
    xy = wait(lambda: (state(p).get("targets") or {}).get("photos:menu:view:all"), 20)
    if check(bool(xy), f"{b}: All photos side-menu row shown"):
        p.mouse.click(xy[0], xy[1])
        time.sleep(2.5)
        s.shot(f"c192-{b}-library", page=p)
    t = wait(lambda: (state(p).get("targets") or {}).get("photos:tile:0"), 20)
    if check(bool(t), f"{b} smoke: photos:tile:0 shown"):
        changed(p, lambda: p.mouse.click(t[0], t[1]), f"{b} smoke: click on a tile took effect (video opens)")
        s.shot(f"c192-{b}-video-open", page=p)
        p.keyboard.press("Escape")
        time.sleep(1.5)
        changed(p, lambda: (p.mouse.move(760, 450), p.mouse.wheel(0, 600)), f"{b} smoke: wheel-scroll moved the grid")
        q = (state(p).get("targets") or {}).get("photo-search")
        if check(bool(q), f"{b} smoke: search box target"):
            p.mouse.click(q[0], q[1])
            time.sleep(0.5)
            changed(p, lambda: p.keyboard.type("c192", delay=60), f"{b} smoke: typing in the search box took effect")
            p.keyboard.press("Enter")
            time.sleep(3)
            s.shot(f"c192-{b}-search", page=p)  # the c192 video tiles with their length badges (LOOK at it)


def main():
    for b in ("chromium", "firefox"):
        with session(browser=b) as s:
            one(s, b)
    print("RESULT", "FAIL" if FAILS else "PASS", len(FAILS), flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
