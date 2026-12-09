#!/usr/bin/env python3
"""Card 293 end-to-end browser checks (spec 293 section 6, last line). Real mouse/keyboard input through the kit:
  SBK_BROWSER=chromium|firefox ~/.claude/tools/starbase-browser-kit run c293e testing/card293-e-checks-input.py
1. Drive: + New opens the New popup for Sheets, Docs, Slides, Kanban and Notes; Create makes exactly one file; Cancel makes nothing.
2. Sheets/Docs/Slides editors: File > New opens the same popup; Create opens a NEW TAB; with the tab blocked (window.open -> null)
   the editor shows its "Made ... Open" bar and Open works.
3. Old ?new=1 links redirect to Drive's New popup.
Prints PASS/FAIL per check; exit 1 on any FAIL (a product finding); a target the script cannot find exits 3 (INVALID)."""
import json, sys, time
from starbase_browser import session

FAILS = []
HOOKS = {"sheet": ("starsheets", "/"), "doc": ("stardocs", "/docs/"), "slides": ("starslides", "/slides/")}
DRIVE_ROWS = {"sheet": "New spreadsheet", "doc": "New document", "slides": "New presentation", "board": "New Kanban board"}
EXT = {"sheet": ".xlsx", "doc": ".docx", "slides": ".pptx", "board": ".kanban", "notes": ".notes"}


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def invalid(msg):
    print("INVALID: " + msg, flush=True)
    raise SystemExit(3)


def loc(pg):
    try:
        return pg.evaluate("location.href")
    except Exception:
        return pg.url


def targets(p, hook=None):
    h = "window." + hook if hook else "(window.starsheets||window.stardocs||window.starslides)"
    got = json.loads(p.evaluate(f"async () => {{ const h = {h}; return await h.wait(h.state()); }}"))
    return (got.get("ok") or {}).get("targets") or {}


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


def click_t(p, name, secs=15):
    xy = wait(lambda: targets(p).get(name), secs)
    if not xy:
        return False
    p.mouse.click(xy[0], xy[1])
    return True


def files(s):
    r = s.ctx.request.get(s.base + "/api/files")
    if not r.ok:
        invalid(f"GET /api/files {r.status}")
    b = r.json()
    return b if isinstance(b, list) else b.get("files", [])


def count(s, name):
    return sum(1 for f in files(s) if f.get("name") == name)


def type_name(s, p, name):
    if not click_t(p, "new:name"):
        invalid("no new:name target")
    p.keyboard.press("Control+a")
    p.keyboard.type(name)
    time.sleep(0.6)


def drive_row(s, kind):
    p = s.page
    s.goto("/?test")
    time.sleep(2)
    if not click_t(p, "drive:menu:new"):
        invalid("no drive:menu:new target")
    time.sleep(0.8)
    if not click_t(p, DRIVE_ROWS[kind], 5):
        return False
    time.sleep(1.5)
    return True


def drive_checks(s, br):
    p = s.page
    for kind in ["sheet", "doc", "slides", "board", "notes"]:
        tag = f"{kind}"
        if kind == "notes":
            # Notes has no row in Drive's New menu: its entry is `?new=notes` (spec) / the Notes app's New > Notebook.
            s.goto("/?new=notes&test"); time.sleep(3)
            opened = bool(wait(lambda: "new:create" in targets(p), 8))
        else:
            if kind not in DRIVE_ROWS or not drive_row(s, kind):
                check(False, f"{br} drive {tag}: + New has a '{DRIVE_ROWS.get(kind)}' row")
                continue
            opened = bool(wait(lambda: "new:create" in targets(p), 8))
        check(opened, f"{br} drive {tag}: + New opens the New popup (name field + Create)")
        s.shot(f"e1-{br}-drive-{tag}-popup")
        if not opened:
            s.shot(f"e1-{br}-drive-{tag}-NOPOPUP")
            continue
        name = s.unique(f"E{tag}")
        # Cancel makes nothing
        type_name(s, p, name)
        before = len(files(s))
        click_t(p, "new:cancel")
        time.sleep(1.5)
        check("new:create" not in targets(p), f"{br} drive {tag}: Cancel closes the popup")
        time.sleep(1)
        check(count(s, name + EXT[kind]) == 0 and len(files(s)) == before, f"{br} drive {tag}: Cancel made no file")
        # Close (x) makes nothing
        if not drive_row(s, kind) if kind != "notes" else not (s.goto("/?new=notes&test") or wait(lambda: "new:create" in targets(p), 10)):
            invalid(f"{tag}: could not reopen the popup")
        type_name(s, p, name)
        click_t(p, "new:close")
        time.sleep(1.5)
        check("new:create" not in targets(p) and count(s, name + EXT[kind]) == 0, f"{br} drive {tag}: close (x) closes and makes nothing")
        # Create makes exactly one file and opens it
        if not drive_row(s, kind) if kind != "notes" else not (s.goto("/?new=notes&test") or wait(lambda: "new:create" in targets(p), 10)):
            invalid(f"{tag}: could not reopen the popup")
        type_name(s, p, name)
        pages = len(s.ctx.pages)
        click_t(p, "new:create")
        made = wait(lambda: count(s, name + EXT[kind]) >= 1, 30)
        time.sleep(3)
        check(bool(made) and count(s, name + EXT[kind]) == 1, f"{br} drive {tag}: Create made exactly one file ({count(s, name + EXT[kind])})")
        urls = [loc(q) for q in s.ctx.pages]
        opened_file = any("file=" in u for u in urls) or len(s.ctx.pages) > pages
        check(opened_file, f"{br} drive {tag}: the new file opens ({[u[-50:] for u in urls]})")
        s.shot(f"e1-{br}-drive-{tag}-created")
        for q in list(s.ctx.pages):
            if q is not p:
                q.close()


def editor_checks(s, br):
    for kind, (hook, path) in HOOKS.items():
        p = s.page
        made = s.ctx.request.post(s.base + f"/api/new?kind={kind}&name={s.unique('Eed' + kind)}&folder=&token=e-{kind}-{br}-{int(time.time())}")
        if not made.ok:
            invalid(f"seed {kind}: {made.status}")
        fid = made.json().get("id") or ""
        for blocked in (False, True):
            lab = f"{br} editor {kind} {'blocked-tab' if blocked else 'new-tab'}"
            s.goto(f"{path}?file={fid}&test"); time.sleep(3)
            if blocked:
                p.evaluate("window.open = () => null")
            before = set(targets(p))
            if not click_t(p, "menu:File") and not click_t(p, "File"):
                invalid(f"{lab}: no File menu")
            time.sleep(1)
            now = targets(p)
            cand = [k for k in now if k not in before and "new" in k.lower() and "templ" not in k.lower()]
            if not cand:
                invalid(f"{lab}: no File > New row in {sorted(set(now) - before)[:30]}")
            p.mouse.click(*now[sorted(cand, key=len)[0]])
            time.sleep(1.5)
            t = targets(p)
            check("new:create" in t and "new:name" in t, f"{lab}: File > New opens the popup")
            if not blocked:
                s.shot(f"e2-{br}-{kind}-popup")
            if "new:create" not in t:
                continue
            pages = len(s.ctx.pages)
            files_before = len(files(s))
            p.mouse.click(*t["new:create"])
            if not blocked:
                grew = wait(lambda: len(s.ctx.pages) == pages + 1, 25)
                check(bool(grew), f"{lab}: Create opens a NEW tab")
                if grew:
                    np = s.ctx.pages[-1]
                    wait(lambda: "file=" in loc(np), 60)
                    check("file=" in loc(np) and fid not in loc(np), f"{lab}: the new tab is a new file ({loc(np).split('?')[-1][:40]})")
                    check(fid in loc(p), f"{lab}: the old tab still shows the first file")
                    s.shot(f"e2-{br}-{kind}-newtab", page=np)
                    np.close()
            else:
                time.sleep(4)
                check(len(s.ctx.pages) == pages, f"{lab}: no tab opened (blocked)")
                check(len(files(s)) == files_before + 1, f"{lab}: the file was made all the same ({len(files(s)) - files_before} new)")
                s.shot(f"e2-{br}-{kind}-blockedbar")
                tg = targets(p)
                bar = [k for k in tg if k not in t and ("bar" in k.lower() or "made" in k.lower() or "action" in k.lower() or k.lower() == "open")]
                print("bar targets:", bar, flush=True)
                if not bar:
                    check(False, f"{lab}: the Made/Open bar shows (targets {sorted(set(tg) - set(t))[:20]})")
                    continue
                # a real click on the bar's action must open the file (a fresh click is allowed to open a tab)
                p.evaluate("delete window.open")
                act = [k for k in bar if "action" in k.lower() or k.lower() == "open"] or bar
                pages = len(s.ctx.pages)
                p.mouse.click(*tg[act[0]])
                grew = wait(lambda: len(s.ctx.pages) == pages + 1, 15)
                check(bool(grew), f"{lab}: the bar's Open link opens the file in a tab")
                if grew:
                    s.ctx.pages[-1].close()


def redirects(s, br):
    p = s.page
    for kind, (hook, path) in HOOKS.items():
        p.goto(s.base + path + "?new=1", wait_until="commit")
        ok = wait(lambda: p.evaluate("location.search").find(f"new={kind}") >= 0 and p.evaluate("location.pathname") != path or (p.evaluate("location.pathname") == "/" and f"new={kind}" in p.evaluate("location.search")), 150)
        time.sleep(3)
        here = p.evaluate("location.pathname + location.search")
        shown = bool(wait(lambda: "new:create" in targets(p), 30))
        check(bool(ok) and shown, f"{br} ?new=1 on {path} lands on Drive's popup ({here}, popup={shown})")
        s.shot(f"e3-{br}-redirect-{kind}")


with session() as s:
    br = s.browser.browser_type.name
    print("SBK browser:", br, flush=True)
    drive_checks(s, br)
    editor_checks(s, br)
    redirects(s, br)
sys.exit(1 if FAILS else 0)
