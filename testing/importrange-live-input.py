#!/usr/bin/env python3
"""Real-input check of live IMPORTRANGE (card #73, step 6) in desktop Chromium and Firefox.

Two tabs of one browser. Tab 1 = the source file (A1 = 111), tab 2 = the destination (=IMPORTRANGE(<source link>,"A1:A1")).
1. After Allow, tab 2 shows 111.  2. Back in tab 1 the person types 222 into A1 with the real keyboard; tab 2 must show 222 within 3 s
(counted from the Return key). 3. Tab 1 then imports from the destination (a loop); after Allow the cell shows #REF! and its hover says
the other file imports from this one. Run on CT105 against a test server:

    importrange-live-input.py --testn 26 [--browsers chromium,firefox]
"""
import importlib.util, os, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

_here = os.path.dirname(os.path.abspath(__file__))
_sp = importlib.util.spec_from_file_location("irn", os.path.join(_here, "importrange-named-input.py"))
n = importlib.util.module_from_spec(_sp); _sp.loader.exec_module(n)  # helpers: enter, cell, saved, new_sheet, allow, hover_tip, arrives
BROWSERS = ["chromium", "firefox"]


def to_tab(s, pg):
    s.pg = pg; pg.bring_to_front(); time.sleep(0.5); s.click_xy(700, 500); time.sleep(0.5)


def check(br, testn, base):
    res = {}

    def note(name, ok, detail=None):
        res[name] = bool(ok)
        if not ok: print(f"  [{br}] {name}: {detail}", flush=True)

    with Session(br, testn=testn, base=base, outdir="shots") as s:
        s.sign_in("ada")
        src_pg = s.pg
        n.new_sheet(s); n.enter(s, "A1", "111")
        assert n.saved(s), "source not saved"
        src = s.wait_for(lambda: s.snapshot("fileId"), 30); assert src, "source has no file id"
        link = f"{s.base}/?file={src}"
        dst_pg = s.ctx.new_page(); s.pg = dst_pg
        n.new_sheet(s)
        n.enter(s, "M9", "start")
        n.enter(s, "A1", f'=IMPORTRANGE("{link}","A1:A1")'); time.sleep(3)
        n.allow(s)
        ok, got = n.arrives(s, ["A1"], ["111"]); note("1 the destination shows the source's first value", ok, got)
        assert n.saved(s), "destination not saved"
        dst = s.wait_for(lambda: s.snapshot("fileId"), 30); assert dst, "destination has no file id"
        # 2: edit the source in tab 1, read the destination in tab 2
        to_tab(s, src_pg)
        n.enter(s, "A1", "222"); t0 = time.time()
        to_tab(s, dst_pg)
        ok, got = n.arrives(s, ["A1"], ["222"], secs=3)
        note("2 the destination changes within 3 s of the edit", ok, (got, round(time.time() - t0, 1)))
        s.shot(f"{br}-live-updated")
        # 3: loop. The source now imports from the destination.
        # (Not A1: dst!A1 reads src!A1, which is no loop of cells. Both import the other's C1, so C1 depends on C1.)
        to_tab(s, dst_pg)
        n.enter(s, "C1", f'=IMPORTRANGE("{link}","C1:C1")'); time.sleep(3)
        try: n.allow(s)
        except AssertionError: pass  # already allowed in step 1
        to_tab(s, src_pg)
        n.enter(s, "C1", f'=IMPORTRANGE("{s.base}/?file={dst}","C1:C1")'); time.sleep(3)
        try: n.allow(s)
        except AssertionError: pass  # the bar may not appear if the server marks the loop at once
        time.sleep(4)
        note("3 a looped import shows #REF!", n.cell(s, "C1")[0] == "#REF!", n.cell(s, "C1"))
        tip = n.hover_tip(s, "C1"); s.shot(f"{br}-loop-tip")
        note("4 the hover says the other file imports from this one", "imports from this one" in tip, tip)
    for k, ok in res.items(): print(f"{'PASS' if ok else 'FAIL'} [{br}] {k}", flush=True)
    return sum(not ok for ok in res.values())


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d  # noqa: E731
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/importrange-live"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/importrange-live-input", pyname="importrange_live_input.py",
                              shots_to=out, extra={"importrange-named-input.py": open(os.path.join(_here, "importrange-named-input.py"), "rb").read()}))
    fails = 0
    for br in BROWSERS:
        try: fails += check(br, int(arg("--testn", 0)) or None, arg("--base"))
        except Exception as e:
            fails += 1; print(f"FAIL [{br}] {type(e).__name__}: {str(e)[:300]}", flush=True)
    sys.exit(1 if fails else 0)
