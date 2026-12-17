#!/usr/bin/env python3
"""Card 360 S3 real input: suggestions in the Docs Comments panel. ada (editor) types over a selection in Suggesting
mode, opens the panel with Tools > Review suggestions (REAL clicks), sees ONE row "Replace: old with new" with tick and
cross, ticks the ROW: the text changes (read through the page text and review.trackedSuggestions), Ctrl+Z brings the
suggestion back. Then bob, a COMMENTER of the same file, opens the panel the same way and sees the row with no tick or cross.
Run through the browser kit (SBK_BASE / SBK_BROWSER), chromium main path + smoke.
Hook state read: settleAll {acceptAll, rejectAll} (null when not shown), suggestionRows [{author, line, buttons, rect, accept, reject}] (empty while the panel is shut), text,
shell.pageRects, shell.saved, shell.commentsPaneOpen. Seeding uses only /api/users, /api/new, /api/files/<id>/sharing and
hook commands the test server runs (text.insert, select.range, select.text, review.trackChanges). Missing data FAILS."""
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
                fid = api("post", f"/api/new?kind=doc&name={quote(s.unique('c360-doc'))}&token=t{secrets.token_hex(4)}").json()["id"]
                r = api("post", f"/api/files/{fid}/sharing", headers=JH, data=json.dumps({"people": {bob: "comment"}}))
                assert r.status == 200, f"sharing {r.status} {r.text()[:120]}"
                url = f"/docs/?file={fid}&test"
                s.open("docs", path=url); time.sleep(3)
                text = lambda: (s.snapshot("text") or "")  # noqa: E731
                rows = lambda: s.snapshot("suggestionRows") or []  # noqa: E731

                def focus_page():  # a real click under the text: the keyboard goes to the page
                    rs = s.snapshot("shell.pageRects") or []
                    assert rs, "no page rect in the hook state"
                    s.click_xy(rs[0][0] + rs[0][2] / 2, rs[0][1] + 500); time.sleep(0.8)

                sugg = lambda: s.hook("review.trackedSuggestions") or []  # noqa: E731  (the page text hides removed words)

                def click_word(w):  # a REAL pointer click in the middle of the added ("new", first) or removed ("old") word
                    g = sugg(); assert g, "no suggestion to click"
                    i = g[0]["start"]["off"] + (1 if w == "new" else 4)
                    s.hook("select.range", anchor={"block": 0, "off": i}, focus={"block": 0, "off": i}); time.sleep(0.6)
                    c = s.snapshot("caret"); assert c, "no caret in the hook state"
                    s.click_xy(c["x"] + 2, c["y"] + c["h"] / 2); time.sleep(1.0)

                def tools_review():  # REAL clicks: Tools menu, then its Review suggestions entry
                    s.click_text("menu:Tools"); time.sleep(0.6)
                    s.click_text("Review suggestions"); time.sleep(1.5)

                s.hook("text.insert", text="Keep old words"); time.sleep(0.8)
                s.hook("review.trackChanges", value=True); time.sleep(0.5)
                focus_page()
                s.hook("select.text", text="old"); time.sleep(0.4)
                subprocess.run(["xdotool", "type", "--delay", "60", "new"]); time.sleep(1.2)
                g = sugg(); res["typed-over-in-suggesting-mode"] = len(g) == 1 and (g[0]["kind"], g[0]["old"], g[0]["new"]) == ("replace", "old", "new")
                res["panel-shut-no-rows"] = rows() == []
                tools_review()
                res["tools-entry-opens-panel"] = s.snapshot("shell.commentsPaneOpen") is True
                r = rows()
                print(f"  [{tag}] rows: {r}", flush=True)
                res["replace-is-one-row"] = len(r) == 1 and r[0].get("line") == LINE and r[0].get("buttons") is True
                s.shot(f"{tag}-panel")
                x, y, w, h = r[0]["accept"]
                assert w > 0, "the row reports no tick"
                s.click_xy(x + w / 2, y + h / 2); time.sleep(1.2)
                print(f"  [{tag}] after tick: text={text()!r} rows={rows()}", flush=True)
                res["tick-keeps-new-drops-old"] = "new" in text() and "old" not in text() and not sugg()
                res["row-gone-after-tick"] = rows() == []
                focus_page()
                s.key("ctrl+z", settle=1.2)
                res["undo-brings-it-back"] = len(sugg()) == 1 and len(rows()) == 1
                # S4: a second suggestion ("So " at the start), then Accept all in the panel header (REAL click on the hook's rect).
                focus_page()
                s.hook("select.range", anchor={"block": 0, "off": 0}, focus={"block": 0, "off": 0}); time.sleep(0.4)
                subprocess.run(["xdotool", "type", "--delay", "60", "So "]); time.sleep(1.2)
                res["two-suggestions"] = len(sugg()) == 2
                sa = s.snapshot("settleAll")
                print(f"  [{tag}] settleAll: {sa}", flush=True)
                assert sa and sa["acceptAll"][2] > 0 and sa["rejectAll"][2] > 0, "the header reports no Accept all / Reject all"
                x, y, w, h = sa["acceptAll"]
                s.click_xy(x + w / 2, y + h / 2); time.sleep(1.2)
                t = text()
                print(f"  [{tag}] after Accept all: text={t!r}", flush=True)
                res["accept-all-both-new-no-old"] = "So" in t and "new" in t and "old" not in t and not sugg()
                res["buttons-gone-when-none-left"] = not s.snapshot("settleAll")
                focus_page()
                s.key("ctrl+z", settle=1.2)
                res["one-undo-brings-both-back"] = len(sugg()) == 2 and len(rows()) == 2 and bool(s.snapshot("settleAll"))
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
                # The commenter: same file, same menu, a row with no tick or cross.
                s.sign_in(bob, bpw)
                s.open("docs", path=url); time.sleep(4)
                tools_review()
                r = rows()
                print(f"  [{tag}] commenter rows: {r}", flush=True)
                # the smoke step above typed " zzz " in Suggesting mode, so the commenter also sees that Add row: every row read-only
                res["commenter-row-read-only"] = any(x.get("line") == LINE for x in r) and all(x.get("buttons") is False for x in r)
                res["commenter-no-accept-all"] = bool(r) and not s.snapshot("settleAll")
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
