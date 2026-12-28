#!/usr/bin/env python3
"""Card 691: what is typed in a Sheets panel means the same as in a cell. Real server, real typing.
  (US)      Locale United States: the date 3/4/2026 typed in a cell and in a colour rule "Date is" are both 4 March
            (46085); the rule opened again shows 3/4/2026. A validation rule "Date is" 3/4/2026 takes it, refuses 4/3/2026.
  (Germany) a validation rule "Date is" 3.4.2026 (46115) takes it and refuses 4.3.2026. Decimal comma: 1,5 typed in a pivot filter "Greater than" keeps 2,5 and 3 of 1 / 1,2 / 2,5 / 3.
Setup (account formats, cells of the pivot, the pivot itself) goes through the server and the test hook; the typing and
the clicks under test are real. Screenshots show the coloured cell, the reopened rule and the filtered pivot.
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card691-typed-region-input.py
Exit 1 on any FAIL, 3 when the setup fails."""
import json, os, sys, time
from starbase_browser import session, _login
from starbase_ui import click_target, targets, wait_target

FAILS = []
H = "window.starsheets"
US = {"locale": 1, "date": "m/d/yyyy", "time": "h:mm:ss AM/PM", "number": "", "separators": 0, "toolbar": None}
DE = {"locale": 5, "date": "dd.mm.yyyy", "time": "hh:mm:ss", "number": "", "separators": 1, "toolbar": None}


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + f"{b}: {what}", str(d)[:300], flush=True)
    if not ok: FAILS.append(what)
    return ok


def need(ok, what, d=""):
    if not ok:
        print(f"INVALID {b}: setup: {what}", str(d)[:300], flush=True)
        sys.exit(3)


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.4)
    return None


def call(p, expr): return json.loads(p.evaluate(f"async () => await {H}.wait({H}.{expr})"))
def state(p): return call(p, "state()").get("ok") or {}


def hook(p, name, params):
    r = call(p, f"run({json.dumps(name)},{json.dumps(params)})")
    need("ok" in r, name, r)
    return r["ok"]


def sheet(s, tag, formats):
    """A fresh person with these formats, in a new spreadsheet of their own."""
    user = f"c691{tag}{str(int(time.time()))[-6:]}"
    js = {"Content-Type": "application/json"}
    r = s.owner_ctx().request.post(s.base + "/api/users", data=json.dumps({"username": user, "name": "P " + tag, "password": "bobpassword1"}), headers=js)
    need(r.ok, "a fresh person", r.status)
    c = s.browser.new_context(viewport={"width": 1400, "height": 900}, locale="en-GB")
    _login(c, s.base, user, "bobpassword1")
    t = int(time.time() * 1000)
    r = c.request.post(s.base + "/api/me/settings", data=json.dumps({"changes": {"sheets.formats": {"v": formats, "t": t}}}), headers=js)
    need(r.ok, "the account's formats", r.status)
    r = c.request.post(s.base + f"/api/new?kind=sheet&name=c691-{tag}-{t}&folder=&token=c691{tag}{t}")
    need(r.status == 201, "a new spreadsheet", r.status)
    p = c.new_page()
    s.goto(f"/?file={r.json()['id']}&test", page=p)
    p.wait_for_function(f"!!{H}", timeout=180_000)
    need(wait(lambda: (state(p).get("formats") or {}).get("date") == formats["date"], 60), "the sheet uses the formats", state(p).get("formats"))
    time.sleep(2)
    return c, p


def snap(s, p, name):
    f = os.path.join(s.shots, f"c691-{b}-{name}.png")
    p.screenshot(path=f)
    print("shot", f, flush=True)


def validation(s, p, where, typed, day, other):
    """A validation rule "Date is" on C1:C3, typed, opened again and closed: takes `typed` (`day`), refuses `other`."""
    hook(p, "selection.set", {"range": "C1:C3"})
    p.keyboard.press("Alt+Slash"); time.sleep(1)
    p.keyboard.type("Data validation", delay=50); time.sleep(0.8); p.keyboard.press("ArrowDown"); p.keyboard.press("Enter")
    wait_target(p, "select:dv_crit", 20); time.sleep(0.8)
    click_target(p, "select:dv_crit"); click_target(p, "select:dv_crit:Date is")
    click_target(p, "dv:text"); p.keyboard.type(typed, delay=60); time.sleep(0.5)
    click_target(p, "dv:done"); time.sleep(1.5)
    x, y = wait_target(p, "dv:bin:0", 10)[:2]
    p.mouse.click(x - 150, y); time.sleep(1.5)
    check("dv:text" in targets(p), f"{where}: the validation rule opens again (the picture shows how)")
    snap(s, p, f"{where}-validation-reopened")
    click_target(p, "dv:done"); time.sleep(1)
    p.mouse.click(700, 500); time.sleep(0.5)
    number = lambda: (state(p).get("cell") or {}).get("number")
    for cell, text, want in (("C1", typed, day), ("C2", other, None)):
        hook(p, "selection.set", {"range": cell})
        p.keyboard.type(text, delay=60); p.keyboard.press("Enter"); time.sleep(1)
        if want is None:
            snap(s, p, f"{where}-validation-refused")
            p.keyboard.press("Escape"); time.sleep(0.5); p.keyboard.press("Escape"); time.sleep(0.5)
        hook(p, "selection.set", {"range": cell})
        got = number()
        check(got == want, f"{where}: a cell with the rule {'takes' if want else 'refuses'} {text}", got)


b = os.environ.get("SBK_BROWSER") or "chromium"
with session(browser=b, verify_theme=False) as s:
    # ---- United States: a colour rule for 3/4/2026
    c, p = sheet(s, "us", US)
    p.mouse.click(700, 500); time.sleep(0.5)
    hook(p, "selection.set", {"range": "A1"})
    for text in ("3/4/2026", "4/3/2026"):
        p.keyboard.type(text, delay=60); p.keyboard.press("Enter"); time.sleep(0.4)
    hook(p, "selection.set", {"range": "A1"})
    cell = (state(p).get("cell") or {}).get("number")
    check(cell == 46085, "US: 3/4/2026 typed in a cell is 4 March (46085)", cell)
    hook(p, "selection.set", {"range": "A1:A2"})
    p.keyboard.press("Alt+Slash"); time.sleep(1)
    p.keyboard.type("Conditional formatting", delay=50); time.sleep(0.8); p.keyboard.press("Enter")
    wait_target(p, "cf:panel", 20); time.sleep(0.8)
    if "cf:add" in targets(p): click_target(p, "cf:add")
    click_target(p, "select:cf_condition"); click_target(p, "select:cf_condition:Date is")
    if "cf:value1" not in targets(p):
        click_target(p, "select:cf_when"); click_target(p, "select:cf_when:exact date")
    click_target(p, "cf:value1"); p.keyboard.type("3/4/2026", delay=60); time.sleep(0.5)
    snap(s, p, "us-1-typed")
    click_target(p, "Done"); time.sleep(1.5)
    rules = json.dumps(hook(p, "home.manageRules", {}))
    check("46085" in rules and "46115" not in rules, "US: the colour rule holds 4 March (46085), not 3 April (46115)", rules)
    snap(s, p, "us-2-coloured")
    x, y = wait_target(p, "cf:bin:0", 10)[:2]
    p.mouse.click(x - 150, y); time.sleep(1.5)
    check("cf:value1" in targets(p), "US: the saved rule opens again (the picture shows how)")
    snap(s, p, "us-3-reopened")
    click_target(p, "Done"); time.sleep(1.5)
    again = json.dumps(hook(p, "home.manageRules", {}))
    check(again == rules, "US: opened and closed, the rule is the same", again)
    validation(s, p, "US", "3/4/2026", 46085, "4/3/2026")
    c.close()
    # ---- Germany: a validation rule for 3.4.2026, and a pivot filter greater than 1,5
    c, p = sheet(s, "de", DE)
    p.mouse.click(700, 500); time.sleep(0.5)
    validation(s, p, "Germany", "3.4.2026", 46115, "4.3.2026")
    click_target(p, "dv:close")
    p.mouse.click(700, 500); time.sleep(0.5)
    hook(p, "selection.set", {"range": "A1"})
    for text in ("Amount", "1", "1,2", "2,5", "3"):
        p.keyboard.type(text, delay=60); p.keyboard.press("Enter"); time.sleep(0.4)
    hook(p, "insert.pivotTable", {"range": "A1:A5", "destination": "E3", "filters": ["Amount"], "values": [{"field": "Amount"}]})
    hook(p, "selection.set", {"range": "E3"}); time.sleep(1.5)
    pivot = state(p).get("pivot") or {}
    need(pivot.get("name"), "the active cell is in the pivot", pivot)
    fields = lambda: hook(p, "pivot.fields", {"pivot": pivot["name"], "items": True})
    pick = wait(lambda: next((k for k in targets(p) if k.startswith("select:pv_cond_Amount")), None), 20)
    need(pick, "the filter's condition list", fields())
    click_target(p, pick); click_target(p, pick + ":Greater than")
    x, y = wait_target(p, pick, 10)[:2]
    p.mouse.click(x + 130, y); time.sleep(0.4)  # the value's box stands right of the list
    p.keyboard.type("1,5", delay=80); time.sleep(0.4)
    snap(s, p, "de-1-typed")
    p.keyboard.press("Enter"); time.sleep(1.5)
    kept = (fields().get("filters") or [{}])[0].get("selected")
    check(kept == ["2,5", "3"], "Germany: greater than 1,5 keeps 2,5 and 3", kept)
    snap(s, p, "de-2-filtered")
    c.close()
print("SUMMARY", "FAIL %d" % len(FAILS) if FAILS else "OK", flush=True)
sys.exit(1 if FAILS else 0)
