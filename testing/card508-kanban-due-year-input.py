#!/usr/bin/env python3
"""Card 508: a Kanban due date typed without a year means the NEAREST year to today (list E: the browser's own clock).

In SBK_BROWSER (chromium or firefox), the browser's clock is set (an init script on Date) to 23 Dec 2026, then to 1 Jan 2027:
 clock 23 Dec 2026: "5 Jan" typed into a card's Due date box shows "Tue 5 Jan 2027" (not overdue); a card stored as "28 Dec"
                    shows "Mon 28 Dec" (later, not overdue next December).
 clock 1 Jan 2027:  the card stored as "28 Dec" shows "Overdue · 28 Dec 2026" (not next December); "5 Jan" shows "Tue 5 Jan".
The words are read from the app's test state (home.kanban.columns[0].chips), not from the page. The date rule itself:
crates/design/src/days_year_tests.rs. Args: none. Run by starbase-browser-kit."""
import json, os, secrets, sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
res = []
# Replaces the page's clock: `new Date()` and Date.now() read the time stored under localStorage "sb508clock" (ms since 1970).
CLOCK = """(() => { const D = Date, t = +localStorage.getItem('sb508clock'); if (!t) return; const off = t - D.now();
  class F extends D { constructor(...a) { if (a.length) super(...a); else super(D.now() + off); } static now() { return D.now() + off; } }
  window.Date = F; })()"""


def ms(y, m, d):
    import calendar
    return calendar.timegm((y, m, d, 12, 0, 0)) * 1000


def main():
    br = os.environ.get("SBK_BROWSER") or "chromium"

    def rec(what, ok, d=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + f"[{br}] {what}", "" if ok else str(d)[:300], flush=True)

    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="light") as s:
        with s.setup():
            s.sign_in("ada")
            root = s.base + "/api/files"
            name = "c508-" + secrets.token_hex(3)
            r = s.pg.request.post(s.base + f"/api/new?kind=board&name={name}&folder=&token=t{secrets.token_hex(6)}")
            s.need(r.ok, "board made", r.status)
            fid = r.json()["id"]
            row = next(f for f in s.pg.request.get(root).json()["files"] if f["id"] == fid)
            v = s.pg.request.get(root + "/" + fid).json()
            card = lambda t, due: {"title": t, "number": None, "description": "", "label": "", "due": due, "checklist": []}
            v["columns"][0]["cards"] = [card("Typed", ""), card("Stored", "28 Dec")]
            s.need(s.pg.request.put(root + "/" + fid, data=v, headers={"If-Match": row["version"]}).ok, "cards seeded")
            s.pg.add_init_script(CLOCK)

        def open_at(y, m, d):
            s.pg.goto(s.base + "/robots-nothing-here", wait_until="commit")
            s.pg.evaluate(f"localStorage.setItem('sb508clock','{ms(y, m, d)}')")
            s.pg.goto(s.base + f"/?board={fid}&test", wait_until="commit")
            s.pg.wait_for_function("window.starsheets", timeout=180000)
            s.need(s.wait_text("kanban:card:0:0", secs=60), "board open")

        def chips():
            return dig(s.snapshot() or {}, "home", "kanban", "columns", default=[{}])[0].get("chips") or []

        open_at(2026, 12, 23)
        s.need(s.pg.evaluate("new Date().getFullYear() === 2026 && new Date().getMonth() === 11 && new Date().getDate() === 23"), "the page's clock says 23 Dec 2026")
        c = chips()
        rec("23 Dec: the stored '28 Dec' is later, not overdue", len(c) == 2 and c[1].get("due") == "Mon 28 Dec" and c[1].get("dueTone") == "later", c)
        s.click_text("kanban:expand:0:0")
        s.need_text("kanban:card-due")
        s.click_text("kanban:card-due")
        s.pg.keyboard.type("5 Jan", delay=40)
        s.click_text("kanban:save-card")
        s.wait_for(lambda: len(chips()) == 2 and chips()[0].get("due"), 20)
        c = chips()
        rec("23 Dec: '5 Jan' typed is next January, not overdue", c[0].get("due") == "Tue 5 Jan 2027" and c[0].get("dueTone") == "later", c)
        s.shot(f"c508-{br}-dec")
        s.wait_for(lambda: s.snapshot("home.kanban.dirty") is False and not s.snapshot("home.kanban.pending"), 20)

        open_at(2027, 1, 1)
        s.need(s.pg.evaluate("new Date().getFullYear() === 2027 && new Date().getDate() === 1"), "the page's clock says 1 Jan 2027")
        s.wait_for(lambda: len(chips()) == 2 and chips()[0].get("due"), 20)
        c = chips()
        rec("1 Jan: the stored '5 Jan' (saved above) is still ahead", c[0].get("due") == "Tue 5 Jan" and c[0].get("dueTone") == "later", c)
        rec("1 Jan: the stored '28 Dec' is overdue, last December", c[1].get("due") == "Overdue · 28 Dec 2026" and c[1].get("dueTone") == "overdue", c)
        s.shot(f"c508-{br}-jan")


main()
print(f"{sum(res)}/{len(res)} passed")
sys.exit(0 if res and all(res) else 1)
