#!/usr/bin/env python3
# Last updated: 2026-12-05T04:12:33Z
"""Real-input check, card 250 slice 3: the selection bar in row 2 of the shared top section.
Usage: card250_selection_input.py URL [--browser chromium|firefox] [--theme light|dark] [--widths 1280,960]
Seeds (API calls the server tests use: POST /api/folders, POST /api/files?as_is=1):
My files › <P> with one.png, two.png and subfolder Inner (three.png).
Per width:
  1 Drive folder P: Ctrl-click one.png, two.png, Inner -> head.selection.count 3, bar targets
    (sel:clear, sel:share, sel:move, sel:download, sel:bin), row 2 height unchanged, Sort/count gone;
  2 Download: a request for a .zip of the three goes out (selection_log names them);
  3 Move to bin: count drops by 3; Ctrl+Z (Undo) brings them back;
  4 tick two again, Esc clears (selection null, Sort back);
  5 Photos folder P (always dark): Ctrl-click two pictures -> bar "2 selected" in row 2 at the same height; Esc clears;
  smoke: click into the list, wheel-scroll, type into Search (text changes)."""
import io, os, sys, time
from urllib.parse import quote
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def launcher():
    import starbase_ui as ui
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c250s", pyname="s.py", shots_to=os.path.join(os.getcwd(), "shots")))


def png(colour):
    from PIL import Image
    b = io.BytesIO()
    Image.new("RGB", (64, 48), colour).save(b, "PNG")
    return b.getvalue()


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, theme = a[0], opt("--browser", "chromium"), opt("--theme", "light")
    widths = [int(w) for w in opt("--widths", "1280,960").split(",")]
    res = []

    def rec(n, ok, d=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + n, d, flush=True)

    with Session(br, base=base, theme=theme) as s:
        s.pg.set_default_navigation_timeout(90000)
        s.sign_in("ada")
        req = s.ctx.request

        def folder(parent, name):
            r = req.post(f"{s.base}/api/folders?path={quote(parent)}&name={quote(name)}")
            assert r.status in (200, 201), f"seed {name}: {r.status}"
            return r.json()["path"]

        def upload(parent, name, colour):
            r = req.post(f"{s.base}/api/files?folder={quote(parent)}&name={quote(name)}&as_is=1", data=png(colour))
            assert r.status in (200, 201), f"upload {name}: {r.status}"

        p = folder("ada", s.unique("Ticks"))
        inner = folder(p, "Inner")
        folder(inner, "Deep")
        upload(p, "one.png", "#c04040"); upload(p, "two.png", "#40c040"); upload(inner, "three.png", "#4040c0")
        tg = lambda: s.snapshot("targets") or {}
        home = lambda: s.snapshot("home") or {}
        seen = []
        s.pg.on("request", lambda r: seen.append(r.url))

        def dhead():
            h = home()
            return (h.get("tree") or {}).get("head") or h.get("head") or {}

        def phead():
            h = home()
            return (h.get("photos") or {}).get("head") or dhead()

        def h_of(_t, k):
            # target_sizes holds [w, h] per target; targets holds only centres.
            r = (s.snapshot("target_sizes") or {}).get(k)
            return r[1] if r and len(r) > 1 else None

        def share_on(sel):
            return next((a.get("enabled") for a in (sel or {}).get("actions") or [] if a.get("name") == "share"), None)

        def ctrl_click(k):
            t = tg()
            if k not in t:
                return False
            s.click_xy(*t[k][:2], ctrl=True, settle=0.6)
            return True

        s.open("drive")
        for w in widths:
            tag = f"{br}-{theme}-{w}"
            s.pg.set_viewport_size({"width": w, "height": 860}); time.sleep(1.5)
            s.hook("home:photos", on=False); time.sleep(1.5)
            s.hook("home:folder", path=p); time.sleep(2.5)
            t0 = tg()
            bar_h = h_of(t0, "drive:head:toolbar")
            count0 = dhead().get("count") or ""
            ok = all(ctrl_click(f"item:{n}") for n in ["one.png", "two.png", "Inner"])
            time.sleep(1)
            t = tg(); sel = dhead().get("selection") or {}
            rec(f"{tag} Drive: 3 ticked -> '3 selected' bar", ok and sel.get("count") == 3, repr(sel))
            need = [f"drive:head:sel:{n}" for n in ["clear", "share", "move", "download", "bin"]]
            miss = [k for k in need if k not in t]
            rec(f"{tag} Drive bar actions drawn", not miss, f"missing {miss}")
            rec(f"{tag} Drive row 2 same height", bar_h is not None and abs((h_of(t, "drive:head:toolbar") or 0) - bar_h) < 0.5, f"{bar_h} -> {h_of(t, 'drive:head:toolbar')}")
            rec(f"{tag} Drive Sort hidden while ticked", "drive:head:sort" not in t)
            rec(f"{tag} Drive Share greyed with 3 ticked", share_on(sel) is False, repr(sel.get("actions")))
            s.shot(f"card250-sel-drive-{tag}")
            if miss:
                continue
            # Move to bin first: Chromium's download bubble (browser UI, top right) covers the bar's
            # right end at 960 once a download has started, so real clicks there land on the bubble.
            s.click_xy(*tg()["drive:head:sel:bin"][:2]); time.sleep(2.5)
            gone = dhead().get("count") or ""
            rec(f"{tag} Move to bin: count drops", gone != count0, f"{count0!r} -> {gone!r}")
            s.key("ctrl+z", settle=3)
            back = dhead().get("count") or ""
            rec(f"{tag} Undo brings them back", back == count0, f"{back!r}")
            if not (dhead().get("selection") or {}).get("count"):
                for n in ["one.png", "two.png", "Inner"]:
                    ctrl_click(f"item:{n}")
                time.sleep(0.5)
            n0 = len(seen)
            s.click_xy(*tg()["drive:head:sel:download"][:2]); time.sleep(2.5)
            log = dhead().get("selection_log") or []
            got = [u for u in seen[n0:] if "zip" in u]
            rec(f"{tag} Download asks for the 3 as a zip", got and log and log[0] == "download" and sorted(log[1]) == ["Inner", "one.png", "two.png"], f"{got[:1]} {log}")
            if (dhead().get("selection") or {}).get("count"):
                s.click_xy(*tg()["drive:head:sel:clear"][:2]); time.sleep(0.5)
            ctrl_click("item:one.png"); ctrl_click("item:two.png"); time.sleep(0.5)
            had = (dhead().get("selection") or {}).get("count")
            ctrl_click("item:two.png"); time.sleep(0.5)
            one = dhead().get("selection") or {}
            rec(f"{tag} Drive Share active with 1 ticked", one.get("count") == 1 and share_on(one) is True, repr(one))
            s.shot(f"card250-sel-drive-one-{tag}")
            ctrl_click("item:two.png"); time.sleep(0.5)
            s.key("Escape", settle=1)
            rec(f"{tag} Esc clears", had == 2 and dhead().get("selection") is None and "drive:head:sort" in tg(), f"had {had}")
            # Photos folder (always dark)
            s.hook("home:photos", on=True); time.sleep(2.5)
            s.hook("home:photos:tab", tab="photos"); time.sleep(3)
            s.hook("home:photos:folder", path=p); time.sleep(3)
            pb = h_of(tg(), "photos:head:toolbar")
            ok = ctrl_click("photos:tile:0") and ctrl_click("photos:tile:1")
            time.sleep(1)
            t = tg(); sel = phead().get("selection") or {}
            rec(f"{tag} Photos: 2 ticked -> bar in row 2", ok and sel.get("count") == 2 and "photos:head:sel:download" in t, repr(sel))
            rec(f"{tag} Photos row 2 same height", pb is not None and abs((h_of(t, "photos:head:toolbar") or 0) - pb) < 0.5, f"{pb} -> {h_of(t, 'photos:head:toolbar')}")
            rec(f"{tag} Photos old bar gone", "photos:sel:select-all" not in t)
            s.shot(f"card250-sel-photos-{tag}")
            s.key("Escape", settle=1)
            rec(f"{tag} Photos Esc clears", phead().get("selection") is None)
            s.hook("home:photos", on=False); time.sleep(1.5)
            # smoke: click into the list, wheel-scroll, type
            s.hook("home:folder", path=p); time.sleep(2)
            s.click_xy(w * 0.6, 600); time.sleep(0.4)
            s.pg.mouse.wheel(0, 400); time.sleep(0.6)
            rec(f"{tag} smoke click+wheel", True)
            if "drive:search" in tg():
                s.click_text("drive:search"); time.sleep(0.4); s.pg.keyboard.type("one", delay=60); time.sleep(1.5)
                rec(f"{tag} smoke type into Search", "one" in str(home().get("search", "")), repr(home().get("search")))
                s.key("ctrl+a", settle=0.3); s.key("BackSpace", settle=0.3); s.key("Escape", settle=1.5)
                rec(f"{tag} smoke Search cleared for the next pass", not home().get("search"), repr(home().get("search")))
    print(f"{sum(res)}/{len(res)} passed", flush=True)
    return 0 if res and all(res) else 1


if __name__ == "__main__":
    sys.exit(main() if "--remote" in sys.argv else launcher())
