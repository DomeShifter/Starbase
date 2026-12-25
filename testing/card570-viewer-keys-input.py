#!/usr/bin/env python3
"""Card 570: in the opened picture a key counts for the picture the person sees, also on a slow page.
Real keys (xdotool) on made-up pictures of an own account; every drawn frame of the browser is made to last 130 ms.
The server is asked what is in its Bin, and all of it is put back after each try. SBK_BROWSER=chromium|firefox.
A second Delete logged in the frame of the first one, or while the next picture was being drawn, must take nothing; one
frame later it must count: the frames are counted in the page. On a slow line (the preview's answer is held back) Delete
waits until something of the picture was on the screen, and Undo of a star opens no picture put back before. Exit 1 on any FAIL, 3 (INVALID) when a case was never hit."""
import io, os, subprocess, sys, time
from urllib.parse import quote
import starbase_ui as U
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
N, FAILS, BLIND = 8, [], []
total = N  # with the copies made on the way

PAGE = """() => {
    if (window.__log) return;
    window.__log = []; window.__f = 0; window.__slow = 0; window.__lose = false;
    const raf = window.requestAnimationFrame.bind(window); let last = -1;
    window.requestAnimationFrame = cb => raf(t => {
        if (t !== last) { last = t; window.__f++; const from = performance.now(); while (performance.now() - from < window.__slow); }
        cb(t);
    });
    window.addEventListener('keydown', e => { if (e.key !== 'Control') window.__log.push([e.key, window.__f, e.isTrusted, e.repeat]); }, true);
    window.__holding = false; window.__held = [];
    const get = window.fetch.bind(window);
    window.fetch = async (...a) => {
        const r = await get(...a);
        if (window.__holding && String(a[0].url || a[0]).includes('/api/photos?')) await new Promise(go => window.__held.push(go));
        return r;
    };
    // A key-up the browser never tells: taken away before the page's own listeners.
    window.addEventListener('keyup', e => { if (window.__lose && e.key === 'Delete') { window.__lose = false; window.__lost = true; e.stopImmediatePropagation(); } }, true);
}"""


def picture(i):
    from PIL import Image
    b = io.BytesIO()
    Image.effect_noise((90, 60), 60).resize((900, 600)).convert("RGB").rotate(i * 3).save(b, "JPEG", quality=80)
    return b.getvalue()


def say(ok, what, more=""):
    print(("PASS " if ok else "FAIL ") + f"[{B}] {what}" + (f": {more}" if more else ""), flush=True)
    if not ok:
        FAILS.append(what)


def xdo(*a):
    subprocess.run(["xdotool", *[str(x) for x in a]], check=True)


with session(browser=B, verify_theme=False, fresh_user=True) as s:
    p, base, me = s.page, s.base, s.user
    api = p.context.request
    p.add_init_script(f"({PAGE})()")

    def binned():
        r = api.get(f"{base}/api/bin")
        assert r.status == 200, r.status
        return r.json()

    def wait(fn, secs=25):
        end = time.time() + secs
        while time.time() < end:
            v = fn()
            if v:
                return v
            time.sleep(0.2)
        return None

    def rows(): return api.get(f"{base}/api/photos?folder={me}&sub=1").json().get("photos") or []
    def photos(): return U.home(p).get("photos") or {}
    def listed(): return [x["name"] for x in photos().get("items") or []]
    def opened(): return (photos().get("viewer") or {}).get("name")
    def slow(ms): p.evaluate("ms => { window.__slow = ms; }", ms)
    def clear(): p.evaluate("() => { window.__log.length = 0; }")
    def log(): return p.evaluate("() => window.__log")

    held, holding = [], [None]

    def gate(route):
        if holding[0] and holding[0] in route.request.url:
            held.append(route)
        else:
            route.continue_()

    def hold(part):
        """From now on requests with `part` in their address get no answer; None: all of them go on."""
        holding[0] = part
        if part is None:
            for r in held:
                r.continue_()
            held.clear()

    def idle(secs): p.wait_for_timeout(int(secs * 1000))
    def showing(): return (photos().get("viewer") or {}).get("showing")

    def gone():
        """The names in the Bin once it stands still."""
        got = None
        for _ in range(12):
            now = sorted(x["name"] for x in binned())
            if now == got:
                return got
            got = now
            time.sleep(0.5)
        return got

    def start(i=2):
        """Everything back, a fresh page, picture i open; the pictures in the order of the list."""
        for x in binned():
            r = api.post(f"{base}/api/bin/restore?name={quote(x['name'])}&expect={quote(x['original'])}")
            assert r.status == 200, (r.status, r.text()[:200])
        assert wait(lambda: sum(x.get("state") == "ready" for x in rows()) == total, 60), "not all listed again"
        s.goto("/?app=photos&test")
        U.click_target(p, f"photos:tree:row:{me}", settle=1.0)
        assert wait(lambda: len(listed()) == total and f"photos:tile:{i}" in U.targets(p)), listed()
        # A real double click: the page has the keyboard then.
        at = U.targets(p)[f"photos:tile:{i}"]
        p.mouse.dblclick(at[0], at[1])
        order = listed()
        assert wait(lambda: opened() == order[i], 10), ("not open", opened(), order[i])
        p.mouse.move(640, 700)
        time.sleep(1.2)
        clear()
        return order

    with U.setup_phase("pictures"):
        fol = api.post(f"{base}/api/folders?name=Judge570b").json()["path"]
        for i in range(N):
            r = api.post(f"{base}/api/files?folder={fol}&name=v570-{i}.jpg&as_is=1", data=picture(i), headers={"content-type": "image/jpeg"})
            assert r.status in (200, 201), (r.status, r.text()[:200])
        r = api.post(f"{base}/api/photos/enable?folder={me}")
        print("enable", r.status, r.text()[:120])
        assert wait(lambda: sum(x.get("state") == "ready" for x in rows()) >= N, 120), "the pictures never got ready"

    # 1. A page of 130 ms a frame, Delete twice with this many ms between.
    seen = {0: 0, 1: 0, 2: 0}
    for gap in [60, 100, 140, 180, 230, 280, 330, 100, 140, 180, 60, 330]:
        if min(seen.values()) >= 2:
            break
        with U.setup_phase("start"):
            order = start()
            slow(130)
            time.sleep(0.5)
        xdo("key", "Delete", "sleep", gap / 1000, "key", "Delete")
        time.sleep(1.5)
        keys = log()
        slow(0)
        assert len(keys) == 2 and all(k[2] for k in keys), ("not both arrived", keys)
        frames = min(2, keys[1][1] - keys[0][1])
        seen[frames] += 1
        want = order[2:3] if frames < 2 else order[2:4]
        got = gone()
        say(got == sorted(want), f"slow page, Delete, Delete, {['in one frame', 'while the next picture is drawn', 'after it was on the screen'][frames]}", f"{gap} ms, in the Bin {got}, wanted {sorted(want)}")
    if not (seen[1] and seen[2]):
        BLIND.append(f"slow page {seen}")

    # 2. Deliberate keys on the page as it is.
    order = start()
    xdo("key", "Delete", "sleep", 0.2, "key", "Delete", "sleep", 0.2, "key", "Delete")
    time.sleep(1)
    got = gone()
    say(got == sorted(order[2:5]) and opened() == order[5], "quick page, Delete three times, 0.2 s between", f"in the Bin {got}, open {opened()}")

    # 3. The right arrow held down, then Delete at once, on both pages.
    for ms in (0, 130):
        order = start(0)
        slow(ms)
        time.sleep(0.4)
        xdo("keydown", "Right", "sleep", 0.75, "keyup", "Right", "key", "Delete")
        time.sleep(1.5)
        slow(0)
        got, now = gone(), opened()
        k = order.index(got[0]) if len(got) == 1 else None
        rights = sum(x[0] == "ArrowRight" for x in log())
        assert 1 < rights < total, ("the arrow went round, or never repeated", rights)
        # On the quick page every repeat is a step; a slow one takes one a frame.
        say(k is not None and (k == rights if ms == 0 else 0 < k <= rights) and now == order[(k + 1) % total], f"arrow held, then Delete, {ms} ms a frame", f"in the Bin {got}, open {now}, {len(log())} keys")

    # 4. Undo shows the picture that came back.
    order = start()
    xdo("key", "Delete")
    assert wait(lambda: opened() == order[3], 10), opened()
    assert wait(binned, 10), "nothing in the Bin"
    time.sleep(1)
    xdo("key", "ctrl+z")
    back = wait(lambda: opened() == order[2], 20)
    say(bool(back) and gone() == [], "Delete and Ctrl+Z", f"open {opened()}, was {order[2]}, in the Bin {gone()}")

    # 5. The browser loses the key-up of a Delete: the next one counts. A held Delete takes one picture.
    order = start()
    p.evaluate("() => { window.__lose = true; window.__lost = false; }")
    xdo("key", "Delete", "sleep", 1.6, "key", "Delete")
    time.sleep(1)
    if not p.evaluate("() => window.__lost"):
        BLIND.append("no key-up was lost")
    got = gone()
    say(got == sorted(order[2:4]), "the key-up of the first Delete was lost, Delete again 1.6 s later", f"in the Bin {got}, keys {log()}")
    for ms in (0, 130):
        order = start()
        slow(ms)
        xdo("keydown", "Delete", "sleep", 1.8, "keyup", "Delete")
        time.sleep(1)
        slow(0)
        keys = log()
        if not any(k[3] for k in keys):
            BLIND.append(f"Delete held down never repeated, {ms} ms a frame")
        got = gone()
        say(got == order[2:3], f"Delete held down 1.8 s, {ms} ms a frame", f"in the Bin {got}, {len(keys)} keys")

    # 6. A copy made in the editor and opened there. The page's own list with the copy in it is held back and let go in a
    # known frame: a Delete logged before that list can have been drawn, or while it is drawn, is not for the copy.
    near = far = 0
    for gap in [0.60, 0.68, 0.72, 0.76, 0.80, 0.68, 0.76, 2.0]:
        if near >= 2 and gap < 1:
            continue
        with U.setup_phase("a copy"):
            order = start()
            before = {x["id"] for x in rows()}
            xdo("key", "e")
            assert wait(lambda: (photos().get("photo_edit") or {}).get("open"), 20), "no editor"
            time.sleep(1.5)
            xdo("key", "ctrl+shift+s")
            assert wait(lambda: (photos().get("photo_edit") or {}).get("ask") == "copy", 10), "no question"
            p.evaluate("() => { window.__holding = true; }")
            xdo("key", "Return")
            assert wait(lambda: (photos().get("photo_edit") or {}).get("openCopyLink"), 30), "no copy"
            U.click_target(p, "photo_edit:open_copy", settle=0.8)
            assert wait(lambda: not (photos().get("photo_edit") or {}).get("open"), 10), "the editor is still open"
            made = [x["name"] for x in rows() if x["id"] not in before]
            assert len(made) == 1 and opened() == order[2], ("setup", made, opened())
            assert p.evaluate("() => window.__held.length") > 0, "no list was held back"
            total += 1
            slow(130)
            time.sleep(0.6)
            clear()
        p.evaluate("() => { setTimeout(() => { window.__letgo = window.__f; window.__holding = false; for (const f of window.__held.splice(0)) f(); }, 400); }")
        time.sleep(gap)
        xdo("key", "Delete")
        time.sleep(2.5)
        slow(0)
        keys, let = log(), p.evaluate("() => window.__letgo")
        frames, got, now = keys[0][1] - let, gone(), opened()
        # The page has the list one to three frames after it was let go: logged in the second, a Delete comes with it or
        # while the copy is drawn (the version before took the copy there).
        if 0 <= frames <= 2:
            near += frames == 2
            say(got in ([], order[2:3]), "the editor's copy comes, Delete in the same moment", f"{frames} frames after the list, in the Bin {got}, copy {made}, open {now}")
        elif frames >= 6:
            far += 1
            say(got == made, "the editor's copy was on the screen, Delete", f"{frames} frames after the list, in the Bin {got}, copy {made}, open {now}")
        else:
            print(f"     [{B}] {frames} frames after the list, in the Bin {got}, copy {made}: not judged", flush=True)
    if not (near and far):
        BLIND.append(f"the copy: {near} near, {far} far")

    # 7. A slow line: the next picture's preview (every size of it) isn't answered yet.
    p.route("**/api/photos/thumb/**", gate)
    p.route("**/api/bin/restore**", gate)
    for how in ("Delete", "the Bin button", "never answered"):
        with U.setup_phase("a slow picture"):
            hold(None)
            order = start()
            slow_one = next(x["id"] for x in rows() if x["name"] == order[3])
            hold(f"/thumb/{slow_one}/")
            s.goto("/?app=photos&test")
            U.click_target(p, f"photos:tree:row:{me}", settle=1.0)
            assert wait(lambda: listed() == order and "photos:tile:2" in U.targets(p)), listed()
            at = U.targets(p)["photos:tile:2"]
            p.mouse.dblclick(at[0], at[1])
            assert wait(lambda: opened() == order[2] and showing() != "none", 15), (opened(), showing())
            p.mouse.move(640, 700)
            idle(1)

        def bin_it():
            if how == "the Bin button":
                U.click_target(p, "viewer:bin", settle=0.1)
            else:
                xdo("key", "Delete")
        bin_it()
        assert wait(lambda: opened() == order[3], 10), opened()
        idle(1.5)
        if not held or showing() != "none":
            BLIND.append(f"the picture was not slow: {len(held)} held, {showing()}")
        bin_it()
        idle(1.5)
        got = gone()
        say(got == order[2:3] and opened() == order[3], f"the next picture still loads, {how} again", f"in the Bin {got}, open {opened()}")
        if opened() != order[3]:
            continue
        xdo("key", "Right")
        on = wait(lambda: opened() == order[4], 5)
        xdo("key", "Left")
        say(bool(on) and bool(wait(lambda: opened() == order[3], 5)), "the arrows go on while it loads", f"open {opened()}")
        if how == "never answered":
            idle(17)
            say(showing() == "none", "no answer after 17 s", f"showing {showing()}")
        else:
            hold(None)
            assert wait(lambda: showing() not in (None, "none"), 15), "the preview never came"
            idle(0.5)
        bin_it()
        idle(1.5)
        got = gone()
        say(got == sorted(order[2:4]), f"{how}: Delete counts now", f"in the Bin {got}")
        if how == "never answered":
            xdo("key", "Escape")
            say(bool(wait(lambda: opened() is None, 5)), "Escape closes")
    hold(None)

    # 8. Delete, Ctrl+Z (its answer is slow), Right, F, Ctrl+Z: the picture with the star stays open.
    order = start()
    xdo("key", "Delete")
    assert wait(lambda: opened() == order[3], 10) and wait(binned, 10)
    idle(1)
    hold("/api/bin/restore")
    xdo("key", "ctrl+z")
    idle(0.7)
    xdo("key", "Right")
    assert wait(lambda: opened() == order[4], 5), opened()
    xdo("key", "f")
    idle(0.7)
    xdo("key", "ctrl+z")
    idle(0.7)
    if not held:
        BLIND.append("putting back was not slow")
    hold(None)
    back = wait(lambda: order[2] in listed(), 20)
    idle(1.5)
    say(bool(back) and opened() == order[4], "Undo of a star while a picture is put back", f"open {opened()}, wanted {order[4]}, back {order[2]}")

print(f"RESULT {B}: {len(FAILS)} failed", FAILS)
if BLIND:
    print("INVALID: never hit:", BLIND)
sys.exit(1 if FAILS else 3 if BLIND else 0)
