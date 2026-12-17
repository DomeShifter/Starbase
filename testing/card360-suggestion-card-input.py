#!/usr/bin/env python3
"""Card 360 S2 real input: Docs suggestion card. ada (editor) types over a selection in Suggesting mode, then
a REAL pointer click on the struck-out word opens ONE card ("Replace: old with new") with tick and cross;
a click on the added word shows the same card; the tick accepts (text read from the page, the removed word is
gone), Ctrl+Z brings it back; typing and caret keys open no card. Then bob, a COMMENTER of the same file,
clicks the same text and gets the card WITHOUT tick or cross.
Run through the browser kit (SBK_BASE / SBK_BROWSER), chromium main path + smoke.
Hook state read: suggestionCard {author, line, buttons, rect, accept, reject} (null when closed), text, caret {x,y,h},
shell.pageRects, shell.saved. Seeding uses only /api/users, /api/drives (+members), /api/new and hook commands
the test server runs (text.insert, select.range, review.trackChanges). Missing data FAILS."""
import json, os, secrets, subprocess, sys, time
from urllib.parse import quote

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
BROWSERS = ["chromium"]
JH = {"content-type": "application/json"}
LINE = "Replace: old with new"


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        res = {}
        try:
            with Session(br, testn=testn, base=base, outdir="shots", theme="light") as s:
                tag = f"{br}-light"
                api = lambda m, path, **kw: getattr(s.ctx.request, m)(s.base + path, **kw)  # noqa: E731
                s.sign_in("ada")
                bob, bpw = "bobk" + secrets.token_hex(3), "sbk-" + secrets.token_hex(6)
                r = api("post", "/api/users", headers=JH, data=json.dumps({"username": bob, "name": "Bobk", "password": bpw}))
                assert r.status in (200, 201), f"create user {r.status}"
                did = api("post", "/api/drives", headers=JH, data=json.dumps({"name": s.unique("c360 drive")})).json()["id"]
                d = api("get", f"/api/drives/{did}").json()
                ms = [[m["username"], m["role"]] for m in d["members"]] + [[bob, "commenter"]]
                r = api("put", f"/api/drives/{did}/members", headers=JH, data=json.dumps({"members": ms, "version": d["version"]}))
                assert r.status == 200, f"members {r.status}"
                fid = api("post", f"/api/new?kind=doc&name={quote(s.unique('c360-doc'))}&folder={quote('+' + did)}&token=t{secrets.token_hex(4)}").json()["id"]
                url = f"/docs/?file={fid}&test"
                s.open("docs", path=url); time.sleep(3)
                text = lambda: (s.snapshot("text") or "")  # noqa: E731
                card = lambda: s.snapshot("suggestionCard")  # noqa: E731

                def focus_page():  # a real click under the text: the keyboard goes to the page
                    rs = s.snapshot("shell.pageRects") or []
                    assert rs, "no page rect in the hook state"
                    s.click_xy(rs[0][0] + rs[0][2] / 2, rs[0][1] + 500); time.sleep(0.8)

                def click_word(w):  # a REAL pointer click in the middle of word `w`
                    t = text(); i = t.find(w); assert i >= 0, f"{w!r} not in {t!r}"
                    s.hook("select.range", anchor={"block": 0, "off": i + 1}, focus={"block": 0, "off": i + 1}); time.sleep(0.6)
                    c = s.snapshot("caret"); assert c, "no caret in the hook state"
                    s.click_xy(c["x"] + 2, c["y"] + c["h"] / 2); time.sleep(1.0)

                s.hook("text.insert", text="Keep old words"); time.sleep(0.8)
                s.hook("review.trackChanges", value=True); time.sleep(0.5)
                focus_page()
                s.hook("select.text", text="old"); time.sleep(0.4)
                subprocess.run(["xdotool", "type", "--delay", "60", "new"]); time.sleep(1.2)
                res["typed-over-in-suggesting-mode"] = "new" in text() and "old" in text()
                res["no-card-while-typing"] = card() is None
                print(f"  [{tag}] text={text()!r} card={card()}", flush=True)
                s.key("Left", settle=0.6); s.key("Left", settle=0.6)
                res["no-card-from-caret-keys"] = card() is None
                click_word("old")
                c = card()
                res["click-removed-opens-card"] = bool(c) and c.get("line") == LINE and c.get("buttons") is True
                print(f"  [{tag}] click on removed text: {c}", flush=True)
                s.shot(f"{tag}-card")
                focus_page()
                res["click-elsewhere-closes"] = card() is None
                click_word("new")
                c = card()
                res["click-added-same-card"] = bool(c) and c.get("line") == LINE
                # Tick: accept the whole suggestion (its rect is in the hook state).
                x, y, w, h = c["accept"]
                assert w > 0, "the card reports no tick"
                s.click_xy(x + w / 2, y + h / 2); time.sleep(1.2)
                print(f"  [{tag}] after tick: text={text()!r} card={card()}", flush=True)
                res["tick-keeps-new-drops-old"] = "old" not in text() and "new" in text()
                res["card-closed-after-tick"] = card() is None
                s.key("ctrl+z", settle=1.2)
                res["undo-brings-it-back"] = "old" in text() and "new" in text()
                # Wait for the save so the commenter sees the suggestion.
                s.wait_for(lambda: s.snapshot("shell.saved") == "saved", secs=30)
                # Smoke: click into the page, type, wheel-scroll.
                rs = s.snapshot("shell.pageRects") or []
                r0 = rs[0] if rs else None
                res["page-rect"] = bool(r0)
                if r0:
                    s.click_xy(r0[0] + min(r0[2] / 2, 200), r0[1] + 300); time.sleep(0.6)
                    subprocess.run(["xdotool", "type", "--delay", "60", " zzz "]); time.sleep(1.5)
                    res["smoke-click-type"] = "zzz" in text()
                    y0 = (s.snapshot("shell.pageRects") or [[0, 0]])[0][1]
                    s._at(640, 450); subprocess.run(["xdotool", "click", "--repeat", "5", "5"]); time.sleep(1.2)
                    y1 = (s.snapshot("shell.pageRects") or [[0, 0]])[0][1]
                    res["smoke-wheel"] = y1 <= y0
                s.wait_for(lambda: s.snapshot("shell.saved") == "saved", secs=30)
                # The commenter: same file, same click, a read-only card.
                s.sign_in(bob, bpw)
                s.open("docs", path=url); time.sleep(4)
                res["commenter-sees-the-suggestion"] = "old" in text() and "new" in text()
                click_word("old")
                c = card()
                res["commenter-card-read-only"] = bool(c) and c.get("line") == LINE and c.get("buttons") is False
                print(f"  [{tag}] commenter card: {c}", flush=True)
                s.shot(f"{tag}-commenter")
        except Exception as e:
            res["error"] = False
            print(f"  [{br}] {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {res}", flush=True)
        fails += not ok
    return fails


def main():
    base = os.environ.get("SBK_BASE")
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    BROWSERS[:] = [pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")]
    sys.exit(1 if run(base, None) else 0)


if __name__ == "__main__":
    main()
