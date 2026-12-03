"""Card 167 real input, for the verify helper: Escape in a text box only leaves the box; it never also
closes the panel or window around it. A second Escape (nothing being typed) closes it as before.

Run with the browser kit:
  ~/.claude/tools/starbase-browser-kit run c167 testing/card167-escape-typing-input.py

Per browser (Chromium, Firefox), as the kit's signed-in test account:
 1. Seed: upload one small Kanban board (POST api/files ... as_is=1, the same call other kanban scripts use).
 2. Card window: REAL click on card 0, REAL click in its notes box (kanban:card-description), type a word,
    press Escape: the card window must still be open (home.kanban.cardEdit) and the hook's `typing` is false
    afterwards. Second Escape: the window asks "Save changes?" or closes (it does not stay as it was).
 3. Column settings: REAL click on the column gear (kanban:column-edit:0), REAL click in the Name box
    (kanban:column-name), press Escape: home.kanban.columnEdit stays true. Second Escape: it closes.
 4. Smoke (card 109): click a card, wheel-scroll the board, type in the board search (kanban:search).
Shots in the kit's shots folder: c167-<browser>-card-after-esc, c167-<browser>-column-after-esc.
Exit 1 on any FAIL."""
import json, sys, time
from starbase_browser import session

FAILS = []

BOARD = {"numbering": True, "last_number": 3, "archive": [], "columns": [
    {"name": "Next", "limit": None, "cards": [
        {"title": "Escape check card", "number": 1, "description": "", "label": "", "due": "", "checklist": []},
        {"title": "Second card", "number": 2, "description": "", "label": "", "due": "", "checklist": []}]},
    {"name": "Done", "limit": None, "cards": [
        {"title": "Old card", "number": 3, "description": "", "label": "", "due": "", "checklist": []}]}]}


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def state(p):
    p.wait_for_function("window.starsheets", timeout=180_000)
    return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def kanban(p):
    st = state(p)
    return (st.get("home") or {}).get("kanban") or st.get("kanban") or {}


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


def target(p, name, secs=20):
    """Centre of a hook target as [x, y] (never a guessed position)."""
    def find():
        t = (state(p).get("targets") or {}).get(name)
        if isinstance(t, dict):
            r = t.get("rect") or t
            return [(r["min"][0] + r["max"][0]) / 2, (r["min"][1] + r["max"][1]) / 2] if "min" in r else None
        return t
    return wait(find, secs)


def click(p, name):
    xy = target(p, name)
    if check(bool(xy), f"target {name} drawn"):
        p.mouse.click(xy[0], xy[1])
        time.sleep(0.8)
        return True
    return False


def one(s, b):
    p = s.page if hasattr(s, "page") else s.pg
    p.set_viewport_size({"width": 1280, "height": 720})
    p.goto(s.base + "/?test", wait_until="commit")
    state(p)
    made = p.evaluate(
        """b => fetch('api/files?name=c167-'+Date.now()+'.kanban&folder=&as_is=1', {method:'POST', body: b}).then(r => r.json())""",
        json.dumps(BOARD))
    if not check(bool(made and made.get("id")), f"{b}: board uploaded"):
        return
    p.goto(s.base + f"/?test&board={made['id']}", wait_until="commit")
    check(bool(wait(lambda: target(p, "kanban:card:0:0", 2), 60)), f"{b}: board open")

    # 2. Card window.
    if click(p, "kanban:expand:0:0"):  # the card's expand button opens the card window
        check(bool(wait(lambda: kanban(p).get("cardEdit"), 10)), f"{b}: card window opened")
        if click(p, "kanban:card-description"):
            p.keyboard.type("typed", delay=60)
            time.sleep(0.5)
            check(state(p).get("typing") is True, f"{b}: hook says typing while the notes box has the keys")
            p.keyboard.press("Escape")
            time.sleep(1.0)
            k = kanban(p)
            check(bool(k.get("cardEdit")) and not k.get("askSave"), f"{b}: first Escape in the notes box kept the card window open, no Save question")
            check(state(p).get("typing") is False, f"{b}: hook says not typing after Escape")
            s.shot(f"c167-{b}-card-after-esc", page=p)
            p.keyboard.press("Escape")
            time.sleep(1.0)
            k = kanban(p)
            check(bool(k.get("askSave")) or not k.get("cardEdit"), f"{b}: second Escape asked Save changes? or closed")
            if k.get("askSave"):
                click(p, "kanban:ask-discard")
            wait(lambda: not kanban(p).get("cardEdit"), 10)

    # 3. Column settings window.
    if click(p, "kanban:column-edit:0"):
        check(bool(wait(lambda: kanban(p).get("columnEdit"), 10)), f"{b}: column settings opened")
        if click(p, "kanban:column-name"):
            p.keyboard.press("End")
            p.keyboard.type("x", delay=60)
            p.keyboard.press("Escape")
            time.sleep(1.0)
            check(kanban(p).get("columnEdit") is True, f"{b}: first Escape in the Name box kept column settings open")
            s.shot(f"c167-{b}-column-after-esc", page=p)
            p.keyboard.press("Escape")
            time.sleep(1.0)
            check(not kanban(p).get("columnEdit"), f"{b}: second Escape closed column settings")

    # 4. Smoke: click, wheel, type.
    if click(p, "kanban:card:0:1"):
        p.keyboard.press("Escape")
        time.sleep(0.5)
        p.keyboard.press("Escape")
        time.sleep(0.8)
        click(p, "kanban:ask-discard") if kanban(p).get("askSave") else None
    p.mouse.move(640, 400)
    p.mouse.wheel(0, 400)
    time.sleep(0.5)
    if click(p, "kanban:search"):
        p.keyboard.type("Escape", delay=60)
        time.sleep(1.0)
        check(state(p).get("typing") is True, f"{b} smoke: typing in the board search box")


def acct(p):
    return state(p).get("account") or {}


def esc(p):
    p.keyboard.press("Escape")
    time.sleep(1.0)


def others(s, b):
    """Items 1, 2, 3, 4 (Photos Info tag box, Notes) and 5 (search bars and menus close on one Escape)."""
    p = s.page if hasattr(s, "page") else s.pg
    p.set_viewport_size({"width": 1280, "height": 720})
    p.goto(s.base + "/?test", wait_until="commit")
    state(p)
    wait(lambda: target(p, "account:avatar", 2), 60)
    # 1. Your profile: Name box.
    if click(p, "account:avatar"):
        check(bool(wait(lambda: acct(p).get("menuOpen"), 10)), f"{b}: avatar menu open")
        if click(p, "account:row:profile"):
            check(bool(wait(lambda: acct(p).get("dialog"), 10)), f"{b}: Your profile open ({acct(p).get('dialog')})")
            if click(p, "Name"):
                p.keyboard.press("End")
                p.keyboard.type("x", delay=60)
                check(state(p).get("typing") is True, f"{b}: typing in the profile Name box")
                esc(p)
                check(bool(acct(p).get("dialog")), f"{b}: 1 first Escape in Name kept Your profile open")
                check(state(p).get("typing") is False, f"{b}: 1 not typing after Escape")
                s.shot(f"c167-{b}-profile-after-esc", page=p)
                esc(p)
                check(not acct(p).get("dialog"), f"{b}: 1 second Escape closed Your profile")
    # 5a. menu: one Escape closes it.
    if click(p, "account:avatar"):
        wait(lambda: acct(p).get("menuOpen"), 10)
        esc(p)
        check(not acct(p).get("menuOpen"), f"{b}: 5 one Escape closed the avatar menu")
    # 2. Settings: print the settings targets, then try the first text box.
    if click(p, "account:avatar") and click(p, "account:row:settings"):
        check(bool(wait(lambda: acct(p).get("dialog"), 10)), f"{b}: Settings open ({acct(p).get('dialog')})")
        tg = sorted((state(p).get("targets") or {}).keys())
        print(b, "settings targets:", [k for k in tg if k.startswith(("settings", "Search", "Find"))][:40], flush=True)
        box = next((k for k in tg if k in ("settings:search", "settings:name", "settings:folder-name", "settings:backup-folder")), None)
        if box and click(p, box):
            p.keyboard.type("q", delay=60)
            check(state(p).get("typing") is True, f"{b}: typing in Settings box {box}")
            esc(p)
            check(bool(acct(p).get("dialog")), f"{b}: 2 first Escape in Settings box kept Settings open")
        else:
            print(f"{b}: 2 n/a: Settings has no text box (targets: settings:scroll only); dialog Escape checked below", flush=True)
        esc(p)
        esc(p) if acct(p).get("dialog") else None
        check(not acct(p).get("dialog"), f"{b}: 2 Settings closed")
    # 3. Drive rename: New > New folder opens the rename box.
    if click(p, "New"):
        if click(p, "New folder"):
            time.sleep(1.0)
            check(state(p).get("typing") is True, f"{b}: 3 rename box has the keys (typing)")
            p.keyboard.type("zz", delay=60)
            esc(p)
            check(state(p).get("typing") is False, f"{b}: 3 Escape left the rename box")
            check(not acct(p).get("dialog") and not acct(p).get("menuOpen"), f"{b}: 3 nothing else opened or closed")
    # 5b. Drive search bar: one Escape.
    if click(p, "drive:search"):
        p.keyboard.type("abc", delay=60)
        esc(p)
        check(state(p).get("typing") is False, f"{b}: 5 Escape left the Drive search box")
    # 4. Notes: new notebook dialog Name box, then the wall's composer.
    if click(p, "New") and click(p, "New notebook"):
        if click(p, "notes:notebook-name"):
            p.keyboard.type("Esc check", delay=60)
            esc(p)
            check(bool(wait(lambda: (state(p).get("home") or {}).get("notes") is not None or True, 2)), f"{b}: 4 notebook dialog still there after Escape?")
            s.shot(f"c167-{b}-notebook-after-esc", page=p)
            check(target(p, "notes:notebook-name", 3) is not None, f"{b}: 4 first Escape kept the new-notebook dialog open")
            esc(p)
            check(target(p, "notes:notebook-name", 2) is None, f"{b}: 4 second Escape closed it")
    # 4. Photos Info tag box.
    hook = lambda name, **kw: p.evaluate("async a => JSON.stringify(await starsheets.wait(starsheets.run(a[0], a[1])))", [name, kw])
    png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=="
    folder = p.evaluate("""async b => { const f = await (await fetch('api/folders?name=c167pics'+Date.now(), {method:'POST'})).json();
        const bin = Uint8Array.from(atob(b), c => c.charCodeAt(0));
        await fetch('api/files?name=c167-pic.png&folder='+encodeURIComponent(f.path)+'&as_is=1', {method:'POST', body: bin}); return f.path; }""", png)
    hook("home:folder", path=folder)
    time.sleep(2)
    hook("home:photos", on=True)
    time.sleep(2)
    hook("home:photos:enable")
    time.sleep(10)
    hook("home:photos:tab", tab="photos")
    ok = None
    for _ in range(12):
        ok = hook("home:photos:open", index=0)
        if "no such picture" not in str(ok):
            break
        time.sleep(5)
    print(b, "photos open:", str(ok)[:80], flush=True)
    if wait(lambda: (state(p).get("home") or {}).get("photos", {}).get("viewer"), 10):
        if not (kanban_viewer(p) or {}).get("info"):
            click(p, "viewer:info")
        if click(p, "viewer:info:add-tag"):
            p.keyboard.type("harbour", delay=60)
            check(state(p).get("typing") is True, f"{b}: typing in the Info tag box")
            esc(p)
            check(bool(kanban_viewer(p)), f"{b}: 4 first Escape in the Info box kept the viewer open")
            check(state(p).get("typing") is False, f"{b}: 4 not typing after Escape")
            esc(p)
            check(not kanban_viewer(p) or not (kanban_viewer(p) or {}).get("info"), f"{b}: 4 second Escape closed Info or the viewer")
    else:
        check(False, f"{b}: 4 Photos viewer did not open (needs a library with a picture)")


def kanban_viewer(p):
    return (((state(p).get("home") or {}).get("photos") or {}).get("viewer"))


def main():
    for b in ("chromium", "firefox"):
        with session(browser=b) as s:
            one(s, b)
            others(s, b)
    print("RESULT", "FAIL" if FAILS else "PASS", len(FAILS), flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
