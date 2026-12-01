#!/usr/bin/env python3
"""Card 174 step 2a: Docs keep typing while offline, send it by themselves when back, and ask
about changes left unsent when the tab was closed. Real input (verify helper runs it).

Args: BASE_URL --browser chromium|firefox [--shots DIR]
Uses starbase_ui and the StarDocs test hook: text, shell.saved ("saved"/"offline"/...),
shell.offlineBar, shell.unsent (the question's words or null). House targets: save:offline-bar,
save:unsent, save:unsent-discard (left), save:unsent-send (right).
Steps:
1. New document, type "hello", wait for "saved".
2. Block the file routes (route abort), type " offline": status "offline", offline bar shown
   bottom-centre with "Offline: kept here, sent when you're back".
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
fails = []
OFFLINE_WORDS = "Offline: kept here, sent when you're back"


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
        s.pg.close()
        s.pg = s.ctx.new_page()
        s.open("docs", path=url if "test" in url else url + ("&" if "?" in url else "?") + "test")
        time.sleep(2)

    s.sign_in("ada")
    s.open("docs", path="/docs/?new=1&test")
    time.sleep(3)
    # 1
    type_at_end("hello")
    check("1 first save", s.wait_for(lambda: st().get("saved") == "saved", secs=20), st().get("saved"))
    url = s.pg.url.split("#")[0]
    # 2
    block(s.pg)
    type_at_end(" offline")
    check("2 status offline", s.wait_for(lambda: st().get("saved") == "offline", secs=15), st().get("saved"))
    check("2 offline bar", s.wait_for(lambda: st().get("offlineBar") and "save:offline-bar" in targets(), secs=5), st().get("offlineBar"))
    check("2 bar words", s.wait_text(OFFLINE_WORDS, secs=3) or OFFLINE_WORDS in str(st()), "")
    bar = targets().get("save:offline-bar")
    if bar:  # targets are centres [x, y]; the window is 1280 x 800
        check("2 bar bottom-centre", abs(bar[0] - 640) < 8 and bar[1] > 700, bar)
    s.shot(f"offline-{br}")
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
    s.shot(f"unsent-{br}")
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
