#!/usr/bin/env python3
"""Card 174 step 2a: Docs keep typing while offline, send it by themselves when back, and ask
about changes left unsent when the tab was closed. Real input (verify helper runs it).

Args: BASE_URL --browser chromium|firefox [--width 1280|960|640] [--shots DIR]
Uses starbase_ui and the StarDocs test hook: text, shell.saved ("saved"/"offline"/...),
shell.offlineBar, shell.unsent (the question's words or null). House targets: save:offline-bar,
save:unsent, save:unsent-discard (left), save:unsent-send (right).
Steps:
1. New document, type "hello", wait for "saved".
2. Block the file routes (route abort), type " offline": status "offline", offline bar shown
   bottom-centre, and says that the change is kept in this browser.
3. Unblock: "saved" again within 35 s with no click, bar gone.
4. Block, type " kept", wait "offline", close the tab. Unblock, open the file again: the unsent
   question appears (Discard left of Send). Send: the text holds "kept", status "saved".
5. Same again with " dropped", but Discard: bar gone, "dropped" not in the text, reopen = no bar.
6. A second user on the same browser profile opening their own new document sees no bar.
Not run when written: the verify helper runs it in Chromium and Firefox."""
import sys, os, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/n174s-in", pyname="p.py", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http")); br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
W = int(args[args.index("--width") + 1]) if "--width" in args else 1280
H = 800
fails = []
OFFLINE_WORDS = "Offline. Your changes are kept in this browser. Leave this tab open to send them."


def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {n}" + ("" if ok else f" ({str(d)[:400]})"), flush=True)
    if not ok:
        fails.append(n)


def block(pg):
    pg.route("**/api/files**", lambda r: r.abort())


def unblock(pg):
    pg.unroute("**/api/files**")


with U.Session(br, base=base, outdir="shots") as s:
    def st():
        x = s.snapshot()
        return {**x, **(x.get("shell") or {})}

    def targets():
        return s.snapshot().get("targets") or {}

    def type_at_end(words):
        r = (st().get("pageRects") or [[200, 150, 800, 400]])[0]
        s.click_xy(r[0] + r[2] / 2, r[1] + 120)
        s.pg.keyboard.press("Control+End")
        s.pg.keyboard.type(words, delay=20)

    def reopen(url):
        url = url[len(s.base):] if url.startswith(s.base) else url  # Session.open wants a path
        s.pg.close()
        s.pg = s.ctx.new_page()
        s.pg.set_viewport_size({"width": W, "height": H})
        s.open("docs", path=url if "test" in url else url + ("&" if "?" in url else "?") + "test")
        time.sleep(2)

    s.sign_in("ada")
    s.pg.set_viewport_size({"width": W, "height": H})
    s.open("docs", path="/docs/?new=1&test")
    time.sleep(3)
    # 1 (+ smoke: click into the page, type, wheel-scroll, each asserted)
    type_at_end("hello")
    check("smoke typed", s.wait_for(lambda: "hello" in (st().get("text") or ""), secs=10), (st().get("text") or "")[-80:])
    r0 = (st().get("pageRects") or [None])[0]
    check("smoke page rect", bool(r0), st().get("pageRects"))
    if r0:
        s.pg.mouse.move(r0[0] + r0[2] / 2, min(r0[1] + 200, H - 100))
        s.pg.mouse.wheel(0, 400)
        moved = s.wait_for(lambda: ((st().get("pageRects") or [r0])[0][1]) < r0[1] - 20, secs=5)
        check("smoke wheel-scroll moves the page", moved, ((st().get("pageRects") or [None])[0], r0))
        s.pg.mouse.wheel(0, -2000)
        time.sleep(1)
    check("1 first save", s.wait_for(lambda: st().get("saved") == "saved", secs=20), st().get("saved"))
    url = s.pg.url.split("#")[0]
    # 2
    block(s.pg)
    type_at_end(" offline")
    check("2 status offline", s.wait_for(lambda: st().get("saved") == "offline", secs=15), st().get("saved"))
    check("2 offline bar", s.wait_for(lambda: st().get("offlineBar") and "save:offline-bar" in targets(), secs=5), st().get("offlineBar"))
    check("2 bar words", s.wait_for(lambda: st().get("offlineBar") == OFFLINE_WORDS, secs=5), st().get("offlineBar"))
    bar = targets().get("save:offline-bar")
    check("2 bar target present", bool(bar), list(targets())[:20])
    if bar:  # targets are centres [x, y]
        check("2 bar bottom-centre", abs(bar[0] - W / 2) < 8 and bar[1] > H - 100, (bar, W))
    s.shot(f"offline-{br}-{W}")
    # 3
    unblock(s.pg)
    check("3 sent by itself", s.wait_for(lambda: st().get("saved") == "saved", secs=35), st().get("saved"))
    check("3 bar gone", not st().get("offlineBar") and "save:offline-bar" not in targets(), st().get("offlineBar"))
    # 4
    block(s.pg)
    type_at_end(" kept")
    check("4 offline", s.wait_for(lambda: st().get("saved") == "offline", secs=15), st().get("saved"))
    unblock(s.pg)
    reopen(url)
    check("4 unsent question", s.wait_for(lambda: st().get("unsent") and "save:unsent-send" in targets(), secs=20), st().get("unsent"))
    t = targets()
    d, snd = t.get("save:unsent-discard"), t.get("save:unsent-send")
    check("4 Discard left of Send", bool(d and snd and d[0] < snd[0]), (d, snd))
    check("4 unsent words", str(st().get("unsent") or "").startswith("Unsent changes"), st().get("unsent"))
    bar_c = t.get("save:unsent")
    check("4 actions on one line with the bar", bool(d and snd and bar_c) and abs(d[1] - snd[1]) < 2 and abs(d[1] - bar_c[1]) < 3, (d, snd, bar_c))
    check("4 clear gap Discard..Send", bool(d and snd) and snd[0] - d[0] > 50, (d, snd))
    check("4 unsent bar bottom-centre", bool(t.get("save:unsent")) and abs(t["save:unsent"][0] - W / 2) < 8 and t["save:unsent"][1] > H - 100, (t.get("save:unsent"), W))
    s.shot(f"unsent-{br}-{W}")
    s.click_text("save:unsent-send")
    check("4 sent text kept", s.wait_for(lambda: "kept" in (st().get("text") or "") and st().get("saved") == "saved", secs=20), (st().get("text") or "")[-120:])
    check("4 bar gone", not st().get("unsent"), st().get("unsent"))
    # 5
    block(s.pg)
    type_at_end(" dropped")
    check("5 offline", s.wait_for(lambda: st().get("saved") == "offline", secs=15), st().get("saved"))
    unblock(s.pg)
    reopen(url)
    check("5 unsent question", s.wait_for(lambda: st().get("unsent"), secs=20), st().get("unsent"))
    s.click_text("save:unsent-discard")
    check("5 bar gone", s.wait_for(lambda: not st().get("unsent"), secs=5), st().get("unsent"))
    check("5 text unchanged", "dropped" not in (st().get("text") or "") and "kept" in (st().get("text") or ""), (st().get("text") or "")[-120:])
    reopen(url)
    time.sleep(3)
    check("5 no bar after reopen", not st().get("unsent"), st().get("unsent"))
    # 6: leave a change unsent, then a different person signs in on this browser.
    block(s.pg)
    type_at_end(" private")
    s.wait_for(lambda: st().get("saved") == "offline", secs=15)
    unblock(s.pg)
    s.pg.close()
    s.pg = s.ctx.new_page()
    s.sign_in("bob")
    s.open("docs", path="/docs/?new=1&test")
    time.sleep(4)
    check("6 other user sees no unsent bar", not st().get("unsent"), st().get("unsent"))
print(("ALL PASS" if not fails else f"{len(fails)} FAIL: {fails}"), flush=True)
sys.exit(1 if fails else 0)
