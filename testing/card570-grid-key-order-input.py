#!/usr/bin/env python3
"""Card 570: in the photo grid two keys pressed quickly after each other, or a key and a click, act in the order pressed.
Real keys and a real mouse (xdotool) on a page that is busy for half a second, so that both arrive in one drawn frame;
what is in the Bin is asked of the SERVER, and all of it is put back after each try. SBK_BROWSER=chromium|firefox.
Control in the same run: the same keys pressed slowly. Exit 1 on any FAIL, 3 (INVALID) when a case never had both
inputs in one drawn frame."""
import io, os, subprocess, sys, time
from urllib.parse import quote
import starbase_ui as U
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
N, TRIES, MOST = 5, 4, 14  # after TRIES more tries, up to MOST, until both came in one frame once (Firefox often draws after a click)
FAILS, BLIND = [], []


def picture(i):
    from PIL import Image
    b = io.BytesIO()
    Image.effect_noise((90, 60), 60).resize((900, 600)).convert("RGB").rotate(i * 3).save(b, "JPEG", quality=80)
    return b.getvalue()


with session(browser=B, verify_theme=False, fresh_user=True) as s:
    p, base, me = s.page, s.base, s.user
    api = p.context.request

    def binned():
        r = api.get(f"{base}/api/bin")
        assert r.status == 200, r.status
        return r.json()

    def names(rows): return sorted(x["name"] for x in rows)

    def wait(fn, secs=25):
        end = time.time() + secs
        while time.time() < end:
            v = fn()
            if v:
                return v
            time.sleep(0.3)
        return None

    def photos(): return U.home(p).get("photos") or {}
    def listed(): return [x["name"] for x in photos().get("items") or []]
    def chosen():
        """The names of the ticked pictures."""
        ph = photos()
        ids = (ph.get("albums") or {}).get("selected") or []
        return sorted(x["name"] for x in ph.get("items") or [] if x["id"] in ids)
    def opened(): return (photos().get("viewer") or {}).get("name")

    def back():
        """Everything out of the Bin again, the page showing all of it, nothing ticked."""
        for x in binned():
            r = api.post(f"{base}/api/bin/restore?name={quote(x['name'])}&expect={quote(x['original'])}")
            assert r.status == 200, (r.status, r.text()[:200])
        assert not binned()
        # The server finds what came back a moment later; the page reads its list once.
        assert wait(lambda: ready() and len(api.get(f"{base}/api/photos?folder={me}&sub=1").json().get("photos") or []) == N, 60), "not all listed again"
        # The old page goes first: two of these at once can pass the browser's memory limit in Firefox.
        p.goto("about:blank")
        if hasattr(p, "request_gc"):
            p.request_gc()
        s.goto("/?app=photos&test")
        # My files, not All photos: there Ctrl+A waits for the server, and Delete came first by luck.
        U.click_target(p, f"photos:tree:row:{me}", settle=1.0)
        assert wait(lambda: len(listed()) == N and "photos:tile:4" in U.targets(p)), listed()
        p.mouse.move(700, 860)
        p.evaluate("""() => { if (window.__log) return; window.__log = []; window.__f = 0;
            const r = () => { window.__f++; requestAnimationFrame(r); }; requestAnimationFrame(r);
            document.addEventListener('keydown', e => { if (!['Control'].includes(e.key)) window.__log.push([e.key, window.__f, e.isTrusted]); }, true);
            document.addEventListener('mouseup', e => window.__log.push(['click', window.__f, e.isTrusted]), true); }""")
        time.sleep(0.6)
        return listed()

    def ready():
        rows = api.get(f"{base}/api/photos?all=1").json().get("photos") or []
        return sum(x.get("state") == "ready" for x in rows) >= N

    def spot(i, part):
        """Picture i on the screen (x, y): its middle or its tick circle."""
        t = U.targets(p)
        (x, y), (sx, sy) = t[f"photos:tile:{i}"][:2], t[f"photos:tile-star:{i}"][:2]
        # The star is 18 in from the bottom left corner, the circle 16 in from the top left one.
        return (x, y) if part == "middle" else (sx - 2, 2 * y - (sy + 18) + 16)

    def system_pointer(x, y):
        """The system's own pointer (xdotool clicks there; the browser driver's mouse is another one) on this place
        of the page. Where the page starts on the screen is measured, not assumed."""
        p.evaluate("""() => { if (!window.__at) { window.__at = []; document.addEventListener('mousemove', e => { window.__at = [e.clientX, e.clientY]; }, true); } }""")
        subprocess.run(["xdotool", "mousemove", "640", "600"], check=True)
        time.sleep(0.2)
        subprocess.run(["xdotool", "mousemove", "700", "700"], check=True)
        time.sleep(0.4)
        at = wait(lambda: p.evaluate("() => window.__at"), 5)
        assert at, "the page never saw the system's pointer"
        subprocess.run(["xdotool", "mousemove", str(round(x + 700 - at[0])), str(round(y + 700 - at[1]))], check=True)
        time.sleep(0.4)
        now = p.evaluate("() => window.__at")
        assert abs(now[0] - x) < 2 and abs(now[1] - y) < 2, ("the pointer is elsewhere", now, (x, y))

    def run(keys, busy):
        """`keys` ('Delete', 'ctrl+a', 'click') sent by the system; True when all came in one drawn frame."""
        p.evaluate("() => { window.__log.length = 0; }")
        if busy:
            p.evaluate("() => { setTimeout(() => { const t = performance.now(); while (performance.now() - t < 500); }, 60) }")
            time.sleep(0.12)
        cmd = ["xdotool"]
        for i, k in enumerate(keys):
            if i:
                cmd += ["sleep", "0.03" if busy else "1.0"]
            cmd += ["click", "1"] if k == "click" else ["key", k]
        subprocess.run(cmd, check=True)
        time.sleep(1.8)
        log = p.evaluate("() => window.__log")
        assert len(log) == len(keys) and all(x[2] for x in log), ("not all arrived", keys, log)
        return len({x[1] for x in log}) == 1

    with U.setup_phase("pictures"):
        fol = api.post(f"{base}/api/folders?name=Judge570").json()["path"]
        for i in range(N):
            r = api.post(f"{base}/api/files?folder={fol}&name=c570-{i}.jpg&as_is=1", data=picture(i), headers={"content-type": "image/jpeg"})
            assert r.status in (200, 201), (r.status, r.text()[:200])
        r = api.post(f"{base}/api/photos/enable?folder={me}")
        print("enable", r.status, r.text()[:120])
        assert wait(ready, 120), "the pictures never got ready"
        order = back()
        print("grid", order, "tile", U.targets(p)["photos:tile:0"], flush=True)

    # what is pressed | first ticked | where the pointer is | in the Bin: places in the grid | then ticked | then open
    cases = [
        (["Delete", "ctrl+a"], True, None, [0], [1, 2, 3, 4], None),
        (["ctrl+a", "Delete"], True, None, [0, 1, 2, 3, 4], [], None),
        (["Delete", "Escape"], True, None, [0], [], None),
        (["Escape", "Delete"], True, None, [], [], None),
        (["Delete", "ctrl+z"], True, None, [], [], None),
        (["Delete", "Right", "space"], True, None, [0], [], None),
        (["Delete", "click"], True, (2, "circle"), [0], [2], None),
        (["click", "Delete"], True, (2, "circle"), [0, 2], [], None),
        (["Escape", "click"], True, (2, "circle"), [], [2], None),
        (["Delete", "click"], False, (2, "middle"), [], [], 2),
    ]
    for keys, tick, at, bin_, ticks, open_ in cases:
        what = " then ".join(keys) + ("" if tick else ", nothing ticked")
        together = 0
        for n in range(MOST + 1):
            if n > TRIES and together:
                break
            busy = n > 0
            with U.setup_phase("start"):
                order = back()
                if tick:
                    p.mouse.click(*spot(0, "circle"))
                    assert wait(lambda: chosen() == order[:1], 5), ("not ticked", chosen())
                if at:
                    system_pointer(*spot(*at))
                assert not binned()
            one = run(keys, busy)
            together += one
            # Undo has to have ended: the Bin is read once it stands still.
            got = names(binned())
            for _ in range(6):
                time.sleep(0.4)
                now = names(binned())
                if now == got:
                    break
                got = now
            want = sorted(order[i] for i in bin_)
            seen = (got, chosen(), opened())
            # Slowly the pictures have moved up before the click comes: the next one lies under the pointer then.
            moved = 1 if not busy and tick and at and keys == ["Delete", "click"] else 0
            left = sorted(order[i + moved] for i in ticks)
            ok = seen == (want, left, order[open_] if open_ is not None else None)
            kind = ("one frame" if one else "busy, not one frame") if busy else "CONTROL slowly"
            print(("PASS " if ok else "FAIL ") + f"[{B}] {what} ({kind}): in the Bin {got}, wanted {want}; ticked {seen[1]}, wanted {left}; open {seen[2]}", flush=True)
            if not ok:
                FAILS.append(f"{what} ({kind}): {got}")
            if n == 1:
                s.shot(f"c570-{B}-{'-'.join(keys).replace('+', '')}-{int(tick)}")
        if not together:
            BLIND.append(what)

    # Undo after Delete, Ctrl+A in one frame brings back exactly what went.
    back()
    p.mouse.click(*spot(0, "circle"))
    time.sleep(0.6)
    run(["Delete", "ctrl+a"], True)
    went = names(binned())
    subprocess.run(["xdotool", "key", "ctrl+z"], check=True)
    ok = bool(wait(lambda: not binned(), 10)) and len(went) == 1 and bool(wait(lambda: len(listed()) == N, 15))
    print(("PASS " if ok else "FAIL ") + f"[{B}] Undo brings back what went: {went}, left in the Bin {names(binned())}, listed {len(listed())}", flush=True)
    if not ok:
        FAILS.append(f"undo: {went}")

print(f"RESULT {B}: {len(FAILS)} failed", FAILS)
if BLIND:
    print("INVALID: never both in one frame:", BLIND)
sys.exit(1 if FAILS else 3 if BLIND else 0)
